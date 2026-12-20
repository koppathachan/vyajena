//! Push delivery shared by the notifier and its callers (change
//! `notifier-service`, lifted from the chat server's `push` module).
//!
//! - Delivery, used only by the `vyajena-notify` daemon, the one holder of the
//!   push keys (push-notifier: Notifier is the only holder of push credentials):
//!   [`Providers`] (FCM HTTP v1 and APNs over HTTP/2, retries and backoff), the
//!   payload builder and its allow-list ([`payload`]), and the egress proxy
//!   ([`proxy`]).
//! - The caller side (push-notifier: Callers depend on a notifier interface): the
//!   [`Notifier`] trait, [`LocalSocketNotifier`], [`LoggingNotifier`] and the
//!   `[notifier]` config section ([`NotifierConfig`]).

#![forbid(unsafe_code)]

mod apns;
mod config;
mod fcm;
mod http;
mod jwt;
mod notifier;
pub mod payload;
pub mod pb;
pub mod proxy;

use std::time::Duration;

use rustls_pki_types::CertificateDer;

pub use apns::ApnsProvider;
pub use config::{
    APNS_KEY_PREFIX, ApnsKey, Credentials, FCM_SERVICE_ACCOUNT_FILE, FcmServiceAccount,
    PushConfigError, PushSettings,
};
pub use fcm::FcmProvider;
pub use notifier::{
    LocalSocketNotifier, LoggingNotifier, Notifier, NotifierConfig, NotifierConfigError,
    SendResult, Target,
};
pub use pb::RejectReason;

/// The only text a chat wake shows, on every platform, for every message
/// (message-delivery: Content-free wake pings; owner, 2026-11-16).
pub const WAKE_TEXT: &str = "New message";

/// Collapse key / tag / `apns-collapse-id` of a chat wake: a new wake replaces
/// the shown one.
pub const COLLAPSE_KEY: &str = "wake";

/// What one push carries: one of the two closed kinds (push-notifier: The
/// notifier builds every payload from a closed allow-list).
#[derive(Clone, PartialEq, Eq)]
pub enum Payload {
    /// The chat server's content-free wake; `queued` messages wait for the
    /// device (APNs shows the number, FCM ignores it).
    Wake {
        /// Messages queued for the device.
        queued: u32,
    },
    /// The referee's game push, sealed to one device.
    Sealed {
        /// The device's game push key id.
        kid: Vec<u8>,
        /// nonce || AEAD ciphertext.
        ciphertext: Vec<u8>,
    },
}

impl Payload {
    /// The kind, for logs.
    pub fn kind(&self) -> payload::Kind {
        match self {
            Self::Wake { .. } => payload::Kind::Wake,
            Self::Sealed { .. } => payload::Kind::Sealed,
        }
    }
}

impl std::fmt::Debug for Payload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the count, the key id or the ciphertext (push-notifier: Notifier
        // logs name no token).
        f.write_str(self.kind().as_str())
    }
}

/// What became of one delivery to a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The platform accepted it.
    Sent,
    /// The platform says the token is no longer valid.
    TokenInvalid,
    /// Not sent: overload after the retries, the platform unreachable, an error.
    Dropped,
    /// No credentials for the token's platform.
    NoCredentials,
    /// The token's platform is unknown.
    UnknownPlatform,
    /// The payload is outside the allow-list of its kind.
    Refused,
}

impl Delivery {
    /// For logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::TokenInvalid => "token_invalid",
            Self::Dropped => "dropped",
            Self::NoCredentials => "no_credentials",
            Self::UnknownPlatform => "unknown_platform",
            Self::Refused => "refused",
        }
    }
}

/// The token's platform name for logs.
pub fn platform_name(token: &pb::PushToken) -> &'static str {
    pb::PushPlatform::try_from(token.platform)
        .map(|p| p.as_str_name())
        .unwrap_or("PUSH_PLATFORM_UNKNOWN")
}

/// Sends one payload to one token. [`Providers`] is the real one; the notifier's
/// tests use fakes.
#[tonic::async_trait]
pub trait Deliver: Send + Sync + 'static {
    /// Delivers `payload` to `token`, with the retries of [`Options`].
    async fn deliver(&self, token: &pb::PushToken, payload: &Payload) -> Delivery;
}

/// Where the providers send, and how they retry. [`Options::default`] is the
/// real thing; tests point it at fake servers.
#[derive(Debug, Clone)]
pub struct Options {
    /// FCM's base URL (`https://fcm.googleapis.com`).
    pub fcm_base: String,
    /// APNs production (`https://api.push.apple.com`).
    pub apns_production: String,
    /// APNs sandbox (`https://api.sandbox.push.apple.com`), for Xcode builds.
    pub apns_sandbox: String,
    /// The CONNECT proxy every request goes through (`http://host:port`).
    pub proxy: Option<String>,
    /// Extra trusted roots on top of the webpki roots (tests only).
    pub extra_roots: Vec<CertificateDer<'static>>,
    /// The first backoff on 429/5xx; it doubles per retry.
    pub backoff_base: Duration,
    /// Retries after the first attempt.
    pub max_retries: u32,
    /// A backoff longer than this drops the push at once (the gate still waits).
    pub max_wait: Duration,
    /// Per HTTP request.
    pub request_timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            fcm_base: "https://fcm.googleapis.com".into(),
            apns_production: "https://api.push.apple.com".into(),
            apns_sandbox: "https://api.sandbox.push.apple.com".into(),
            proxy: None,
            extra_roots: Vec::new(),
            backoff_base: Duration::from_secs(1),
            max_retries: 3,
            max_wait: Duration::from_secs(60),
            request_timeout: Duration::from_secs(10),
        }
    }
}

/// The real providers, one per platform that has credentials; a token of a
/// platform without one is [`Delivery::NoCredentials`].
pub struct Providers {
    fcm: Option<FcmProvider>,
    apns: Option<ApnsProvider>,
}

impl Providers {
    /// Builds the providers for `credentials`.
    pub fn new(
        credentials: Credentials,
        settings: &PushSettings,
        options: &Options,
    ) -> Result<Self, PushConfigError> {
        let mut options = options.clone();
        if settings.proxy.is_some() {
            options.proxy = settings.proxy.clone();
        }
        let fcm = match credentials.fcm {
            Some(account) => Some(FcmProvider::new(account, &options)?),
            None => None,
        };
        let apns = match credentials.apns {
            Some(key) => Some(ApnsProvider::new(
                key,
                settings.apns_team_id.clone(),
                settings.apns_topic.clone(),
                &options,
            )?),
            None => None,
        };
        Ok(Self { fcm, apns })
    }

    /// Reads `push.toml` and its credentials folder and builds the providers.
    pub fn load(path: &std::path::Path, options: &Options) -> Result<Self, PushConfigError> {
        let settings = PushSettings::load(path)?;
        let credentials = Credentials::load(&settings.credentials_dir)?;
        Self::new(credentials, &settings, options)
    }

    /// Whether FCM pushes are really sent.
    pub fn has_fcm(&self) -> bool {
        self.fcm.is_some()
    }

    /// Whether APNs pushes are really sent.
    pub fn has_apns(&self) -> bool {
        self.apns.is_some()
    }
}

#[tonic::async_trait]
impl Deliver for Providers {
    async fn deliver(&self, token: &pb::PushToken, payload: &Payload) -> Delivery {
        match pb::PushPlatform::try_from(token.platform) {
            Ok(pb::PushPlatform::Fcm) => match &self.fcm {
                Some(fcm) => fcm.send(&token.token, payload).await,
                None => Delivery::NoCredentials,
            },
            Ok(pb::PushPlatform::Apns) => match &self.apns {
                Some(apns) => apns.send(&token.token, payload).await,
                None => Delivery::NoCredentials,
            },
            _ => Delivery::UnknownPlatform,
        }
    }
}
