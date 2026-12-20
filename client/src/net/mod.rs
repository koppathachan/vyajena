//! The connection to the server (client-runtime: Connection lifecycle; client-core
//! task 4.2).
//!
//! - [`tls`]: TLS 1.3 to the relay address, accepting the server only by the
//!   SHA-256 pin of its SubjectPublicKeyInfo (wire-transport: gRPC over HTTP/2
//!   and pinned TLS on TCP 443).
//! - [`conn`]: one gRPC channel over one such connection, its TLS exporter
//!   value, challenge authentication and session tokens (wire-transport:
//!   Session authentication).
//! - [`backoff`]: reconnect delays.
//!
//! The `Connect` stream, heartbeats, token renewal and reconnecting are run by
//! the engine ([`crate::engine`]), which owns the connection.

pub mod backoff;
pub mod conn;
pub mod tls;

pub use backoff::Backoff;
pub use conn::{Conn, ResumeToken, Session};
pub use tls::ServerTrust;

/// What a stored account says about the server.
pub(crate) fn account_trust(account: &crate::store::AccountRow) -> ServerTrust {
    ServerTrust {
        pin: account.tls_pin,
        authority: account.tls_rotation_authority,
        seq: account.tls_rotation_seq,
        server_id: account.server_id.clone(),
    }
}

/// Why talking to the server failed.
#[derive(Debug, Clone, thiserror::Error)]
pub enum NetError {
    /// The server presented a TLS key that does not match the pin: not the server
    /// from the invite (client-runtime: Connection lifecycle, "Wrong pin").
    #[error("the server's TLS key does not match the pinned key")]
    ServerIdentity,
    /// The TCP, TLS or HTTP/2 connection could not be made or broke.
    #[error("cannot reach the server: {0}")]
    Connect(String),
    /// The server answered an RPC with an error.
    #[error("the server refused: {0}")]
    Rpc(#[from] tonic::Status),
    /// The server's answer was not what the contract says.
    #[error("unexpected answer from the server: {0}")]
    Protocol(String),
}

impl NetError {
    /// The server's minimum app version, when the server refused this app as
    /// older than it (wire-transport: Minimum app version is enforced).
    pub fn update_required(&self) -> Option<&str> {
        let NetError::Rpc(status) = self else {
            return None;
        };
        if status.code() != tonic::Code::FailedPrecondition {
            return None;
        }
        status
            .metadata()
            .get(protocol::wire_transport::app_version::MIN_APP_VERSION_METADATA_KEY)?
            .to_str()
            .ok()
    }
}
