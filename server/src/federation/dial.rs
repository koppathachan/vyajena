//! server-federation: the dial-out side of the `Link` (D2). This server dials a
//! pinned peer's relay, presenting its own self-signed TLS certificate as a client
//! certificate (mutual TLS), opens the bidirectional `Link` stream, sends its
//! opening `LinkHello`, negotiates the highest common protocol version, and then
//! keeps the link alive with periodic heartbeats, reconnecting with backoff. The
//! accept side (which authenticates the dialing peer by its pinned SPKI) lives in
//! the parent module.
//!
//! Two federated servers keep ONE link (D2): an operator sets `dial = false` on
//! exactly one side's `[[federation_link]]` so only the other dials; both send
//! over the one link. [`spawn_dialers`] starts one reconnecting dial task per
//! configured link whose `dial` is true.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hyper_util::rt::TokioIo;
use protocol::server_federation::{FederationLink, LinkError, negotiate_link};
use protocol::wire_transport::{
    HeldTrust, PinDecision, SUPPORTED_PROTOCOL_VERSIONS, decide_pin, rotation_extensions,
};
use rustls::ClientConfig;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::{Channel, Endpoint};

use crate::pb;
use crate::pb::federation_client::FederationClient;
use crate::runtime::State;
use crate::runtime::tls::{self, TlsError};

/// Frames buffered towards the peer before the link waits for it.
const OUTGOING_BUFFER: usize = 64;

/// How often the dialer sends a keepalive heartbeat over an idle link; the peer
/// echoes it (server-federation: One bidirectional link).
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// Backoff between dial attempts after a link fails or cannot be opened.
const RECONNECT_BACKOFF: Duration = Duration::from_secs(5);

/// Why a dial-out attempt failed.
#[derive(Debug, thiserror::Error)]
pub enum DialError {
    /// Building this server's client TLS configuration failed.
    #[error("building the dial-out TLS configuration failed: {0}")]
    Tls(#[from] TlsError),
    /// rustls refused the client configuration.
    #[error("dial-out TLS configuration refused: {0}")]
    Rustls(#[from] rustls::Error),
    /// The gRPC channel to the peer could not be built.
    #[error("connecting to the peer failed: {0}")]
    Connect(#[from] tonic::transport::Error),
    /// Opening the `Link` stream failed.
    #[error("opening the federation link failed: {0}")]
    Open(#[from] tonic::Status),
    /// The peer closed the stream before completing the opening handshake.
    #[error("the peer closed the link before the handshake completed")]
    Closed,
    /// The peer's first frame was not a `LinkHello`.
    #[error("the peer's first federation frame was not a LinkHello")]
    NoHello,
    /// The link could not be negotiated (no common version, or `server_id` clash).
    #[error(transparent)]
    Link(#[from] LinkError),
}

/// Starts one reconnecting dial task per configured link whose `dial` is true.
/// Each task dials its peer, runs the link, and reconnects with backoff when the
/// link drops. Returns the task handles so the caller aborts them on shutdown.
pub fn spawn_dialers(state: &State) -> Vec<JoinHandle<()>> {
    state
        .config
        .federation_links
        .iter()
        .filter(|configured| configured.dial)
        .map(|configured| {
            let link = configured.link.clone();
            let state = state.clone();
            tokio::spawn(async move {
                dial_forever(&link, state).await;
            })
        })
        .collect()
}

/// Dials `link` and runs it, reconnecting with backoff forever (until the task is
/// aborted at shutdown).
async fn dial_forever(link: &FederationLink, state: State) {
    let local_server_id = state.config.server_id.clone();
    loop {
        let (cert, key) = match tls::self_signed_cert(&state.keys) {
            Ok(pair) => pair,
            Err(error) => {
                tracing::warn!(%error, "federation dial-out: cannot build this server's certificate");
                tokio::time::sleep(RECONNECT_BACKOFF).await;
                continue;
            }
        };
        // server-federation: A link follows the peer's TLS key rotation. The
        // pin and sequence this server followed take precedence over the
        // configured pin.
        let peer = link.peer_server_id.clone();
        let followed = match state
            .store
            .call(move |conn| super::link_tls::followed(conn, &peer))
            .await
        {
            Ok(followed) => followed,
            Err(error) => {
                tracing::warn!(%error, "federation dial-out: cannot read the followed pin");
                tokio::time::sleep(RECONNECT_BACKOFF).await;
                continue;
            }
        };
        let held = super::link_tls::held(link, followed);
        match dial_and_run(
            DialPeer {
                relay_address: &link.peer_relay_address,
                tls_spki_sha256: held.pin,
                server_id: &link.peer_server_id,
                rotation_authority: held.authority,
                rotation_seq: held.seq,
            },
            cert,
            key,
            &local_server_id,
            None,
            Some(state.clone()),
        )
        .await
        {
            Ok(()) => tracing::info!(
                peer_relay_address = %link.peer_relay_address,
                "federation link closed; reconnecting"
            ),
            Err(error) => tracing::warn!(
                %error,
                peer_relay_address = %link.peer_relay_address,
                "federation dial-out failed; retrying"
            ),
        }
        tokio::time::sleep(RECONNECT_BACKOFF).await;
    }
}

/// The peer a dialer connects to: where to reach it, the TLS key it must present
/// (the pin), and the `server_id` bound to that key — the hello must claim exactly
/// it (H1). With a rotation authority, a key the authority vouches for with a
/// sequence above `rotation_seq` is accepted too (server-federation: A link
/// follows the peer's TLS key rotation).
pub struct DialPeer<'a> {
    pub relay_address: &'a str,
    pub tls_spki_sha256: [u8; 32],
    pub server_id: &'a str,
    pub rotation_authority: Option<[u8; 32]>,
    pub rotation_seq: u64,
}

/// Dials `peer.relay_address` over mutual TLS (presenting `cert`/`key`, pinning the
/// peer to `peer.tls_spki_sha256`), opens the `Link` stream, exchanges `LinkHello`s
/// and negotiates the protocol version (refusing a peer whose hello does not claim
/// `peer.server_id`, H1), then keeps the link alive with heartbeats until it
/// closes. On a successful handshake the negotiated version is sent on
/// `on_established` if present (tests await it); the production supervisor passes
/// `None`.
pub async fn dial_and_run(
    peer: DialPeer<'_>,
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    local_server_id: &str,
    on_established: Option<oneshot::Sender<u32>>,
    state: Option<State>,
) -> Result<(), DialError> {
    let DialPeer {
        relay_address: peer_relay_address,
        tls_spki_sha256: peer_pin,
        server_id: expected_peer_server_id,
        rotation_authority,
        rotation_seq,
    } = peer;
    let decision = Arc::new(Mutex::new(None));
    let verifier = PinVerifier {
        pin: peer_pin,
        authority: rotation_authority,
        seq: rotation_seq,
        server_id: expected_peer_server_id.to_owned(),
        decision: decision.clone(),
        provider: Arc::new(rustls::crypto::ring::default_provider()),
    };
    let config = client_config(cert, key, verifier)?;
    let channel = connect(peer_relay_address, config).await?;
    // The handshake has completed: store a followed rotation now.
    let decided = *decision.lock().unwrap_or_else(PoisonError::into_inner);
    if let (Some(state), Some(decided)) = (&state, decided) {
        let peer = expected_peer_server_id.to_owned();
        if let Err(error) = state
            .store
            .call(move |conn| super::link_tls::record_decision(conn, &peer, &decided))
            .await
        {
            tracing::warn!(%error, "federation dial-out: cannot store the followed pin");
        }
    }
    let mut client = FederationClient::new(channel);

    let (tx, rx) = mpsc::channel(OUTGOING_BUFFER);
    // Send our opening hello before the server responds with its own.
    tx.send(hello_frame(local_server_id, rotation_authority))
        .await
        .map_err(|_| DialError::Closed)?;
    let mut inbound = client.link(ReceiverStream::new(rx)).await?.into_inner();

    let peer_hello = match inbound.message().await? {
        Some(pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::Hello(hello)),
        }) => hello,
        Some(_) => return Err(DialError::NoHello),
        None => return Err(DialError::Closed),
    };
    let version = negotiate_link(
        local_server_id,
        expected_peer_server_id,
        &peer_hello.server_id,
        &peer_hello.supported_protocol_versions,
    )?;
    tracing::info!(
        peer_server_id = %peer_hello.server_id,
        link_version = version,
        "federation link established (dial-out)"
    );
    if let Some(state) = &state {
        super::record_peer_report(state, &peer_hello).await;
    }
    if let Some(signal) = on_established {
        let _ = signal.send(version);
    }

    // The link is up: register its outbound channel for control frames and the
    // per-peer outbox pump over the dialed link (H2).
    let pump = state.as_ref().map(|state| {
        let notify = state
            .federation_links
            .register(peer_hello.server_id.clone(), tx.clone());
        tokio::spawn(super::outbox::pump(
            state.clone(),
            peer_hello.server_id.clone(),
            tx.clone(),
            notify,
        ))
    });

    // Keepalive: the dialer sends heartbeats; the peer echoes them. Inbound
    // forwarding frames are dispatched to the F1 ordering layer.
    let mut ticker = tokio::time::interval(HEARTBEAT_INTERVAL);
    ticker.tick().await; // the first tick is immediate.
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if tx.send(heartbeat_frame()).await.is_err() {
                    break;
                }
            }
            frame = inbound.message() => match frame {
                Ok(Some(pb::LinkFrame {
                    frame: Some(pb::link_frame::Frame::Heartbeat(_)),
                })) => {}
                Ok(Some(frame)) => {
                    if let Some(state) = &state {
                        super::handle_link_frame(state, &peer_hello.server_id, frame).await;
                    }
                }
                Ok(None) => break,
                Err(status) => {
                    tracing::debug!(%status, "federation link (dial-out) closed");
                    break;
                }
            },
        }
    }

    if let Some(pump) = pump {
        pump.abort();
    }
    if let Some(state) = &state {
        state
            .federation_links
            .unregister(&peer_hello.server_id, &tx);
    }
    Ok(())
}

/// Builds the rustls client configuration for a dial-out: TLS 1.3 only, ALPN
/// `h2`, presenting `cert`/`key` as the client certificate and accepting only the
/// peer key `verifier` accepts (no CA, as clients pin a server).
fn client_config(
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    verifier: PinVerifier,
) -> Result<ClientConfig, rustls::Error> {
    let provider = verifier.provider.clone();
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_client_auth_cert(vec![cert], key)?;
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok(config)
}

/// Opens a tonic channel to `peer_relay_address` over a pinned mutual-TLS stream.
/// The channel reconnects through the same connector if it drops.
async fn connect(
    peer_relay_address: &str,
    config: ClientConfig,
) -> Result<Channel, tonic::transport::Error> {
    let connector = Arc::new(TlsConnector::from(Arc::new(config)));
    let address = peer_relay_address.to_owned();
    Endpoint::from_static("http://vyajena2-server")
        .connect_with_connector(tower::service_fn(move |_| {
            let connector = connector.clone();
            let address = address.clone();
            async move {
                let tcp = TcpStream::connect(&address).await?;
                let _ = tcp.set_nodelay(true);
                let name = ServerName::try_from(tls::SERVER_CERT_SUBJECT)
                    .map_err(std::io::Error::other)?;
                let stream = connector.connect(name, tcp).await?;
                Ok::<_, std::io::Error>(TokioIo::new(stream))
            }
        }))
        .await
}

/// Our opening `LinkHello`, reporting the authority we hold for the peer.
fn hello_frame(local_server_id: &str, authority_for_peer: Option<[u8; 32]>) -> pb::LinkFrame {
    let top = SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::Hello(pb::LinkHello {
            protocol_version: top,
            supported_protocol_versions: SUPPORTED_PROTOCOL_VERSIONS.to_vec(),
            server_id: local_server_id.to_owned(),
            rotation_authority_sha256: super::link_tls::reported_hash(authority_for_peer),
        })),
    }
}

/// A heartbeat frame.
fn heartbeat_frame() -> pb::LinkFrame {
    pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::Heartbeat(pb::LinkHeartbeat {})),
    }
}

/// Accepts the peer server key the pin rule accepts: its SPKI SHA-256 is `pin`,
/// or a statement from `authority` vouches for it (no CA). Records what it
/// decided, for the dialer to store once the handshake completes.
#[derive(Debug)]
struct PinVerifier {
    pin: [u8; 32],
    authority: Option<[u8; 32]>,
    seq: u64,
    server_id: String,
    decision: Arc<Mutex<Option<PinDecision>>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let cert = webpki::EndEntityCert::try_from(end_entity)
            .map_err(|e| rustls::Error::General(format!("bad certificate: {e}")))?;
        let spki: [u8; 32] = Sha256::digest(cert.subject_public_key_info().as_ref()).into();
        let presented = rotation_extensions(end_entity.as_ref()).unwrap_or_default();
        let decision = decide_pin(
            &spki,
            &HeldTrust {
                pin: self.pin,
                authority: self.authority,
                seq: self.seq,
                server_id: &self.server_id,
            },
            &presented,
        );
        if decision == PinDecision::Refuse {
            return Err(rustls::Error::General("TLS pin mismatch".into()));
        }
        *self.decision.lock().unwrap_or_else(PoisonError::into_inner) = Some(decision);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 is not allowed".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}
