//! The caller side of the notifier (push-notifier: Callers depend on a notifier
//! interface; notifier-service design D11).
//!
//! Callers hold one `Arc<dyn Notifier>`, chosen at start by their `[notifier]`
//! config section ([`NotifierConfig`]):
//!
//! - `socket = "<path>"`: [`LocalSocketNotifier`], gRPC over that Unix socket;
//! - no section: [`LoggingNotifier`], which logs and sends nothing;
//! - `endpoint = ...` (the remote notifier) or both keys: refused at start,
//!   because the remote notifier is not built.
//!
//! There is no fallback between them at run time: a notifier that cannot be
//! reached is [`SendResult::NotSent`] (push-notifier: Callers degrade when the
//! notifier is down).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use protocol::push_notifier::NOTIFY_CALL_TIMEOUT;
use tonic::transport::{Channel, Endpoint};

use crate::pb::notifier_client::NotifierClient;
use crate::{Payload, RejectReason, pb, platform_name};

/// Whom a push goes to.
#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    /// A device's push token, passed through (design D9: no handles).
    Token(pb::PushToken),
}

impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the token itself (push-notifier: Notifier logs name no token).
        match self {
            Self::Token(token) => write!(f, "Token({})", platform_name(token)),
        }
    }
}

/// What became of one send, as the caller sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendResult {
    /// The platform accepted it.
    Sent,
    /// The token is dead: the caller deletes it.
    TokenInvalid,
    /// Not sent for now; try again after this long, if the caller retries.
    RetryLater(Duration),
    /// Refused: a caller bug, never retried.
    Rejected(RejectReason),
    /// The notifier could not be reached: unreachable, refused, or past
    /// [`NOTIFY_CALL_TIMEOUT`].
    NotSent,
}

impl SendResult {
    /// For logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::TokenInvalid => "token_invalid",
            Self::RetryLater(_) => "retry_later",
            Self::Rejected(_) => "rejected",
            Self::NotSent => "not_sent",
        }
    }
}

/// Sends one push through the notifier. Callers never see a transport.
#[tonic::async_trait]
pub trait Notifier: Send + Sync + 'static {
    /// Sends `payload` to `target`.
    async fn send(&self, target: Target, payload: Payload) -> SendResult;
}

/// The notifier used with no `[notifier]` section (tests, local runs, the review
/// server): logs the platform and kind and sends nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoggingNotifier;

#[tonic::async_trait]
impl Notifier for LoggingNotifier {
    async fn send(&self, target: Target, payload: Payload) -> SendResult {
        let Target::Token(token) = &target;
        tracing::info!(
            platform = platform_name(token),
            kind = payload.kind().as_str(),
            "push (logging notifier: nothing sent)"
        );
        SendResult::Sent
    }
}

/// The notifier daemon on a local Unix socket (notifier-service design D2).
#[derive(Clone)]
pub struct LocalSocketNotifier {
    client: NotifierClient<Channel>,
    path: PathBuf,
}

impl std::fmt::Debug for LocalSocketNotifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalSocketNotifier")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl LocalSocketNotifier {
    /// A notifier on the socket at `path`. Connects lazily, on the first send,
    /// and again after the notifier restarts.
    pub fn new(path: &Path) -> Self {
        let socket = path.to_path_buf();
        // The URI is a placeholder: the connector below always dials the socket.
        let channel = Endpoint::from_static("http://notifier.invalid")
            .connect_timeout(Duration::from_secs(5))
            .connect_with_connector_lazy(tower::service_fn(move |_: tonic::transport::Uri| {
                let socket = socket.clone();
                async move {
                    let stream = tokio::net::UnixStream::connect(socket).await?;
                    Ok::<_, std::io::Error>(TokioIo::new(stream))
                }
            }));
        Self {
            client: NotifierClient::new(channel),
            path: path.to_path_buf(),
        }
    }

    /// The socket path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[tonic::async_trait]
impl Notifier for LocalSocketNotifier {
    async fn send(&self, target: Target, payload: Payload) -> SendResult {
        let Target::Token(token) = target;
        let payload = match payload {
            Payload::Wake { queued } => pb::send_request::Payload::Wake(pb::WakePayload { queued }),
            Payload::Sealed { kid, ciphertext } => {
                pb::send_request::Payload::Sealed(pb::SealedPayload { kid, ciphertext })
            }
        };
        let request = pb::SendRequest {
            target: Some(pb::Target {
                to: Some(pb::target::To::Token(token)),
            }),
            payload: Some(payload),
        };
        let mut client = self.client.clone();
        let answer = tokio::time::timeout(NOTIFY_CALL_TIMEOUT, client.send(request)).await;
        let response = match answer {
            Ok(Ok(response)) => response.into_inner(),
            Ok(Err(status)) => {
                tracing::debug!(code = ?status.code(), "notifier call failed");
                return SendResult::NotSent;
            }
            Err(_) => return SendResult::NotSent,
        };
        match pb::SendOutcome::try_from(response.outcome) {
            Ok(pb::SendOutcome::Sent) => SendResult::Sent,
            Ok(pb::SendOutcome::TokenInvalid) => SendResult::TokenInvalid,
            Ok(pb::SendOutcome::RetryLater) => {
                let after = response
                    .retry_after
                    .and_then(|d| Duration::try_from(d).ok())
                    .unwrap_or_default();
                SendResult::RetryLater(after)
            }
            Ok(pb::SendOutcome::Rejected) => SendResult::Rejected(
                RejectReason::try_from(response.reason).unwrap_or(RejectReason::Unspecified),
            ),
            _ => SendResult::NotSent,
        }
    }
}

/// Why a `[notifier]` section was refused; the caller does not start.
#[derive(Debug, thiserror::Error)]
pub enum NotifierConfigError {
    /// `[notifier]` is not a table.
    #[error("`notifier` must be a table")]
    NotATable,
    /// A field the section does not know.
    #[error("config field `notifier.{0}` is unknown")]
    Unknown(String),
    /// `socket` is not a non-empty string.
    #[error("`notifier.socket` must be a non-empty path")]
    Socket,
    /// `endpoint` names the remote notifier, which is not built.
    #[error("`notifier.endpoint` names a remote notifier, which is not built; use `socket`")]
    RemoteNotBuilt,
    /// Both `socket` and `endpoint` are set.
    #[error("`notifier` sets both `socket` and `endpoint`; set exactly one")]
    Both,
}

/// The implementation a caller's `[notifier]` section chooses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum NotifierConfig {
    /// No section: [`LoggingNotifier`].
    #[default]
    Logging,
    /// `socket = "<path>"`: [`LocalSocketNotifier`].
    LocalSocket(PathBuf),
}

impl NotifierConfig {
    /// Reads the caller's `[notifier]` section (`None` when absent); a relative
    /// socket path is from `base`.
    pub fn from_toml(
        section: Option<&toml::Value>,
        base: &Path,
    ) -> Result<Self, NotifierConfigError> {
        let Some(section) = section else {
            return Ok(Self::Logging);
        };
        let toml::Value::Table(table) = section else {
            return Err(NotifierConfigError::NotATable);
        };
        if let Some(unknown) = table
            .keys()
            .find(|key| !matches!(key.as_str(), "socket" | "endpoint"))
        {
            return Err(NotifierConfigError::Unknown(unknown.clone()));
        }
        match (table.get("socket"), table.get("endpoint")) {
            (Some(_), Some(_)) => Err(NotifierConfigError::Both),
            (None, Some(_)) => Err(NotifierConfigError::RemoteNotBuilt),
            (Some(toml::Value::String(path)), None) if !path.trim().is_empty() => {
                Ok(Self::LocalSocket(base.join(path)))
            }
            (Some(_), None) => Err(NotifierConfigError::Socket),
            (None, None) => Ok(Self::Logging),
        }
    }

    /// The notifier this config names.
    pub fn build(&self) -> Arc<dyn Notifier> {
        match self {
            Self::Logging => Arc::new(LoggingNotifier),
            Self::LocalSocket(path) => Arc::new(LocalSocketNotifier::new(path)),
        }
    }
}
