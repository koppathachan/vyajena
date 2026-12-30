//! server-runtime: Configuration. One TOML file, read at start; a missing or invalid
//! setting stops the server with an error naming the field.
//!
//! ```toml
//! server_id = "chat"                       # the `<server_id>` in every user id
//! admin_username = "akira"               # the admin is `<admin_username>@<server_id>`
//! listen_address = "127.0.0.1:8443"      # where the server listens (TLS)
//! public_address = "relay.example:443"   # optional: put in invite payloads
//! database_path = "data/server.sqlite"       # relative paths: from the config file's folder
//! key_dir = "data/keys"
//! display_name = "Family"                # optional: the server's human name,
//!                                        #   shown as "Family (chat)". At most 40
//!                                        #   characters, no control characters.
//!
//! [blob_store]                           # optional: without it, images are off
//! backend = "filesystem"
//! path = "/mnt/vyajena-blobs"            # a stable path, the same on every start
//!
//! [app]                                  # optional: app-version advisories for
//!                                        #   the update nudge (change
//!                                        #   `update-nudge`). Each is optional and
//!                                        #   defaults to unset, advertised then as
//!                                        #   the empty string (no nudge). Applied
//!                                        #   on restart.
//! latest_version = "1.6.0"               # below it the app shows a dismissible
//!                                        #   "update available" banner.
//! min_version = "1.4.0"                  # enforced: the server refuses every app
//!                                        #   request below it (wire-transport:
//!                                        #   Minimum app version is enforced), and
//!                                        #   the app shows a blocking "please
//!                                        #   update" screen.
//!
//! [recovery]                             # optional: break-glass admin reset
//! passphrase = "..."                     # if set, `server admin-reset` also needs
//!                                        #   this passphrase (defense-in-depth on
//!                                        #   top of host access; admin-recovery).
//!
//! [[federation_link]]                    # optional, repeatable: a peer server to
//!                                        #   federate with (server-federation).
//!                                        #   Host access is the authority to add
//!                                        #   or remove one, as for [recovery].
//! peer_server_id = "games"               # the peer's server_id, bound to the
//!                                        #   pin: the link refuses a peer that
//!                                        #   presents the pinned key but claims a
//!                                        #   different server_id (impersonation).
//! peer_relay_address = "peer.example:443" # the peer's relay, as host:port
//! peer_tls_spki_sha256 = "..."           #   the peer's 32-byte TLS SPKI SHA-256
//!                                        #   pin, base64url without padding (the
//!                                        #   same value a client pins).
//! peer_rotation_authority = "..."        # optional: the peer's TLS rotation
//!                                        #   authority public key, 64 hex digits
//!                                        #   (its `rotate-tls public`). With it
//!                                        #   the link follows the peer's TLS key
//!                                        #   rotations; without it only the pin.
//! scope = "games"                        # optional operator label; empty is
//!                                        #   unrestricted.
//! dial = true                            # optional, default true: whether this
//!                                        #   server dials the peer. The two
//!                                        #   servers keep ONE link (D2); set
//!                                        #   dial = false on exactly one side so
//!                                        #   only the other dials and this side
//!                                        #   only accepts. Both still send over
//!                                        #   the one link once it is up.
//!
//! [referee_account]                      # optional, ONLY on a game server: its
//!                                        #   one service account, the game referee
//!                                        #   (service-accounts). Provisioned,
//!                                        #   rotated (new key) or revoked (section
//!                                        #   removed) at start, each audited.
//! username = "referee"                   # never a user's, never admin_username.
//! identity_public_key = "<64 hex digits>" # the key `refereed identity` prints.
//!
//! [game]                                 # optional, ONLY on a chat server
//! referee = "referee@<game server id>"   #   the federated referee its clients add
//!                                        #   to game groups; never this server's
//!                                        #   own id, never with [referee_account].
//! kinds = ["pipopipette", "vyrds"]       # optional: the games that referee
//!                                        #   plays (vyrds-games). Absent or
//!                                        #   empty: Pipopipette alone. Needs
//!                                        #   `referee`; an unknown name refuses
//!                                        #   to start.
//!
//! [notifier]                             # optional: where wake pings go
//! socket = "/run/vyajena-notify/chat.sock" #   (push-notifier). Absent: each ping
//!                                        #   is only logged. `endpoint` (the
//!                                        #   remote notifier) is not built and is
//!                                        #   refused.
//!
//! [review]                               # optional: ONLY on the store reviewers'
//! reusable_admin_invite = true           #   server. One admin invite that never
//!                                        #   expires; each use takes over the admin
//!                                        #   seat (review-admin-invite). Never set
//!                                        #   it on a server with real members.
//!
//! [limits]                               # optional: every field defaults to the
//!                                        # built-in value, so an absent table or
//!                                        # field keeps today's behaviour. Durations
//!                                        # are whole seconds; applied on restart.
//! inactivity_timeout = 2592000           # 30 days: idle before a device is quiet.
//!                                        #   No new messages are kept for it then,
//!                                        #   and a member may pause it.
//! queue_entry_ttl = 2592000              # 30 days: a returning device only gets
//!                                        #   messages newer than this; more costs
//!                                        #   server storage.
//! commit_log_ttl = 5184000               # 60 days: how long a commit (COMMIT /
//!                                        #   PROPOSAL / WELCOME) is kept for a device
//!                                        #   that has not acked it. Must be >=
//!                                        #   queue_entry_ttl; below
//!                                        #   inactivity_timeout + queue_entry_ttl
//!                                        #   the server warns, because a returning
//!                                        #   device may not be able to read messages
//!                                        #   still held for it.
//! queue_cap = 20000                      # messages kept per device before it is
//!                                        #   marked undeliverable; twice that while
//!                                        #   it is connected and reading them.
//! pause_enabled = true                   # false: no further quiet device is paused;
//!                                        #   paused ones still return by themselves.
//! pause_return_limit = 15552000          # 180 days: a device paused for longer
//!                                        #   returns only after a person agreed.
//! offer_interval = 10                    # a newcomer is offered to the next
//!                                        # lobby device after this long
//! stream_idle_timeout = 90               # seconds idle before a stream is reaped.
//! http2_keepalive_interval = 30          # seconds between HTTP/2 keepalive PINGs.
//! http2_keepalive_timeout = 20           # seconds before an unanswered PING closes it.
//! invite_ttl = 604800                    # 7 days.
//! blob_ttl = 2592000                     # 30 days.
//! challenge_ttl = 60                     # seconds an auth challenge is valid.
//! dedup_min_retention = 2592000          # 30 days; keep >= queue_entry_ttl.
//! wake_ping_min_interval = 60            # min seconds between nudge wake pushes per device.
//! new_message_ping_min_interval = 10     # min seconds between message wake pushes per device.
//! catch_up_max = 5                       # bounded catch-up push attempts per backlog.
//! sweep_interval = 60                    # seconds between periodic sweeps.
//! max_blob_store_bytes = 1073741824      # 1 GiB blob-store ceiling.
//! max_uploads_per_device_per_hour = 60
//! max_video_blob_bytes = 5242880         # the one blob cap (video-messages);
//!                                        #   clamped into [image cap, 8 MiB];
//!                                        #   default 5 MiB. Edit + restart, no
//!                                        #   rebuild. A 30 s clip is about 4 MB.
//! max_game_box_rows = 25                 # largest game box-grid side rows
//! max_game_box_cols = 25                 #   and cols (la-pipopipette); each
//!                                        #   clamped into [2, 25], default 25.
//!                                        #   Advertised only; server stays blind.
//! ```
//!
//! The effective configuration (all limits and the non-secret base settings) is
//! logged once at startup, so the operator can see what is in force.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The server's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// This server's server id: the part after `@` in every user id.
    pub server_id: String,
    /// The admin's username; the admin is `<admin_username>@<server_id>`.
    pub admin_username: String,
    /// The TCP address the TLS listener binds to.
    pub listen_address: SocketAddr,
    /// `host:port` clients dial (the relay), written into invite payloads.
    /// Defaults to `listen_address`.
    pub public_address: String,
    /// The SQLite database file.
    pub database_path: PathBuf,
    /// The folder holding the TLS and MLS external sender private keys.
    pub key_dir: PathBuf,
    /// The operator's human-readable name for this server, advertised as
    /// `ServerInfo.display_name`. `None` when unset or empty.
    pub display_name: Option<String>,
    /// Where encrypted image blobs are kept; `None` turns images off
    /// (blob-store: Pluggable storage backend).
    pub blob_store: Option<BlobStoreConfig>,
    /// Operator-tunable, server-enforced limits (server-runtime: Configuration).
    /// Every field defaults to the built-in value, so an absent `[limits]`
    /// table keeps today's behaviour.
    pub limits: Limits,
    /// Break-glass admin-reset settings (admin-recovery: Reset needs genuine
    /// host access). An absent `[recovery]` table means host access alone
    /// authorises `server admin-reset`.
    pub recovery: Recovery,
    /// Store-review settings (device-identity: Reusable review admin invite).
    /// An absent `[review]` table turns them all off.
    pub review: Review,
    /// App-version advisories advertised on `ServerInfo` for the update nudge
    /// (app-ui: Update nudge). An absent `[app]` table, or an absent field,
    /// advertises the empty string and triggers no nudge.
    pub app: App,
    /// server-federation: Admin-to-admin federation link. The peers this server
    /// federates with, each pinning a peer's TLS key (D1). Declared by the
    /// operator with host access, the authority to add or remove a link (as for
    /// `[recovery]`/`[review]`); an absent `[[federation_link]]` means this server
    /// federates with no peer.
    pub federation_links: Vec<ConfiguredLink>,
    /// Where wake pings go (server-runtime: Wake pings go through the notifier):
    /// `[notifier] socket = "<path>"` is the local notifier daemon; an absent
    /// `[notifier]` table logs each ping and sends nothing.
    pub notifier: crate::push::NotifierConfig,
    /// service-accounts: Service account is provisioned from host config. The
    /// `[referee_account]` section, if any.
    pub referee_account: Option<protocol::service_accounts::ServiceAccountConfig>,
    /// The `[game]` section: the referee this server offers its clients.
    pub game: Game,
}

/// The `[game]` section (service-accounts: The server offers one referee to its
/// clients).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Game {
    /// The federated referee's user id, `<username>@<server_id>`, on another
    /// server than this one (service-accounts: The referee lives on its own game
    /// server).
    pub referee: Option<String>,
    /// vyrds-games: Vyrds is offered only when the referee plays it. The
    /// `GameKind` numbers of `kinds`, the games the referee plays; empty when
    /// the setting is absent or empty, which means Pipopipette alone.
    pub kinds: Vec<u32>,
}

impl Game {
    /// The offered referee as `(username, server_id)`.
    pub fn referee_parts(&self) -> Option<(&str, &str)> {
        self.referee.as_deref()?.rsplit_once('@')
    }
}

/// One `[[federation_link]]` entry: the shared [`protocol::server_federation::FederationLink`]
/// token (peer server_id, relay, TLS pin, scope) plus this server's local operational choice
/// of whether to dial the peer. The token mirrors the client invite and is the
/// same on both sides; `dial` is local and is how an operator keeps the pair to
/// one link (D2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredLink {
    /// The shared federation-link token.
    pub link: protocol::server_federation::FederationLink,
    /// Whether this server dials the peer (default `true`). Set `false` on one
    /// side so only the other dials; both still send over the one link.
    pub dial: bool,
}

/// The optional app-version advisories (change `update-nudge`). Each is an
/// operator-set dotted-numeric app version advertised on `ServerInfo`; the
/// server enforces `min_version`. Both default to unset, so an absent `[app]`
/// table (or field) advertises the empty string and the client shows no nudge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct App {
    /// The latest published app version; below it the app shows a dismissible
    /// "update available" banner.
    pub latest_version: Option<String>,
    /// The minimum app version this server still speaks to: the server refuses
    /// an app below it, which shows a blocking "please update" screen
    /// (wire-transport: Minimum app version is enforced).
    pub min_version: Option<String>,
}

/// Settings only the store reviewers' server sets (change
/// `review-admin-invite`). All off by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Review {
    /// The server keeps one admin invite that never expires and is never used
    /// up; each `Devices.Register` with it takes over the admin seat.
    pub reusable_admin_invite: bool,
}

/// Optional defense-in-depth for the break-glass admin reset. When
/// `passphrase` is set, `server admin-reset` additionally requires that exact
/// passphrase; absent, filesystem access to the data directory is the only
/// authority (admin-recovery: Reset needs genuine host access).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recovery {
    /// The operator passphrase `admin-reset` must be given, if any.
    pub passphrase: Option<String>,
}

/// The server-enforced, operator-tunable limits. Each field defaults to the
/// built-in constant; `[limits]` in the TOML overrides individual values,
/// applied on restart. Client-side timings are not configurable here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Not connected for this long, a member device is quiet
    /// (`INACTIVITY_TIMEOUT`).
    pub inactivity_timeout: Duration,
    /// How long an undelivered queued entry is kept (`QUEUE_ENTRY_TTL`).
    pub queue_entry_ttl: Duration,
    /// How long a commit-log entry (`COMMIT` / `PROPOSAL` / `WELCOME`) is kept for
    /// a device that has not acknowledged it (`COMMIT_LOG_TTL`). The explicit
    /// bound on commit-log growth now that inactivity no longer removes devices;
    /// SHALL be `>= queue_entry_ttl`.
    pub commit_log_ttl: Duration,
    /// Per-device queue length before the device is marked inactive (`QUEUE_CAP`).
    pub queue_cap: usize,
    /// Whether quiet devices are paused (device-pause: A quiet device is paused).
    /// Off, no new pause is asked for or accepted; self-rejoin goes on working.
    pub pause_enabled: bool,
    /// A device paused for longer than this returns only after a person agreed
    /// (`PAUSE_RETURN_LIMIT`).
    pub pause_return_limit: Duration,
    /// Idle before a `Connect` stream is reaped (`STREAM_IDLE_TIMEOUT`).
    pub stream_idle_timeout: Duration,
    /// Interval between HTTP/2 keepalive PINGs on an idle `Connect` connection
    /// (`HTTP2_KEEPALIVE_INTERVAL`).
    pub http2_keepalive_interval: Duration,
    /// How long an unanswered HTTP/2 keepalive PING waits before the connection is
    /// closed (`HTTP2_KEEPALIVE_TIMEOUT`).
    pub http2_keepalive_timeout: Duration,
    /// How long a created invite is usable (`INVITE_TTL`).
    pub invite_ttl: Duration,
    /// How long a newcomer waits for one lobby device to let it in before the
    /// next is asked (`OFFER_INTERVAL`).
    pub offer_interval: Duration,
    /// How long a stored blob is kept (`BLOB_TTL`).
    pub blob_ttl: Duration,
    /// Auth challenge validity (`CHALLENGE_TTL`).
    pub challenge_ttl: Duration,
    /// Minimum retention of dedup records (`DEDUP_MIN_RETENTION`).
    pub dedup_min_retention: Duration,
    /// Minimum interval between nudge wake pushes to one device
    /// (`WAKE_PING_MIN_INTERVAL`).
    pub wake_ping_min_interval: Duration,
    /// Minimum interval between wake pushes for a newly-queued notifiable message to
    /// one device (`NEW_MESSAGE_PING_MIN_INTERVAL`).
    pub new_message_ping_min_interval: Duration,
    /// Bounded catch-up push attempts for one backlog (`CATCH_UP_MAX`).
    pub catch_up_max: u32,
    /// How often the periodic sweep runs (`SWEEP_INTERVAL`, server-local).
    pub sweep_interval: Duration,
    /// Blob-store disk ceiling in bytes (`MAX_BLOB_STORE_BYTES`).
    pub max_blob_store_bytes: u64,
    /// Blob uploads allowed per device per hour (`MAX_UPLOADS_PER_DEVICE_PER_HOUR`).
    pub max_uploads_per_device_per_hour: u32,
    /// The one maximum blob ciphertext size the server enforces on every
    /// `Blobs.UploadBlob` and advertises in `ServerInfo.Limits`
    /// (video-messages: Config-driven limit). The operator's
    /// `max_video_blob_bytes` is clamped into
    /// `[protocol::blob_store::MAX_BLOB_BYTES, protocol::video::MAX_VIDEO_BYTES]`;
    /// an absent value uses `protocol::video::DEFAULT_MAX_VIDEO_BYTES`. Changing
    /// it is a config edit and restart, no rebuild.
    pub max_video_blob_bytes: u64,
    /// The largest box-grid side a game may use, advertised in
    /// `ServerInfo.Limits.max_game_box_rows` / `_cols` (la-pipopipette:
    /// Config-driven limit). The operator's `max_game_box_rows` /
    /// `max_game_box_cols` are each clamped into
    /// `[protocol::games::MIN_BOX_SIDE, protocol::games::MAX_BOX_SIDE]`; an absent
    /// value uses the hard ceiling `protocol::games::MAX_BOX_SIDE`. The server
    /// still never reads a game — this only bounds the board a starter may pick.
    /// Changing it is a config edit and restart, no rebuild.
    pub max_game_box_rows: u32,
    /// The largest box-grid side on the horizontal axis; see
    /// [`Limits::max_game_box_rows`].
    pub max_game_box_cols: u32,
}

/// The default sweep interval (server-local; no `protocol` const).
const DEFAULT_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

impl Default for Limits {
    fn default() -> Self {
        Self {
            inactivity_timeout: protocol::group_membership::INACTIVITY_TIMEOUT,
            queue_entry_ttl: protocol::message_delivery::QUEUE_ENTRY_TTL,
            commit_log_ttl: protocol::message_delivery::COMMIT_LOG_TTL,
            queue_cap: protocol::message_delivery::QUEUE_CAP,
            pause_enabled: true,
            pause_return_limit: protocol::self_rejoin::PAUSE_RETURN_LIMIT,
            stream_idle_timeout: protocol::wire_transport::STREAM_IDLE_TIMEOUT,
            http2_keepalive_interval: protocol::wire_transport::HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: protocol::wire_transport::HTTP2_KEEPALIVE_TIMEOUT,
            invite_ttl: protocol::device_identity::INVITE_TTL,
            offer_interval: protocol::invite_proof::OFFER_INTERVAL,
            blob_ttl: protocol::blob_store::BLOB_TTL,
            challenge_ttl: protocol::wire_transport::CHALLENGE_TTL,
            dedup_min_retention: protocol::message_delivery::DEDUP_MIN_RETENTION,
            wake_ping_min_interval: protocol::message_delivery::WAKE_PING_MIN_INTERVAL,
            new_message_ping_min_interval:
                protocol::message_delivery::NEW_MESSAGE_PING_MIN_INTERVAL,
            catch_up_max: protocol::message_delivery::CATCH_UP_MAX,
            sweep_interval: DEFAULT_SWEEP_INTERVAL,
            max_blob_store_bytes: protocol::blob_store::MAX_BLOB_STORE_BYTES,
            max_uploads_per_device_per_hour: protocol::blob_store::MAX_UPLOADS_PER_DEVICE_PER_HOUR,
            // Unset config: the built-in default (video-messages: Config-driven limit).
            max_video_blob_bytes: protocol::video::clamp_max_blob_bytes(None),
            // Unset config: the hard ceiling (la-pipopipette: Config-driven limit).
            max_game_box_rows: protocol::games::MAX_BOX_SIDE,
            max_game_box_cols: protocol::games::MAX_BOX_SIDE,
        }
    }
}

/// Which blob-store backend holds the ciphertext, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobStoreConfig {
    /// Files in one directory: the stable path the drive is mounted at.
    Filesystem {
        /// The directory, which must already exist; the server never creates it.
        path: PathBuf,
    },
}

/// The config field names, as written in the TOML file.
pub mod field {
    /// `server_id`
    pub const SERVER_ID: &str = "server_id";
    /// `admin_username`
    pub const ADMIN_USERNAME: &str = "admin_username";
    /// `listen_address`
    pub const LISTEN_ADDRESS: &str = "listen_address";
    /// `public_address`
    pub const PUBLIC_ADDRESS: &str = "public_address";
    /// `database_path`
    pub const DATABASE_PATH: &str = "database_path";
    /// `key_dir`
    pub const KEY_DIR: &str = "key_dir";
    /// `display_name`
    pub const DISPLAY_NAME: &str = "display_name";
    /// `[blob_store]`
    pub const BLOB_STORE: &str = "blob_store";
    /// `blob_store.backend`
    pub const BLOB_STORE_BACKEND: &str = "blob_store.backend";
    /// `blob_store.path`
    pub const BLOB_STORE_PATH: &str = "blob_store.path";
    /// `[limits]`
    pub const LIMITS: &str = "limits";
    /// `[recovery]`
    pub const RECOVERY: &str = "recovery";
    /// `recovery.passphrase`
    pub const RECOVERY_PASSPHRASE: &str = "recovery.passphrase";
    /// `[review]`
    pub const REVIEW: &str = "review";
    /// `review.reusable_admin_invite`
    pub const REVIEW_REUSABLE_ADMIN_INVITE: &str = "review.reusable_admin_invite";
    /// `[app]`
    pub const APP: &str = "app";
    /// `app.latest_version`
    pub const APP_LATEST_VERSION: &str = "app.latest_version";
    /// `app.min_version`
    pub const APP_MIN_VERSION: &str = "app.min_version";
    /// `[[federation_link]]`
    pub const FEDERATION_LINK: &str = "federation_link";
    /// `[notifier]`
    pub const NOTIFIER: &str = "notifier";
    /// `[referee_account]`
    pub const REFEREE_ACCOUNT: &str = "referee_account";
    /// `referee_account.username`
    pub const REFEREE_ACCOUNT_USERNAME: &str = "referee_account.username";
    /// `referee_account.identity_public_key`
    pub const REFEREE_ACCOUNT_IDENTITY_PUBLIC_KEY: &str = "referee_account.identity_public_key";
    /// `[game]`
    pub const GAME: &str = "game";
    /// `game.referee`
    pub const GAME_REFEREE: &str = "game.referee";
    /// `[game] kinds`.
    pub const GAME_KINDS: &str = "game.kinds";
    /// `federation_link.peer_server_id`
    pub const FEDERATION_LINK_PEER_SERVER_ID: &str = "federation_link.peer_server_id";
    /// `federation_link.peer_relay_address`
    pub const FEDERATION_LINK_PEER_RELAY_ADDRESS: &str = "federation_link.peer_relay_address";
    /// `federation_link.peer_tls_spki_sha256`
    pub const FEDERATION_LINK_PEER_TLS_SPKI_SHA256: &str = "federation_link.peer_tls_spki_sha256";
    /// `federation_link.peer_rotation_authority`
    pub const FEDERATION_LINK_PEER_ROTATION_AUTHORITY: &str =
        "federation_link.peer_rotation_authority";
    /// `federation_link.scope`
    pub const FEDERATION_LINK_SCOPE: &str = "federation_link.scope";
    /// `federation_link.dial`
    pub const FEDERATION_LINK_DIAL: &str = "federation_link.dial";

    pub(super) const ALL: &[&str] = &[
        SERVER_ID,
        ADMIN_USERNAME,
        LISTEN_ADDRESS,
        PUBLIC_ADDRESS,
        DATABASE_PATH,
        KEY_DIR,
        DISPLAY_NAME,
        BLOB_STORE,
        LIMITS,
        RECOVERY,
        REVIEW,
        APP,
        FEDERATION_LINK,
        NOTIFIER,
        REFEREE_ACCOUNT,
        GAME,
    ];

    /// The known fields inside the `[limits]` table.
    pub(super) const LIMITS_FIELDS: &[&str] = &[
        "inactivity_timeout",
        "queue_entry_ttl",
        "commit_log_ttl",
        "queue_cap",
        "pause_enabled",
        "pause_return_limit",
        "offer_interval",
        "stream_idle_timeout",
        "http2_keepalive_interval",
        "http2_keepalive_timeout",
        "invite_ttl",
        "blob_ttl",
        "challenge_ttl",
        "dedup_min_retention",
        "wake_ping_min_interval",
        "new_message_ping_min_interval",
        "catch_up_max",
        "sweep_interval",
        "max_blob_store_bytes",
        "max_uploads_per_device_per_hour",
        protocol::video::CONFIG_KEY,
        "max_game_box_rows",
        "max_game_box_cols",
    ];
}

/// Why the config was refused.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file could not be read.
    #[error("cannot read config file {path}: {source}")]
    Read {
        /// The config file.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The file is not valid TOML.
    #[error("config file is not valid TOML: {0}")]
    Syntax(#[from] toml::de::Error),
    /// A required setting is absent.
    #[error("config field `{field}` is missing")]
    Missing {
        /// The field name.
        field: &'static str,
    },
    /// A setting has the wrong type or an invalid value.
    #[error("config field `{field}` is invalid: {reason}")]
    Invalid {
        /// The field name.
        field: &'static str,
        /// What is wrong.
        reason: String,
    },
    /// A setting the server does not know (often a typo).
    #[error("config field `{field}` is unknown")]
    Unknown {
        /// The field name as written.
        field: String,
    },
}

impl ConfigError {
    /// The field the error is about, if any.
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::Missing { field } | Self::Invalid { field, .. } => Some(field),
            Self::Unknown { field } => Some(field),
            Self::Read { .. } | Self::Syntax(_) => None,
        }
    }
}

impl Config {
    /// Reads and checks a config file. Relative paths in it are resolved from
    /// the file's folder, so the server can be started from anywhere.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        Self::from_toml(&text, base)
    }

    /// Parses and checks config text. Relative paths are resolved from `base`.
    pub fn from_toml(text: &str, base: &Path) -> Result<Self, ConfigError> {
        let table: toml::Table = text.parse()?;
        if let Some(unknown) = table.keys().find(|key| !field::ALL.contains(&key.as_str())) {
            return Err(ConfigError::Unknown {
                field: unknown.clone(),
            });
        }

        let server_id = required_str(&table, field::SERVER_ID)?;
        check_user_id_part(field::SERVER_ID, &server_id)?;
        let admin_username = required_str(&table, field::ADMIN_USERNAME)?;
        check_user_id_part(field::ADMIN_USERNAME, &admin_username)?;

        let listen_text = required_str(&table, field::LISTEN_ADDRESS)?;
        let listen_address: SocketAddr = listen_text.parse().map_err(|_| ConfigError::Invalid {
            field: field::LISTEN_ADDRESS,
            reason: format!("{listen_text:?} is not an IP address and port"),
        })?;

        let public_address = match optional_str(&table, field::PUBLIC_ADDRESS)? {
            Some(address) => {
                check_host_port(field::PUBLIC_ADDRESS, &address)?;
                address
            }
            None => listen_address.to_string(),
        };

        let database_path = base.join(required_str(&table, field::DATABASE_PATH)?);
        let key_dir = base.join(required_str(&table, field::KEY_DIR)?);
        let display_name = display_name(&table)?;
        let blob_store = blob_store(&table, base)?;
        let limits = limits(&table)?;
        let recovery = recovery(&table)?;
        let review = review(&table)?;
        let app = app(&table)?;
        let federation_links = federation_links(&table)?;
        let notifier = crate::push::NotifierConfig::from_toml(table.get(field::NOTIFIER), base)
            .map_err(|error| ConfigError::Invalid {
                field: field::NOTIFIER,
                reason: error.to_string(),
            })?;
        let referee_account = referee_account(&table, &admin_username)?;
        let game = game(&table, &server_id, referee_account.is_some())?;

        Ok(Self {
            server_id,
            admin_username,
            listen_address,
            public_address,
            database_path,
            key_dir,
            display_name,
            blob_store,
            limits,
            recovery,
            review,
            app,
            federation_links,
            notifier,
            referee_account,
            game,
        })
    }

    /// The admin's user id in its textual form, `<admin_username>@<server_id>`.
    pub fn admin_user_id(&self) -> String {
        format!("{}@{}", self.admin_username, self.server_id)
    }
}

/// The longest server display name, in characters, after trimming.
pub const MAX_DISPLAY_NAME_CHARS: usize = 40;

/// Checks a server display name: trimmed, at most
/// [`MAX_DISPLAY_NAME_CHARS`] characters, no control characters. An empty
/// value is unset (`None`).
pub fn check_display_name(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) {
        return Err("must not contain control characters".into());
    }
    let chars = trimmed.chars().count();
    if chars > MAX_DISPLAY_NAME_CHARS {
        return Err(format!(
            "is {chars} characters, at most {MAX_DISPLAY_NAME_CHARS} allowed"
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

/// The optional top-level `display_name`.
fn display_name(table: &toml::Table) -> Result<Option<String>, ConfigError> {
    match table.get(field::DISPLAY_NAME) {
        None => Ok(None),
        Some(toml::Value::String(value)) => {
            check_display_name(value).map_err(|reason| ConfigError::Invalid {
                field: field::DISPLAY_NAME,
                reason,
            })
        }
        Some(other) => Err(ConfigError::Invalid {
            field: field::DISPLAY_NAME,
            reason: format!("must be a string, found {}", other.type_str()),
        }),
    }
}

/// The `[blob_store]` table, if there is one.
fn blob_store(table: &toml::Table, base: &Path) -> Result<Option<BlobStoreConfig>, ConfigError> {
    let Some(value) = table.get(field::BLOB_STORE) else {
        return Ok(None);
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::BLOB_STORE,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["backend", "path"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::BLOB_STORE),
        });
    }
    let text = |key: &str, name: &'static str| match sub.get(key) {
        None => Err(ConfigError::Missing { field: name }),
        Some(toml::Value::String(value)) if !value.trim().is_empty() => Ok(value.clone()),
        Some(toml::Value::String(_)) => Err(ConfigError::Invalid {
            field: name,
            reason: "must not be empty".into(),
        }),
        Some(other) => Err(ConfigError::Invalid {
            field: name,
            reason: format!("must be a string, found {}", other.type_str()),
        }),
    };
    match text("backend", field::BLOB_STORE_BACKEND)?.as_str() {
        "filesystem" => Ok(Some(BlobStoreConfig::Filesystem {
            path: base.join(text("path", field::BLOB_STORE_PATH)?),
        })),
        other => Err(ConfigError::Invalid {
            field: field::BLOB_STORE_BACKEND,
            reason: format!("{other:?} is not a known backend (only \"filesystem\")"),
        }),
    }
}

/// The `[limits]` table. Every field is optional and defaults to the built-in
/// value; durations are whole seconds, counts and byte sizes are integers. A
/// present field must be a positive integer within sane bounds, and
/// `pause_enabled` a boolean.
fn limits(table: &toml::Table) -> Result<Limits, ConfigError> {
    let mut limits = Limits::default();
    let Some(value) = table.get(field::LIMITS) else {
        return Ok(limits);
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::LIMITS,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    if let Some(unknown) = sub
        .keys()
        .find(|k| !field::LIMITS_FIELDS.contains(&k.as_str()))
    {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::LIMITS),
        });
    }

    if let Some(n) = pos_int(sub, "inactivity_timeout")? {
        limits.inactivity_timeout = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "queue_entry_ttl")? {
        limits.queue_entry_ttl = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "commit_log_ttl")? {
        limits.commit_log_ttl = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "queue_cap")? {
        limits.queue_cap = usize::try_from(n).unwrap_or(usize::MAX);
    }
    if let Some(value) = sub.get("pause_enabled") {
        limits.pause_enabled = value.as_bool().ok_or_else(|| ConfigError::Invalid {
            field: "pause_enabled",
            reason: format!("must be true or false, found {}", value.type_str()),
        })?;
    }
    if let Some(n) = pos_int(sub, "pause_return_limit")? {
        limits.pause_return_limit = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "stream_idle_timeout")? {
        limits.stream_idle_timeout = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "http2_keepalive_interval")? {
        limits.http2_keepalive_interval = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "http2_keepalive_timeout")? {
        limits.http2_keepalive_timeout = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "invite_ttl")? {
        limits.invite_ttl = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "offer_interval")? {
        limits.offer_interval = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "blob_ttl")? {
        limits.blob_ttl = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "challenge_ttl")? {
        limits.challenge_ttl = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "dedup_min_retention")? {
        limits.dedup_min_retention = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "wake_ping_min_interval")? {
        limits.wake_ping_min_interval = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "new_message_ping_min_interval")? {
        limits.new_message_ping_min_interval = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "catch_up_max")? {
        limits.catch_up_max = bounded_u32("catch_up_max", n)?;
    }
    if let Some(n) = pos_int(sub, "sweep_interval")? {
        limits.sweep_interval = Duration::from_secs(n);
    }
    if let Some(n) = pos_int(sub, "max_blob_store_bytes")? {
        let min = protocol::blob_store::MAX_BLOB_BYTES as u64;
        if n < min {
            return Err(ConfigError::Invalid {
                field: "max_blob_store_bytes",
                reason: format!("must be at least one blob ({min} bytes)"),
            });
        }
        limits.max_blob_store_bytes = n;
    }
    if let Some(n) = pos_int(sub, "max_uploads_per_device_per_hour")? {
        limits.max_uploads_per_device_per_hour = bounded_u32("max_uploads_per_device_per_hour", n)?;
    }
    // video-messages: Config-driven limit. A present value is clamped into the
    // safe range rather than rejected (the scenario "Config beyond the ceiling"
    // clamps, and a value below the image cap is raised to it), so a generous
    // config still starts the server.
    if let Some(n) = pos_int(sub, protocol::video::CONFIG_KEY)? {
        limits.max_video_blob_bytes = protocol::video::clamp_max_blob_bytes(Some(n));
    }
    // la-pipopipette: Config-driven limit. Each present value is clamped into
    // `[MIN_BOX_SIDE, MAX_BOX_SIDE]` rather than rejected, so a generous config
    // still starts the server; the server never reads a game.
    if let Some(n) = pos_int(sub, "max_game_box_rows")? {
        limits.max_game_box_rows =
            protocol::games::clamp_box_side_max(u32::try_from(n).unwrap_or(u32::MAX));
    }
    if let Some(n) = pos_int(sub, "max_game_box_cols")? {
        limits.max_game_box_cols =
            protocol::games::clamp_box_side_max(u32::try_from(n).unwrap_or(u32::MAX));
    }
    // server-runtime: commit_log_ttl SHALL be >= queue_entry_ttl, so a device is
    // never behind on commits while still within its application window. Refuse
    // to start, naming the field, if it is shorter.
    if limits.commit_log_ttl < limits.queue_entry_ttl {
        return Err(ConfigError::Invalid {
            field: "commit_log_ttl",
            reason: format!(
                "must be >= queue_entry_ttl ({}s), is {}s",
                limits.queue_entry_ttl.as_secs(),
                limits.commit_log_ttl.as_secs()
            ),
        });
    }
    Ok(limits)
}

/// The `[recovery]` table, if there is one. Only `passphrase` is known; it must
/// be a non-empty string when present (admin-recovery: Reset needs genuine host
/// access).
fn recovery(table: &toml::Table) -> Result<Recovery, ConfigError> {
    let Some(value) = table.get(field::RECOVERY) else {
        return Ok(Recovery::default());
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::RECOVERY,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["passphrase"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::RECOVERY),
        });
    }
    let passphrase = match sub.get("passphrase") {
        None => None,
        Some(toml::Value::String(value)) if !value.is_empty() => Some(value.clone()),
        Some(toml::Value::String(_)) => {
            return Err(ConfigError::Invalid {
                field: field::RECOVERY_PASSPHRASE,
                reason: "must not be empty".into(),
            });
        }
        Some(other) => {
            return Err(ConfigError::Invalid {
                field: field::RECOVERY_PASSPHRASE,
                reason: format!("must be a string, found {}", other.type_str()),
            });
        }
    };
    Ok(Recovery { passphrase })
}

/// The `[review]` table, if there is one. Only `reusable_admin_invite` (a
/// boolean) is known (device-identity: Reusable review admin invite).
fn review(table: &toml::Table) -> Result<Review, ConfigError> {
    let Some(value) = table.get(field::REVIEW) else {
        return Ok(Review::default());
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::REVIEW,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["reusable_admin_invite"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::REVIEW),
        });
    }
    let reusable_admin_invite = match sub.get("reusable_admin_invite") {
        None => false,
        Some(toml::Value::Boolean(value)) => *value,
        Some(other) => {
            return Err(ConfigError::Invalid {
                field: field::REVIEW_REUSABLE_ADMIN_INVITE,
                reason: format!("must be true or false, found {}", other.type_str()),
            });
        }
    };
    Ok(Review {
        reusable_admin_invite,
    })
}

/// The `[app]` table, if there is one (change `update-nudge`). `latest_version`
/// and `min_version` are each optional and, when present, must be a non-empty
/// dotted-numeric app version (e.g. `"1.6.0"`); an absent table or field is
/// unset and advertised as the empty string. The server enforces `min_version`
/// (wire-transport: Minimum app version is enforced); `latest_version` is advisory.
fn app(table: &toml::Table) -> Result<App, ConfigError> {
    let Some(value) = table.get(field::APP) else {
        return Ok(App::default());
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::APP,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["latest_version", "min_version"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::APP),
        });
    }
    Ok(App {
        latest_version: version_field(sub, "latest_version", field::APP_LATEST_VERSION)?,
        min_version: version_field(sub, "min_version", field::APP_MIN_VERSION)?,
    })
}

/// The `[[federation_link]]` array, if any (server-federation: Admin-to-admin
/// federation link). Each entry declares a peer to federate with: its
/// `server_id` (bound to the pin, H1), its relay address (`host:port`), its
/// 32-byte TLS SPKI SHA-256 pin (base64url without padding, the same value a
/// client pins), and an optional `scope` label. An absent array means this server
/// federates with no peer. Host access is the authority to add or remove a link
/// (D1).
fn federation_links(table: &toml::Table) -> Result<Vec<ConfiguredLink>, ConfigError> {
    use base64::Engine as _;
    use protocol::server_federation::{FederationLink, TLS_SPKI_SHA256_LEN};

    let Some(value) = table.get(field::FEDERATION_LINK) else {
        return Ok(Vec::new());
    };
    let toml::Value::Array(entries) = value else {
        return Err(ConfigError::Invalid {
            field: field::FEDERATION_LINK,
            reason: format!(
                "must be an array of [[federation_link]] tables, found {}",
                value.type_str()
            ),
        });
    };
    const KNOWN: &[&str] = &[
        "peer_server_id",
        "peer_relay_address",
        "peer_tls_spki_sha256",
        "peer_rotation_authority",
        "scope",
        "dial",
    ];
    let mut links = Vec::with_capacity(entries.len());
    for entry in entries {
        let toml::Value::Table(sub) = entry else {
            return Err(ConfigError::Invalid {
                field: field::FEDERATION_LINK,
                reason: format!("each entry must be a table, found {}", entry.type_str()),
            });
        };
        if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
            return Err(ConfigError::Unknown {
                field: format!("{}.{unknown}", field::FEDERATION_LINK),
            });
        }

        let peer_server_id =
            required_sub_str(sub, "peer_server_id", field::FEDERATION_LINK_PEER_SERVER_ID)?;

        let peer_relay_address = required_sub_str(
            sub,
            "peer_relay_address",
            field::FEDERATION_LINK_PEER_RELAY_ADDRESS,
        )?;
        check_host_port(
            field::FEDERATION_LINK_PEER_RELAY_ADDRESS,
            &peer_relay_address,
        )?;

        let pin_text = required_sub_str(
            sub,
            "peer_tls_spki_sha256",
            field::FEDERATION_LINK_PEER_TLS_SPKI_SHA256,
        )?;
        let pin_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(pin_text.as_bytes())
            .map_err(|_| ConfigError::Invalid {
                field: field::FEDERATION_LINK_PEER_TLS_SPKI_SHA256,
                reason: "must be base64url (no padding) of the 32-byte TLS SPKI SHA-256".into(),
            })?;
        let peer_tls_spki_sha256: [u8; TLS_SPKI_SHA256_LEN] = pin_bytes
            .as_slice()
            .try_into()
            .map_err(|_| ConfigError::Invalid {
                field: field::FEDERATION_LINK_PEER_TLS_SPKI_SHA256,
                reason: format!("must decode to exactly {TLS_SPKI_SHA256_LEN} bytes"),
            })?;

        let peer_rotation_authority = match sub.get("peer_rotation_authority") {
            None => None,
            Some(toml::Value::String(value)) => {
                Some(super::server_keys::parse_hex32(value).ok_or_else(|| {
                    ConfigError::Invalid {
                        field: field::FEDERATION_LINK_PEER_ROTATION_AUTHORITY,
                        reason: "must be the 32-byte public key as 64 hex digits".into(),
                    }
                })?)
            }
            Some(other) => {
                return Err(ConfigError::Invalid {
                    field: field::FEDERATION_LINK_PEER_ROTATION_AUTHORITY,
                    reason: format!("must be a string, found {}", other.type_str()),
                });
            }
        };

        let scope = match sub.get("scope") {
            None => String::new(),
            Some(toml::Value::String(value)) => value.clone(),
            Some(other) => {
                return Err(ConfigError::Invalid {
                    field: field::FEDERATION_LINK_SCOPE,
                    reason: format!("must be a string, found {}", other.type_str()),
                });
            }
        };

        let dial = match sub.get("dial") {
            None => true,
            Some(toml::Value::Boolean(value)) => *value,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    field: field::FEDERATION_LINK_DIAL,
                    reason: format!("must be true or false, found {}", other.type_str()),
                });
            }
        };

        links.push(ConfiguredLink {
            link: FederationLink {
                peer_server_id,
                peer_relay_address,
                peer_tls_spki_sha256,
                peer_rotation_authority,
                scope,
            },
            dial,
        });
    }
    Ok(links)
}

/// The `[referee_account]` table, if any (service-accounts: Service account is
/// provisioned from host config). `username` must be a valid username other
/// than `admin_username`; `identity_public_key` an Ed25519 public key as 64 hex
/// digits.
fn referee_account(
    table: &toml::Table,
    admin_username: &str,
) -> Result<Option<protocol::service_accounts::ServiceAccountConfig>, ConfigError> {
    let Some(value) = table.get(field::REFEREE_ACCOUNT) else {
        return Ok(None);
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::REFEREE_ACCOUNT,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["username", "identity_public_key"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::REFEREE_ACCOUNT),
        });
    }
    let username = required_sub_str(sub, "username", field::REFEREE_ACCOUNT_USERNAME)?;
    check_user_id_part(field::REFEREE_ACCOUNT_USERNAME, &username)?;
    if username == admin_username {
        return Err(ConfigError::Invalid {
            field: field::REFEREE_ACCOUNT_USERNAME,
            reason: "is the admin's username; the service account needs its own".into(),
        });
    }
    let key_text = required_sub_str(
        sub,
        "identity_public_key",
        field::REFEREE_ACCOUNT_IDENTITY_PUBLIC_KEY,
    )?;
    let identity_public_key = super::server_keys::parse_hex32(&key_text)
        .filter(|key| ed25519_dalek::VerifyingKey::from_bytes(key).is_ok())
        .ok_or_else(|| ConfigError::Invalid {
            field: field::REFEREE_ACCOUNT_IDENTITY_PUBLIC_KEY,
            reason: "must be an Ed25519 public key as 64 hex digits".into(),
        })?;
    Ok(Some(protocol::service_accounts::ServiceAccountConfig {
        username,
        identity_public_key,
    }))
}

/// The `[game]` table, if any. `referee` must name a user on another server,
/// and a server with `[referee_account]` offers none (service-accounts: The
/// referee lives on its own game server). `kinds` names the games that referee
/// plays (vyrds-games: Vyrds is offered only when the referee plays it).
fn game(
    table: &toml::Table,
    server_id: &str,
    holds_service_account: bool,
) -> Result<Game, ConfigError> {
    let Some(value) = table.get(field::GAME) else {
        return Ok(Game::default());
    };
    let toml::Value::Table(sub) = value else {
        return Err(ConfigError::Invalid {
            field: field::GAME,
            reason: format!("must be a table, found {}", value.type_str()),
        });
    };
    const KNOWN: &[&str] = &["referee", "kinds"];
    if let Some(unknown) = sub.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(ConfigError::Unknown {
            field: format!("{}.{unknown}", field::GAME),
        });
    }
    let referee = match sub.get("referee") {
        None => None,
        Some(_) => Some(required_sub_str(sub, "referee", field::GAME_REFEREE)?),
    };
    protocol::service_accounts::check_offered_referee(
        server_id,
        holds_service_account,
        referee.as_deref(),
    )
    .map_err(|error| ConfigError::Invalid {
        field: field::GAME_REFEREE,
        reason: error.to_string(),
    })?;
    if let Some(referee) = &referee
        && let Some((username, server)) = referee.rsplit_once('@')
    {
        check_user_id_part(field::GAME_REFEREE, username)?;
        check_user_id_part(field::GAME_REFEREE, server)?;
    }
    let names = match sub.get("kinds") {
        None => None,
        Some(toml::Value::Array(values)) => Some(
            values
                .iter()
                .map(|value| {
                    value.as_str().ok_or_else(|| ConfigError::Invalid {
                        field: field::GAME_KINDS,
                        reason: format!("must hold strings, found {}", value.type_str()),
                    })
                })
                .collect::<Result<Vec<&str>, ConfigError>>()?,
        ),
        Some(other) => {
            return Err(ConfigError::Invalid {
                field: field::GAME_KINDS,
                reason: format!("must be an array of strings, found {}", other.type_str()),
            });
        }
    };
    let kinds = protocol::vyrds_games::configured_game_kinds(referee.is_some(), names.as_deref())
        .map_err(|error| ConfigError::Invalid {
        field: field::GAME_KINDS,
        reason: error.to_string(),
    })?;
    Ok(Game { referee, kinds })
}

/// A required non-empty string field inside a sub-table, erroring (naming the
/// field) when absent, empty or the wrong type.
fn required_sub_str(
    sub: &toml::Table,
    key: &str,
    name: &'static str,
) -> Result<String, ConfigError> {
    match sub.get(key) {
        None => Err(ConfigError::Missing { field: name }),
        Some(toml::Value::String(value)) if value.trim().is_empty() => Err(ConfigError::Invalid {
            field: name,
            reason: "must not be empty".into(),
        }),
        Some(toml::Value::String(value)) => Ok(value.clone()),
        Some(other) => Err(ConfigError::Invalid {
            field: name,
            reason: format!("must be a string, found {}", other.type_str()),
        }),
    }
}

/// An optional `[app]` version field: absent is `None`; present must be a
/// non-empty string that is a dotted sequence of decimal numbers (e.g.
/// `"1.6.0"`), or the server refuses to start naming the field.
fn version_field(
    sub: &toml::Table,
    key: &str,
    name: &'static str,
) -> Result<Option<String>, ConfigError> {
    match sub.get(key) {
        None => Ok(None),
        Some(toml::Value::String(value)) if is_dotted_numeric_version(value) => {
            Ok(Some(value.clone()))
        }
        Some(toml::Value::String(value)) => Err(ConfigError::Invalid {
            field: name,
            reason: format!("{value:?} is not a dotted numeric version like \"1.6.0\""),
        }),
        Some(other) => Err(ConfigError::Invalid {
            field: name,
            reason: format!("must be a string, found {}", other.type_str()),
        }),
    }
}

/// Whether `value` is a non-empty dotted sequence of decimal numbers (`1`,
/// `1.6`, `1.6.0`, …): at least one component, every component all ASCII
/// digits and non-empty. This is the same shape the app parses as
/// `major.minor.patch`; build metadata and pre-release suffixes are not
/// accepted here, so the operator advertises plain numeric versions.
fn is_dotted_numeric_version(value: &str) -> bool {
    !value.is_empty()
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// An optional positive integer from a `[limits]` sub-field, erroring (naming
/// the field) if present but not a positive integer.
fn pos_int(sub: &toml::Table, name: &'static str) -> Result<Option<u64>, ConfigError> {
    match sub.get(name) {
        None => Ok(None),
        Some(toml::Value::Integer(n)) if *n > 0 => Ok(Some(*n as u64)),
        Some(toml::Value::Integer(_)) => Err(ConfigError::Invalid {
            field: name,
            reason: "must be a positive integer".into(),
        }),
        Some(other) => Err(ConfigError::Invalid {
            field: name,
            reason: format!("must be a positive integer, found {}", other.type_str()),
        }),
    }
}

/// A positive integer that must fit in a `u32`.
fn bounded_u32(name: &'static str, n: u64) -> Result<u32, ConfigError> {
    u32::try_from(n).map_err(|_| ConfigError::Invalid {
        field: name,
        reason: format!("must be at most {}", u32::MAX),
    })
}

fn optional_str(table: &toml::Table, field: &'static str) -> Result<Option<String>, ConfigError> {
    match table.get(field) {
        None => Ok(None),
        Some(toml::Value::String(value)) if value.trim().is_empty() => Err(ConfigError::Invalid {
            field,
            reason: "must not be empty".into(),
        }),
        Some(toml::Value::String(value)) => Ok(Some(value.clone())),
        Some(other) => Err(ConfigError::Invalid {
            field,
            reason: format!("must be a string, found {}", other.type_str()),
        }),
    }
}

fn required_str(table: &toml::Table, field: &'static str) -> Result<String, ConfigError> {
    optional_str(table, field)?.ok_or(ConfigError::Missing { field })
}

/// What is wrong with a username or server id (one side of
/// `<username>@<server_id>`), if anything: it must be non-empty and free of
/// `@`, whitespace and control characters. Also used for the usernames the
/// admin picks in `Admin.CreateInvite`.
pub fn user_id_part_problem(value: &str) -> Option<&'static str> {
    if value.is_empty() {
        return Some("must not be empty");
    }
    if value.contains('@') {
        return Some("must not contain '@'");
    }
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Some("must not contain spaces or control characters");
    }
    None
}

/// A username or server id: one side of `<username>@<server_id>`.
fn check_user_id_part(field: &'static str, value: &str) -> Result<(), ConfigError> {
    match user_id_part_problem(value) {
        Some(reason) => Err(ConfigError::Invalid {
            field,
            reason: reason.into(),
        }),
        None => Ok(()),
    }
}

fn check_host_port(field: &'static str, value: &str) -> Result<(), ConfigError> {
    let invalid = || ConfigError::Invalid {
        field,
        reason: format!("{value:?} is not host:port"),
    };
    let (host, port) = value.rsplit_once(':').ok_or_else(invalid)?;
    if host.is_empty() || host.chars().any(char::is_whitespace) || port.parse::<u16>().is_err() {
        return Err(invalid());
    }
    Ok(())
}
