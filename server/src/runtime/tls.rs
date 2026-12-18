//! The TLS listener: TLS 1.3 only, HTTP/2 only, a self-signed certificate around
//! the server's TLS key (server-core design D6; wire-transport: gRPC over HTTP/2
//! and pinned TLS on TCP 443).
//!
//! Each accepted connection carries a [`TlsConnectInfo`] that tonic puts into
//! every request's extensions. It holds the connection's TLS exporter value
//! (label `EXPORTER-vyajena2-auth-v1`, empty context, 32 bytes), which
//! `Devices.Authenticate` checks the device's signature against
//! (wire-transport: Session authentication).

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use protocol::wire_transport::{
    AUTH_TLS_EXPORTER_LABEL, AUTH_TLS_EXPORTER_LEN, ROTATION_AUTHORITY_EXTENSION_OID,
    ROTATION_CHAIN_EXTENSION_OID, RotationExtensions, authority_extension_value,
    chain_extension_value, rotation_extensions,
};
use rustls::ServerConfig;
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tonic::transport::server::Connected;

use super::server_keys::ServerKeys;

/// Subject name in the self-signed certificate. Clients ignore it: they check
/// only the SPKI pin.
const CERT_SUBJECT: &str = "vyajena2-server";

/// A TLS handshake that takes longer than this is dropped.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Why the TLS setup failed.
#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    /// Building the self-signed certificate failed.
    #[error("building the TLS certificate failed: {0}")]
    Certificate(#[from] rcgen::Error),
    /// rustls refused the configuration.
    #[error("TLS configuration failed: {0}")]
    Config(#[from] rustls::Error),
}

/// The rustls server configuration for `keys`.
///
/// server-federation: Admin-to-admin federation link. Client authentication is
/// OFFERED but not required (D1): an ordinary device presents no client
/// certificate and connects unchanged, while a federated peer server presents its
/// self-signed TLS certificate as a client certificate so the accepting server can
/// read its SPKI ([`TlsConnectInfo::peer_client_spki_sha256`]) and later match it
/// against a configured FederationLink pin in the `Federation` service.
pub fn server_config(keys: &ServerKeys) -> Result<ServerConfig, TlsError> {
    let (cert, key) = self_signed_cert(keys)?;

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(FederationClientCertVerifier {
        provider: provider.clone(),
    });
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![cert], key)?;
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok(config)
}

/// The server's self-signed certificate and TLS private key, rebuilt from
/// `keys` (clients and peers pin only the SPKI, so rebuilding changes nothing).
/// Used both for the listener and, in federation dial-out, as the client
/// certificate this server presents to a peer (server-federation: Admin-to-admin
/// federation link).
///
/// server-runtime: Rotation statement in the certificate. With a rotation
/// authority in the key folder the certificate carries it, and the statement
/// chain when there is one, as two non-critical extensions.
pub(crate) fn self_signed_cert(
    keys: &ServerKeys,
) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), TlsError> {
    let mut params = rcgen::CertificateParams::new(vec![CERT_SUBJECT.to_owned()])?;
    if let Some(rotation) = keys.rotation() {
        params
            .custom_extensions
            .push(rcgen::CustomExtension::from_oid_content(
                ROTATION_AUTHORITY_EXTENSION_OID,
                authority_extension_value(&rotation.current),
            ));
        if !rotation.chain.is_empty() {
            params
                .custom_extensions
                .push(rcgen::CustomExtension::from_oid_content(
                    ROTATION_CHAIN_EXTENSION_OID,
                    chain_extension_value(&rotation.chain),
                ));
        }
    }
    let cert = params.self_signed(keys.tls_key())?;
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(keys.tls_key().serialize_der()));
    Ok((cert.der().clone(), key))
}

/// The subject name used in the self-signed certificate, for the dial-out
/// client's (ignored) server-name field.
pub(crate) const SERVER_CERT_SUBJECT: &str = CERT_SUBJECT;

/// server-federation: Admin-to-admin federation link. A client-certificate
/// verifier that OFFERS but does not REQUIRE a client certificate, so ordinary
/// device clients (which present none) are unaffected, while a federated peer
/// server presents its self-signed TLS certificate. It accepts any well-formed
/// client certificate — there is no CA — and proves only possession of the key
/// through the TLS 1.3 handshake signature; the FederationLink TLS-key pin is
/// enforced later, in the `Federation` service, against the captured peer SPKI.
#[derive(Debug)]
struct FederationClientCertVerifier {
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for FederationClientCertVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 is not allowed".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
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

/// Per-connection facts tonic attaches to every request on it.
#[derive(Clone)]
pub struct TlsConnectInfo {
    /// The peer address as seen by the server (the relay, in production).
    pub remote_addr: SocketAddr,
    /// The TLS 1.3 exporter value the auth signature covers.
    pub tls_exporter: [u8; AUTH_TLS_EXPORTER_LEN],
    /// server-federation: Admin-to-admin federation link. The SHA-256 of the peer's
    /// presented client-certificate SubjectPublicKeyInfo, when it presented one (a
    /// federated peer server does; an ordinary device does not). The `Federation`
    /// service matches it against a configured FederationLink pin (D1).
    pub peer_client_spki_sha256: Option<[u8; 32]>,
    /// server-federation: A link follows the peer's TLS key rotation. The
    /// rotation authority and statements the peer's client certificate carries;
    /// empty when it presented none or they do not parse.
    pub peer_client_rotation: RotationExtensions,
}

impl fmt::Debug for TlsConnectInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TlsConnectInfo")
            .field("remote_addr", &self.remote_addr)
            .finish_non_exhaustive()
    }
}

/// An accepted TLS connection, ready for tonic.
pub struct TlsConnection {
    stream: TlsStream<TcpStream>,
    info: TlsConnectInfo,
}

impl Connected for TlsConnection {
    type ConnectInfo = TlsConnectInfo;

    fn connect_info(&self) -> Self::ConnectInfo {
        self.info.clone()
    }
}

impl AsyncRead for TlsConnection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for TlsConnection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

/// Accepts TCP connections, runs each TLS handshake in its own task and hands
/// finished connections to tonic through the returned channel. Failed
/// handshakes are logged and dropped, so one bad peer never stops the server.
pub fn accept_loop(
    listener: TcpListener,
    config: ServerConfig,
) -> mpsc::Receiver<Result<TlsConnection, io::Error>> {
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let (tx, rx) = mpsc::channel(64);
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                // tonic dropped the receiver: the server is shutting down.
                () = tx.closed() => return,
            };
            let (tcp, remote_addr) = match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    // Usually out of file descriptors; back off and retry.
                    tracing::warn!(%error, "accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let acceptor = acceptor.clone();
            let tx = tx.clone();
            tokio::spawn(async move {
                match handshake(&acceptor, tcp, remote_addr).await {
                    Ok(connection) => {
                        let _ = tx.send(Ok(connection)).await;
                    }
                    Err(error) => {
                        tracing::debug!(%remote_addr, %error, "TLS handshake failed");
                    }
                }
            });
        }
    });
    rx
}

async fn handshake(
    acceptor: &TlsAcceptor,
    tcp: TcpStream,
    remote_addr: SocketAddr,
) -> io::Result<TlsConnection> {
    let _ = tcp.set_nodelay(true);
    let stream = tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(tcp))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "TLS handshake timed out"))??;
    // server-federation: Admin-to-admin federation link. If the peer presented a
    // client certificate (a federated peer server does; a device does not), capture
    // the SHA-256 of its SPKI for the Federation service's pin check (D1).
    let peer_cert = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(<[CertificateDer<'_>]>::first);
    let peer_client_rotation = peer_cert
        .and_then(|cert| rotation_extensions(cert.as_ref()).ok())
        .unwrap_or_default();
    let peer_client_spki_sha256 = peer_cert
        .and_then(|cert| webpki::EndEntityCert::try_from(cert).ok())
        .map(|cert| {
            let digest = Sha256::digest(cert.subject_public_key_info().as_ref());
            let mut pin = [0u8; 32];
            pin.copy_from_slice(digest.as_slice());
            pin
        });
    let tls_exporter = stream
        .get_ref()
        .1
        .export_keying_material(
            [0u8; AUTH_TLS_EXPORTER_LEN],
            AUTH_TLS_EXPORTER_LABEL,
            Some(&[]),
        )
        .map_err(io::Error::other)?;
    Ok(TlsConnection {
        stream,
        info: TlsConnectInfo {
            remote_addr,
            tls_exporter,
            peer_client_spki_sha256,
            peer_client_rotation,
        },
    })
}
