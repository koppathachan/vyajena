//! `vyajena-notify`: the loopback push notifier (push-notifier; change
//! `notifier-service`).
//!
//! The only process that holds the APNs and FCM keys. It serves one RPC,
//! `Notifier.Send`, on Unix sockets only, one per caller role:
//!
//! - `chat.sock` ([`Role::Chat`], the chat server) may send only wakes;
//! - `game.sock` ([`Role::Game`], the referee) may send only sealed game pushes.
//!
//! The socket a call arrives on is the caller's role. Who may open each socket is
//! decided by its file's group, set by systemd's socket units (design D2, spike
//! S1). The notifier builds every body itself from the typed payload, checks it
//! against its kind's allow-list, applies the rate ceilings, sends with retries
//! and answers one outcome. It stores no token, and its logs name none.

#![forbid(unsafe_code)]

pub mod pb;

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use protocol::push_notifier::{CHAT_SOCKET, Ceiling, GAME_SOCKET, NOTIFY_RUNTIME_DIR, ceiling};
use push::payload::{Kind, sealed_sizes_ok};
use push::{Deliver, Delivery, Payload, PushConfigError, PushSettings};
use tokio::net::UnixListener;
use tokio_stream::wrappers::UnixListenerStream;

use crate::pb::notifier_server::NotifierServer;
use crate::pb::{RejectReason, SendOutcome, SendRequest, SendResponse};

/// A caller's role, decided by the socket its call arrived on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// The chat server, on `chat.sock`: wakes only.
    Chat,
    /// The game referee, on `game.sock`: sealed game pushes only.
    Game,
}

impl Role {
    /// For logs, and the name of its systemd socket (`FileDescriptorName=`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Game => "game",
        }
    }

    /// The role a systemd socket name stands for.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "chat" => Some(Self::Chat),
            "game" => Some(Self::Game),
            _ => None,
        }
    }

    /// The one payload kind this role may send (push-notifier: The caller's
    /// socket decides what it may send).
    pub fn may_send(self) -> Kind {
        match self {
            Self::Chat => Kind::Wake,
            Self::Game => Kind::Sealed,
        }
    }
}

/// The send history the rate ceilings count, in memory only (design D6).
#[derive(Default)]
struct Ceilings {
    per_token: HashMap<(Role, String), VecDeque<SystemTime>>,
    per_role: HashMap<Role, VecDeque<SystemTime>>,
}

const HOUR: Duration = Duration::from_secs(60 * 60);
/// Above this many tracked tokens, a send also prunes every stale entry.
const PRUNE_ABOVE: usize = 10_000;

fn prune(sends: &mut VecDeque<SystemTime>, now: SystemTime) {
    while sends
        .front()
        .is_some_and(|at| now.duration_since(*at).is_ok_and(|age| age >= HOUR))
    {
        sends.pop_front();
    }
}

impl Ceilings {
    /// Counts one send to `fingerprint` from `role` at `now`, if the ceilings
    /// allow it.
    fn take(&mut self, role: Role, fingerprint: &str, now: SystemTime) -> Ceiling {
        if self.per_token.len() > PRUNE_ABOVE {
            self.per_token.retain(|_, sends| {
                prune(sends, now);
                !sends.is_empty()
            });
        }
        let token = self
            .per_token
            .entry((role, fingerprint.to_owned()))
            .or_default();
        prune(token, now);
        let all = self.per_role.entry(role).or_default();
        prune(all, now);
        let answer = ceiling(token.make_contiguous(), all.make_contiguous(), now);
        if answer == Ceiling::Allowed {
            token.push_back(now);
            all.push_back(now);
        }
        answer
    }
}

/// The notifier's send logic, shared by every socket.
pub struct Core {
    deliver: Arc<dyn Deliver>,
    ceilings: Mutex<Ceilings>,
    fingerprint_key: ring::hmac::Key,
    retry_after: Duration,
}

impl Core {
    /// A core that delivers through `deliver` and answers a dropped delivery
    /// `RETRY_LATER` after `retry_after` (the providers' `max_wait`). The log
    /// fingerprint key is made here, at random, and never stored (design D7).
    pub fn new(deliver: Arc<dyn Deliver>, retry_after: Duration) -> Result<Self, StartError> {
        let rng = ring::rand::SystemRandom::new();
        let fingerprint_key = ring::hmac::Key::generate(ring::hmac::HMAC_SHA256, &rng)
            .map_err(|_| StartError::Random)?;
        Ok(Self {
            deliver,
            ceilings: Mutex::new(Ceilings::default()),
            fingerprint_key,
            retry_after,
        })
    }

    /// The token's fingerprint for logs and rate counters: the first 8 hex
    /// digits of HMAC-SHA256 under this run's key (push-notifier: Notifier logs
    /// name no token).
    pub fn fingerprint(&self, token: &str) -> String {
        let tag = ring::hmac::sign(&self.fingerprint_key, token.as_bytes());
        tag.as_ref()
            .iter()
            .take(4)
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// One `Notifier.Send` from a caller on `role`'s socket (push-notifier: The
    /// notifier retries and reports one outcome).
    pub async fn send(&self, role: Role, request: SendRequest) -> SendResponse {
        let payload = match request.payload {
            Some(pb::send_request::Payload::Wake(wake)) => Payload::Wake {
                queued: wake.queued,
            },
            Some(pb::send_request::Payload::Sealed(sealed)) => Payload::Sealed {
                kid: sealed.kid,
                ciphertext: sealed.ciphertext,
            },
            None => return self.answer(role, None, None, rejected(RejectReason::Payload)),
        };
        let kind = payload.kind();
        if role.may_send() != kind {
            return self.answer(role, Some(kind), None, rejected(RejectReason::Role));
        }
        let Some(pb::Target {
            to: Some(pb::target::To::Token(token)),
        }) = request.target
        else {
            return self.answer(role, Some(kind), None, rejected(RejectReason::Platform));
        };
        let token = push::pb::PushToken {
            platform: token.platform,
            token: token.token,
        };
        if let Payload::Sealed { kid, ciphertext } = &payload
            && !sealed_sizes_ok(kid, ciphertext)
        {
            return self.answer(
                role,
                Some(kind),
                Some(&token),
                rejected(RejectReason::Payload),
            );
        }
        let fingerprint = self.fingerprint(&token.token);
        let allowed = self
            .ceilings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(role, &fingerprint, SystemTime::now());
        if let Ceiling::Exceeded { retry_after } = allowed {
            return self.answer(role, Some(kind), Some(&token), retry_later(retry_after));
        }
        let response = match self.deliver.deliver(&token, &payload).await {
            Delivery::Sent => outcome(SendOutcome::Sent),
            Delivery::TokenInvalid => outcome(SendOutcome::TokenInvalid),
            Delivery::Dropped => retry_later(self.retry_after),
            Delivery::NoCredentials => rejected(RejectReason::NoCredentials),
            Delivery::UnknownPlatform => rejected(RejectReason::Platform),
            Delivery::Refused => rejected(RejectReason::Payload),
        };
        self.answer(role, Some(kind), Some(&token), response)
    }

    /// Logs one send: role, platform, kind, outcome and the token fingerprint;
    /// never the token, key id, ciphertext or count (design D7).
    fn answer(
        &self,
        role: Role,
        kind: Option<Kind>,
        token: Option<&push::pb::PushToken>,
        response: SendResponse,
    ) -> SendResponse {
        let outcome = response.outcome().as_str_name();
        let reason = response.reason().as_str_name();
        let platform = token.map_or("none", push::platform_name);
        let fingerprint = token.map_or_else(String::new, |t| self.fingerprint(&t.token));
        let kind = kind.map_or("none", Kind::as_str);
        let role = role.as_str();
        match response.outcome() {
            SendOutcome::Rejected => {
                tracing::warn!(role, platform, kind, outcome, reason, token = %fingerprint, "push")
            }
            _ => tracing::info!(role, platform, kind, outcome, token = %fingerprint, "push"),
        }
        response
    }
}

fn outcome(outcome: SendOutcome) -> SendResponse {
    SendResponse {
        outcome: outcome as i32,
        retry_after: None,
        reason: RejectReason::Unspecified as i32,
    }
}

fn rejected(reason: RejectReason) -> SendResponse {
    SendResponse {
        reason: reason as i32,
        ..outcome(SendOutcome::Rejected)
    }
}

fn retry_later(after: Duration) -> SendResponse {
    SendResponse {
        retry_after: prost_types::Duration::try_from(after).ok(),
        ..outcome(SendOutcome::RetryLater)
    }
}

/// `Notifier.Send` on one role's socket.
struct RoleService {
    role: Role,
    core: Arc<Core>,
}

#[tonic::async_trait]
impl pb::notifier_server::Notifier for RoleService {
    async fn send(
        &self,
        request: tonic::Request<SendRequest>,
    ) -> Result<tonic::Response<SendResponse>, tonic::Status> {
        Ok(tonic::Response::new(
            self.core.send(self.role, request.into_inner()).await,
        ))
    }
}

/// Why the notifier did not start or stopped.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// `push.toml` or the credentials (including their modes).
    #[error(transparent)]
    Push(#[from] PushConfigError),
    /// A notifier field of `push.toml`.
    #[error("push config field `{field}` {reason}")]
    Field {
        /// The field.
        field: &'static str,
        /// What is wrong.
        reason: &'static str,
    },
    /// A socket could not be made or taken.
    #[error("socket {path}: {source}")]
    Socket {
        /// The socket path or systemd name.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// systemd passed a socket the notifier does not know, or not both.
    #[error("systemd sockets must be exactly `chat` and `game`, found {0:?}")]
    SystemdSockets(Vec<String>),
    /// The system's random source failed.
    #[error("the system random source failed")]
    Random,
    /// Serving failed.
    #[error("serving: {0}")]
    Serve(#[from] tonic::transport::Error),
}

/// The notifier's config: `push.toml`'s fields plus its two socket paths, used
/// when systemd does not pass the sockets (local runs and tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The credentials folder, the egress proxy, the APNs team and topic.
    pub push: PushSettings,
    /// `chat_socket`, default `/run/vyajena-notify/chat.sock`.
    pub chat_socket: PathBuf,
    /// `game_socket`, default `/run/vyajena-notify/game.sock`.
    pub game_socket: PathBuf,
}

impl Settings {
    /// Reads and checks the config file.
    pub fn load(path: &Path) -> Result<Self, StartError> {
        let text = std::fs::read_to_string(path).map_err(|source| PushConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml(&text, path.parent().unwrap_or_else(|| Path::new(".")))
    }

    /// Parses and checks config text; relative paths are from `base`.
    pub fn from_toml(text: &str, base: &Path) -> Result<Self, StartError> {
        const CHAT: &str = "chat_socket";
        const GAME: &str = "game_socket";
        let (push, table) = PushSettings::from_toml_with(text, base, &[CHAT, GAME])?;
        let socket = |field: &'static str, default: &str| -> Result<PathBuf, StartError> {
            match table.get(field) {
                None => Ok(Path::new(NOTIFY_RUNTIME_DIR).join(default)),
                Some(toml::Value::String(path)) if !path.trim().is_empty() => Ok(base.join(path)),
                Some(_) => Err(StartError::Field {
                    field,
                    reason: "must be a non-empty path",
                }),
            }
        };
        Ok(Self {
            push,
            chat_socket: socket(CHAT, CHAT_SOCKET)?,
            game_socket: socket(GAME, GAME_SOCKET)?,
        })
    }
}

/// Binds a role's socket at `path`, mode 0660, replacing a stale one. Used
/// without systemd; under systemd the socket units make the sockets, with the
/// role's group (design D2, spike S1).
pub fn bind(path: &Path) -> Result<UnixListener, StartError> {
    let error = |source| StartError::Socket {
        path: path.to_path_buf(),
        source,
    };
    if path.exists() {
        std::fs::remove_file(path).map_err(error)?;
    }
    let listener = UnixListener::bind(path).map_err(error)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660)).map_err(error)?;
    Ok(listener)
}

/// The sockets systemd passed (`LISTEN_FDS`, named by `FileDescriptorName=`), or
/// `None` when it passed none.
pub fn systemd_sockets() -> Result<Option<Vec<(Role, UnixListener)>>, StartError> {
    let mut fds = listenfd::ListenFd::from_env();
    if fds.len() == 0 {
        return Ok(None);
    }
    let names: Vec<String> = std::env::var("LISTEN_FDNAMES")
        .unwrap_or_default()
        .split(':')
        .map(str::to_owned)
        .collect();
    let error = |name: &str| {
        let path = PathBuf::from(name);
        move |source| StartError::Socket { path, source }
    };
    let mut sockets = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let Some(role) = Role::from_name(name) else {
            return Err(StartError::SystemdSockets(names));
        };
        let Some(listener) = fds.take_unix_listener(index).map_err(error(name))? else {
            return Err(StartError::SystemdSockets(names));
        };
        listener.set_nonblocking(true).map_err(error(name))?;
        sockets.push((role, UnixListener::from_std(listener).map_err(error(name))?));
    }
    let mut roles: Vec<Role> = sockets.iter().map(|(role, _)| *role).collect();
    roles.dedup();
    if sockets.len() != 2 || roles.len() != 2 {
        return Err(StartError::SystemdSockets(names));
    }
    Ok(Some(sockets))
}

/// Serves `Notifier.Send` on each role's socket until `shutdown` completes
/// (push-notifier: One send call over local sockets). Nothing else listens.
pub async fn serve(
    sockets: Vec<(Role, UnixListener)>,
    core: Arc<Core>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), StartError> {
    let (stop, stopped) = tokio::sync::watch::channel(());
    tokio::spawn(async move {
        shutdown.await;
        drop(stop);
    });
    let mut servers = tokio::task::JoinSet::new();
    for (role, listener) in sockets {
        let service = NotifierServer::new(RoleService {
            role,
            core: core.clone(),
        });
        let mut stopped = stopped.clone();
        servers.spawn(
            tonic::transport::Server::builder()
                .add_service(service)
                .serve_with_incoming_shutdown(UnixListenerStream::new(listener), async move {
                    let _ = stopped.changed().await;
                }),
        );
    }
    while let Some(done) = servers.join_next().await {
        if let Ok(result) = done {
            result?;
        }
    }
    Ok(())
}
