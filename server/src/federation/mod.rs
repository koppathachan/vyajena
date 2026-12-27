//! server-federation: the Federation link transport (change `server-federation`).
//!
//! The accept side of the server-to-server `Link` stream and the link registry
//! built from `[[federation_link]]` config. TLS pinning authenticates the peer
//! (D1): the shared TLS listener offers client auth, so a dialing peer server
//! presents its self-signed TLS certificate; this service reads the captured SPKI
//! (`TlsConnectInfo::peer_client_spki_sha256`) and accepts the link only if a
//! configured `FederationLink` pins it, refusing any unpinned peer. The two sides
//! then exchange a `LinkHello` and negotiate the highest common protocol version,
//! refusing the link on no common version or a `server_id` clash (D5, D6).
//!
//! The pinned dial-out side (a server dialing a peer's relay) and the F1 home-server
//! ordering/forwarding over an established link are built separately; this module
//! establishes and authenticates the link.

pub mod cursors;
pub mod dial;
pub mod envelope_senders;
pub mod forward;
pub mod homes;
pub mod identities;
pub mod join;
pub mod link_tls;
pub mod members;
pub mod outbox;
pub mod pending;
pub mod readd;
pub mod registry;
pub mod revocations;

use protocol::server_federation::{LinkError, negotiate_link};
use protocol::wire_transport::{
    PinDecision, RotationExtensions, SUPPORTED_PROTOCOL_VERSIONS, decide_pin,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status, Streaming};

use crate::pb;
use crate::pb::federation_server::{Federation, FederationServer};
use crate::runtime::config::ConfiguredLink;
use crate::runtime::{State, TlsConnectInfo};

/// Frames buffered towards the peer before the link waits for it.
const OUTGOING_BUFFER: usize = 64;

/// The configured link, if any, that accepts the peer presenting `peer_spki`
/// with the rotation extensions `presented` (server-federation: Unpinned peer
/// refused; A link follows the peer's TLS key rotation), and what was decided.
/// `followed` holds what this server stored per link, in the order of
/// `links`. `None` means no link accepts the key, so the peer is refused (D1).
/// The accept side pins a peer regardless of whether this server also dials
/// it (the `dial` flag is only about who opens the link).
pub fn link_for_peer<'a>(
    links: &'a [ConfiguredLink],
    followed: &[link_tls::Followed],
    peer_spki: &[u8; 32],
    presented: &RotationExtensions,
) -> Option<(&'a ConfiguredLink, PinDecision)> {
    links.iter().enumerate().find_map(|(index, configured)| {
        let stored = followed.get(index).copied().unwrap_or_default();
        match decide_pin(
            peer_spki,
            &link_tls::held(&configured.link, stored),
            presented,
        ) {
            PinDecision::Refuse => None,
            decision => Some((configured, decision)),
        }
    })
}

/// The gRPC service.
pub fn service(state: &State) -> FederationServer<FederationService> {
    FederationServer::new(FederationService {
        state: state.clone(),
    })
}

/// Implements `vyajena.v1.Federation`.
pub struct FederationService {
    state: State,
}

#[tonic::async_trait]
impl Federation for FederationService {
    type LinkStream = ReceiverStream<Result<pb::LinkFrame, Status>>;

    async fn link(
        &self,
        request: Request<Streaming<pb::LinkFrame>>,
    ) -> Result<Response<Self::LinkStream>, Status> {
        // server-federation: Admin-to-admin federation link. TLS pinning, not a
        // token, authenticates the peer (D1): refuse a peer that presented no client
        // certificate, or whose certificate no configured FederationLink pins.
        let info = request.extensions().get::<TlsConnectInfo>().cloned();
        let Some((peer_spki, presented)) = info.and_then(|i| {
            i.peer_client_spki_sha256
                .map(|spki| (spki, i.peer_client_rotation))
        }) else {
            return Err(Status::permission_denied(
                "federation requires a pinned peer certificate",
            ));
        };
        let links = self.state.config.federation_links.clone();
        let peers: Vec<String> = links
            .iter()
            .map(|configured| configured.link.peer_server_id.clone())
            .collect();
        let followed = self
            .state
            .store
            .call(move |conn| {
                peers
                    .iter()
                    .map(|peer| link_tls::followed(conn, peer))
                    .collect::<Result<Vec<_>, _>>()
            })
            .await?;
        let Some((link, decision)) = link_for_peer(&links, &followed, &peer_spki, &presented)
        else {
            return Err(Status::permission_denied(
                "unpinned federation peer refused",
            ));
        };
        // The TLS handshake has completed: store a followed rotation now.
        let peer = link.link.peer_server_id.clone();
        self.state
            .store
            .call(move |conn| link_tls::record_decision(conn, &peer, &decision))
            .await?;
        // H1: the pin authenticates the key, so the expected peer identity is the
        // SPKI-matched link's `peer_server_id`; the hello must claim exactly it.
        let expected_peer_server_id = link.link.peer_server_id.clone();

        let inbound = request.into_inner();
        let (out, receiver) = mpsc::channel(OUTGOING_BUFFER);
        tokio::spawn(run_accept_link(
            self.state.clone(),
            inbound,
            out,
            expected_peer_server_id,
            link.link.peer_rotation_authority,
        ));
        Ok(Response::new(ReceiverStream::new(receiver)))
    }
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
            rotation_authority_sha256: link_tls::reported_hash(authority_for_peer),
        })),
    }
}

/// A heartbeat frame.
fn heartbeat_frame() -> pb::LinkFrame {
    pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::Heartbeat(pb::LinkHeartbeat {})),
    }
}

/// Runs one accepted link: send our `LinkHello`, read the peer's, negotiate the
/// protocol version (server-federation: Link protocol-version negotiation), then
/// answer heartbeats. A no-common-version or `server_id` clash closes the stream
/// with `FAILED_PRECONDITION` (D5, D6). Forwarding frames are handled by the F1
/// ordering layer, built separately; here they are read and ignored so the link
/// stays alive.
async fn run_accept_link(
    state: State,
    mut inbound: Streaming<pb::LinkFrame>,
    out: mpsc::Sender<Result<pb::LinkFrame, Status>>,
    expected_peer_server_id: String,
    authority_for_peer: Option<[u8; 32]>,
) {
    let local_server_id = state.config.server_id.clone();
    if out
        .send(Ok(hello_frame(&local_server_id, authority_for_peer)))
        .await
        .is_err()
    {
        return;
    }

    let peer_hello = match inbound.message().await {
        Ok(Some(pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::Hello(hello)),
        })) => hello,
        Ok(Some(_)) => {
            let _ = out
                .send(Err(Status::failed_precondition(
                    "first federation frame must be a LinkHello",
                )))
                .await;
            return;
        }
        Ok(None) => return,
        Err(error) => {
            tracing::debug!(%error, "federation link read failed before hello");
            return;
        }
    };

    match negotiate_link(
        &local_server_id,
        &expected_peer_server_id,
        &peer_hello.server_id,
        &peer_hello.supported_protocol_versions,
    ) {
        Ok(version) => {
            tracing::info!(
                peer_server_id = %peer_hello.server_id,
                link_version = version,
                "federation link established"
            );
            record_peer_report(&state, &peer_hello).await;
        }
        Err(LinkError::NoCommonVersion) => {
            let _ = out
                .send(Err(Status::failed_precondition(format!(
                    "no common federation protocol version; this server supports {SUPPORTED_PROTOCOL_VERSIONS:?}"
                ))))
                .await;
            return;
        }
        Err(LinkError::ServerIdClash(id)) => {
            let _ = out
                .send(Err(Status::failed_precondition(format!(
                    "peer reports this server's own server_id {id:?}; server_id must be globally unique"
                ))))
                .await;
            return;
        }
        // H1: the peer presented the pinned key but claimed an id other than the
        // one the link pins — an impersonation attempt. Refuse the link.
        Err(LinkError::PeerIdMismatch { expected, got }) => {
            tracing::warn!(
                expected_peer_server_id = %expected,
                claimed_server_id = %got,
                "federation link refused: a pinned peer claimed a different server_id"
            );
            let _ = out
                .send(Err(Status::failed_precondition(
                    "pinned federation peer reported a server_id its link does not pin",
                )))
                .await;
            return;
        }
    }

    // The link is up: register an outbound channel for control frames and the
    // per-peer outbox pump, and relay them onto the gRPC stream. The pump drains
    // the durable outbox over the same channel with back-pressure (H2).
    let (link_tx, mut link_rx) = mpsc::channel::<pb::LinkFrame>(OUTGOING_BUFFER);
    let notify = state
        .federation_links
        .register(peer_hello.server_id.clone(), link_tx.clone());
    let pump = tokio::spawn(outbox::pump(
        state.clone(),
        peer_hello.server_id.clone(),
        link_tx.clone(),
        notify,
    ));

    loop {
        tokio::select! {
            outgoing = link_rx.recv() => match outgoing {
                Some(frame) => {
                    if out.send(Ok(frame)).await.is_err() {
                        break;
                    }
                }
                None => break,
            },
            incoming = inbound.message() => match incoming {
                Ok(Some(pb::LinkFrame {
                    frame: Some(pb::link_frame::Frame::Heartbeat(_)),
                })) => {
                    if out.send(Ok(heartbeat_frame())).await.is_err() {
                        break;
                    }
                }
                Ok(Some(frame)) => {
                    handle_link_frame(&state, &peer_hello.server_id, frame).await;
                }
                Ok(None) => break,
                Err(error) => {
                    tracing::debug!(%error, "federation link closed");
                    break;
                }
            },
        }
    }

    pump.abort();
    state
        .federation_links
        .unregister(&peer_hello.server_id, &link_tx);
}

/// Records the rotation authority the peer said in its `LinkHello` it holds
/// for this server (server-federation: A link follows the peer's TLS key
/// rotation), for the readiness gate.
pub(crate) async fn record_peer_report(state: &State, hello: &pb::LinkHello) {
    let peer = hello.server_id.clone();
    let reported = hello.rotation_authority_sha256.clone();
    if let Err(error) = state
        .store
        .call(move |conn| link_tls::record_reported(conn, &peer, &reported))
        .await
    {
        tracing::warn!(%error, "could not record the peer's rotation authority report");
    }
}

/// Handles one inbound link frame other than `Hello`/`Heartbeat` (the F1 ordering
/// and forwarding frames). An unhandled frame is ignored so the link stays open.
async fn handle_link_frame(state: &State, peer_server_id: &str, frame: pb::LinkFrame) {
    match frame.frame {
        Some(pb::link_frame::Frame::ForwardFromHome(forward)) => {
            forward::on_forward_from_home(state, peer_server_id, forward).await;
        }
        Some(pb::link_frame::Frame::ForwardToHome(forward)) => {
            forward::on_forward_to_home(state, peer_server_id.to_owned(), forward).await;
        }
        Some(pb::link_frame::Frame::Ack(ack)) => {
            // H2: the forwarder durably queued through `ack.server_seq`; stop
            // retaining those frames for it and do not re-forward them.
            forward::on_ack(state, peer_server_id, ack).await;
        }
        Some(pb::link_frame::Frame::KeyPackageRequest(request)) => {
            join::on_key_package_request(state, peer_server_id.to_owned(), request).await;
        }
        Some(pb::link_frame::Frame::KeyPackageResponse(response)) => {
            // L2: resolve only the waiter whose request was sent to this peer.
            state
                .federation_key_packages
                .resolve(peer_server_id, response);
        }
        Some(pb::link_frame::Frame::IdentityRequest(request)) => {
            identities::on_identity_request(state, peer_server_id.to_owned(), request).await;
        }
        Some(pb::link_frame::Frame::IdentityResponse(response)) => {
            // L2: resolve only the waiter whose request was sent to this peer.
            state
                .federation_identities
                .resolve(peer_server_id, response);
        }
        Some(pb::link_frame::Frame::PeerDeviceRevoked(revoked)) => {
            revocations::on_peer_device_revoked(state, peer_server_id, revoked).await;
        }
        Some(pb::link_frame::Frame::PeerDeviceRevokedAck(ack)) => {
            revocations::on_ack(state, peer_server_id, ack).await;
        }
        Some(pb::link_frame::Frame::PeerReaddRequest(request)) => {
            readd::on_peer_readd_request(state, peer_server_id, request).await;
        }
        _ => {}
    }
}
