//! wire-transport: gRPC over HTTP/2 and pinned TLS on TCP 443. The client
//! accepts the server only when the SHA-256 hash of its TLS SubjectPublicKeyInfo
//! equals the pin from the invite, or a later key a rotation statement from the
//! rotation authority it holds vouches for (TLS key rotation, Rotation
//! authority; the rule is `protocol::wire_transport::decide_pin`). No
//! certificate authority, name or validity date is checked: the server's
//! certificate is self-signed and the relay address may be any name or IP.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use protocol::wire_transport::{
    AUTH_TLS_EXPORTER_LABEL, AUTH_TLS_EXPORTER_LEN, HeldTrust, PinDecision, decide_pin,
    rotation_extensions,
};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use super::NetError;

/// The TLS server name sent in SNI. The relay forwards raw TCP and the server
/// ignores it; it is fixed so the client never sends the relay's real name.
pub const TLS_SERVER_NAME: &str = "vyajena2-server";

/// The HTTP/2 ALPN id.
const ALPN_H2: &[u8] = b"h2";

/// What this device trusts about its server: the pin, the rotation authority
/// it holds, the highest statement sequence it accepted, and the server's id,
/// which a statement must name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerTrust {
    /// SHA-256 of the pinned TLS SubjectPublicKeyInfo.
    pub pin: [u8; 32],
    /// The rotation authority's public key, if held.
    pub authority: Option<[u8; 32]>,
    /// The highest rotation statement sequence accepted.
    pub seq: u64,
    /// The server id of this device's user.
    pub server_id: String,
}

impl ServerTrust {
    fn held(&self) -> HeldTrust<'_> {
        HeldTrust {
            pin: self.pin,
            authority: self.authority,
            seq: self.seq,
            server_id: &self.server_id,
        }
    }

    /// The trust after a handshake that `decision` let complete.
    pub fn after(&self, decision: &PinDecision) -> Self {
        let mut next = self.clone();
        match *decision {
            PinDecision::Pinned {
                learn_authority,
                learn_seq,
            } => {
                if let Some(authority) = learn_authority {
                    next.authority = Some(authority);
                }
                if let Some(seq) = learn_seq {
                    next.seq = next.seq.max(seq);
                }
            }
            PinDecision::Rotated {
                spki,
                seq,
                authority,
            } => {
                next.pin = spki;
                next.seq = seq;
                next.authority = Some(authority);
            }
            PinDecision::Refuse => {}
        }
        next
    }
}

/// Accepts the server key the pin rule accepts, records what it decided for
/// the caller to store once the handshake completes, and records a refusal so
/// the caller can tell it from a network error.
#[derive(Debug)]
struct PinVerifier {
    trust: ServerTrust,
    provider: Arc<CryptoProvider>,
    mismatch: Arc<AtomicBool>,
    decision: Arc<Mutex<Option<PinDecision>>>,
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
        let decision = webpki::EndEntityCert::try_from(end_entity)
            .map(|cert| {
                let spki: [u8; 32] = Sha256::digest(cert.subject_public_key_info().as_ref()).into();
                // Malformed rotation extensions count as none: only the pin.
                let presented = rotation_extensions(end_entity.as_ref()).unwrap_or_default();
                decide_pin(&spki, &self.trust.held(), &presented)
            })
            .unwrap_or(PinDecision::Refuse);
        if decision == PinDecision::Refuse {
            self.mismatch.store(true, Ordering::SeqCst);
            return Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ));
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

/// Accepts the server key whose SPKI SHA-256 matches the short typed
/// `fingerprint` (invite-verified-identity: a paper invite is typeable and
/// preserves pinned TLS), capturing the full 32-byte pin of the accepted key so
/// the caller can pin it for every later connect. There is no TOFU: a key that
/// does not match the fingerprint is rejected.
#[derive(Debug)]
struct FingerprintVerifier {
    /// `None`: accept any key, to learn which one the server presents.
    fingerprint: Option<String>,
    provider: Arc<CryptoProvider>,
    mismatch: Arc<AtomicBool>,
    captured: Arc<std::sync::Mutex<Option<[u8; 32]>>>,
}

impl ServerCertVerifier for FingerprintVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let spki = webpki::EndEntityCert::try_from(end_entity)
            .map(|cert| Sha256::digest(cert.subject_public_key_info().as_ref()))
            .ok();
        let matches = spki.as_ref().is_some_and(|spki| {
            self.fingerprint.as_ref().is_none_or(|fingerprint| {
                protocol::invite_verified_identity::pin_fingerprint_matches(spki, fingerprint)
            })
        });
        if let (true, Some(spki)) = (matches, spki) {
            let mut full = [0u8; 32];
            full.copy_from_slice(spki.as_slice());
            *self.captured.lock().unwrap() = Some(full);
            Ok(ServerCertVerified::assertion())
        } else {
            self.mismatch.store(true, Ordering::SeqCst);
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ))
        }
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

/// Connects to `address` once, accepting only a key whose SPKI SHA-256 matches
/// the typed short `fingerprint`, and returns that key's full 32-byte pin to
/// store for every later connect (invite-verified-identity: a paper invite is
/// typeable and preserves pinned TLS). A mismatch is
/// [`NetError::ServerIdentity`]; no application data is sent on this probe.
pub async fn resolve_pin(address: &str, fingerprint: &str) -> Result<[u8; 32], NetError> {
    capture_pin(address, Some(fingerprint.to_owned())).await
}

/// The TLS pin the server at `address` presents, believed by nobody yet: the
/// caller checks it against a fingerprint that covers more than the pin
/// (invite-verified-identity: Paper invite is typeable and preserves pinned TLS).
pub(crate) async fn presented_pin(address: &str) -> Result<[u8; 32], NetError> {
    capture_pin(address, None).await
}

async fn capture_pin(address: &str, fingerprint: Option<String>) -> Result<[u8; 32], NetError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mismatch = Arc::new(AtomicBool::new(false));
    let captured = Arc::new(std::sync::Mutex::new(None));
    let mut config = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| NetError::Connect(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(FingerprintVerifier {
            fingerprint,
            provider,
            mismatch: mismatch.clone(),
            captured: captured.clone(),
        }))
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN_H2.to_vec()];
    let tcp = TcpStream::connect(address)
        .await
        .map_err(|e| NetError::Connect(format!("{address}: {e}")))?;
    let name =
        ServerName::try_from(TLS_SERVER_NAME).map_err(|e| NetError::Connect(e.to_string()))?;
    match TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
    {
        Ok(_) => {}
        Err(_) if mismatch.load(Ordering::SeqCst) => {
            tracing::warn!("the server's TLS key does not match the paper-invite fingerprint");
            return Err(NetError::ServerIdentity);
        }
        Err(e) => return Err(NetError::Connect(format!("TLS: {e}"))),
    }
    let pin = captured.lock().unwrap().ok_or(NetError::ServerIdentity)?;
    Ok(pin)
}

/// A TLS connection to the server, its TLS exporter value and what the
/// device trusts about the server after this handshake.
pub struct PinnedStream {
    /// The connection.
    pub stream: TlsStream<TcpStream>,
    /// The TLS 1.3 exporter value with label `EXPORTER-vyajena2-auth-v1` and
    /// an empty context, which the auth signature covers.
    pub exporter: [u8; AUTH_TLS_EXPORTER_LEN],
    /// The trust after the handshake: a new pin after a rotation, or a learned
    /// authority or sequence. The caller stores it when it changed; the
    /// handshake has completed, so the server proved it holds the key.
    pub trust: ServerTrust,
}

/// Connects to `address` (`host:port`) over TLS 1.3 with ALPN `h2`,
/// accepting only the key `trust` accepts. A refusal is
/// [`NetError::ServerIdentity`]; nothing is sent over a connection to the
/// wrong key.
pub async fn connect(address: &str, trust: &ServerTrust) -> Result<PinnedStream, NetError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mismatch = Arc::new(AtomicBool::new(false));
    let decision = Arc::new(Mutex::new(None));
    let mut config = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| NetError::Connect(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinVerifier {
            trust: trust.clone(),
            provider,
            mismatch: mismatch.clone(),
            decision: decision.clone(),
        }))
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN_H2.to_vec()];
    let tcp = TcpStream::connect(address)
        .await
        .map_err(|e| NetError::Connect(format!("{address}: {e}")))?;
    let _ = tcp.set_nodelay(true);
    let name =
        ServerName::try_from(TLS_SERVER_NAME).map_err(|e| NetError::Connect(e.to_string()))?;
    let stream = match TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
    {
        Ok(stream) => stream,
        Err(_) if mismatch.load(Ordering::SeqCst) => {
            tracing::warn!("the server's TLS key is neither the pin nor vouched for");
            return Err(NetError::ServerIdentity);
        }
        Err(e) => return Err(NetError::Connect(format!("TLS: {e}"))),
    };
    let exporter = stream
        .get_ref()
        .1
        .export_keying_material(
            [0u8; AUTH_TLS_EXPORTER_LEN],
            AUTH_TLS_EXPORTER_LABEL,
            Some(&[]),
        )
        .map_err(|e| NetError::Connect(format!("TLS exporter: {e}")))?;
    let decided = *decision.lock().unwrap_or_else(PoisonError::into_inner);
    let after = decided.map_or_else(|| trust.clone(), |d| trust.after(&d));
    if after.pin != trust.pin {
        tracing::info!(seq = after.seq, "following the server's rotated TLS key");
    }
    Ok(PinnedStream {
        stream,
        exporter,
        trust: after,
    })
}
