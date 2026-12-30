//! The public [`Client`] (client-core design D2).
//!
//! A device's life: [`Client::open`]; then once either [`Client::register`]
//! (first device, from an invite) or [`Client::link_request`] +
//! [`Client::complete_link`] (another device of a user); then
//! [`Client::start`], which connects and keeps the device in the group. Admin
//! actions ([`Client::create_group`], [`Client::add_user`],
//! [`Client::remove_user`], invites) and linking other devices need the
//! client to be started and connected. Messaging ([`Client::send_text`],
//! [`Client::set_profile`], [`Client::rename_group`]) stores the
//! message first and sends it whenever the engine can, so it works offline;
//! its status arrives as [`Event::SendStatus`].

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use protocol::invite_proof::InviteSecret;
use protocol::service_accounts::AccountClass;
use protocol::wire_transport::{SUPPORTED_PROTOCOL_VERSIONS, negotiate_protocol_version};
use tokio::sync::{mpsc, oneshot};

use crate::clock::{Clock, SystemClock};
use crate::device_names::DeviceName;
use crate::engine::step::switches::{GameSettings, GameSwitch};
use crate::engine::{Command, Engine, Job, Shared};
use crate::events::{
    self, Channel, Chat, ChatId, ChatKind, DeviceId, Event, EventStream, InviteInfo, Member,
    MemberPet, Message, MessageBody, MessageId, MutePrefs, MuteTarget, Presence, Profile,
    PushPlatform, PushToken, Reaction, ReaddQuestion, ReplyOriginalKind, ReportTarget, SendStatus,
    UserId,
};
use crate::identity::certificate::{self, from_timestamp};
use crate::identity::keys::{create_identity_key, identity_key};
use crate::identity::{DeviceKeys, Invite, LinkApproval, LinkRequest, Owner, PayloadError};
use crate::keystore::{KeyName, KeyStore, KeyStoreError, KeyStoreKind};
use crate::logout::LogoutRecord;
use crate::media::{MediaCache, MediaError};
use crate::messaging::ContentError;
use crate::mls::MlsError;
use crate::moderation::{Report, ReportKind};
use crate::net::{Conn, NetError, ServerTrust, Session, account_trust};
use crate::notification::{ConversationKind, NotificationSummary};
use crate::pb;
use crate::pet::{
    Bucket, DeathCause, PetBand, PetIdentity, PetSpecies, PetState, Signals, clean_name,
    derive_animation, idle_death_due, ms,
};
use crate::store::{AccountRow, OutgoingMessage, ProfileRow, Store, StoreError};
use crate::verified_identity::{ChallengeOutcome, VerifiedState};

/// The typeable "paper invite" an admin shares out of band
/// (invite-verified-identity: a paper invite is typeable and preserves pinned
/// TLS). All four fields are entered by hand on the joining device; the
/// fingerprint pins the server's TLS key with no trust-on-first-use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperInvite {
    /// The relay address (`host:port`) to connect to.
    pub relay_address: String,
    /// The user id the invite creates.
    pub user_id: UserId,
    /// The one-time invite code.
    pub code: String,
    /// The short TLS pin fingerprint, grouped for reading (e.g.
    /// `ABCD-EFGH-IJKL-MNOP`).
    pub fingerprint: String,
}

/// The app-version advisory the server advertises on `ServerInfo`
/// (update-nudge; app-ui: Update nudge), as [`Client::server_advisory`] returns
/// it. Both are the version strings the operator configured, verbatim and empty
/// when none; the core does not parse or act on them, so the app applies the
/// comparison and the fail-open rule and opens only its own compiled-in store
/// link, never a URL from the server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerAdvisory {
    /// The latest published app version, or empty when the operator set none.
    pub latest_app_version: String,
    /// The minimum app version the server still speaks to, or empty when none.
    pub min_app_version: String,
    /// The server's human-readable name, or empty when the operator set none.
    /// A label the server asserts, never an identity (app-shell: Profile tab).
    pub display_name: String,
}

/// The database file inside [`ClientConfig::data_dir`].
pub const DATABASE_FILE: &str = "vyajena2.sqlite";

/// The quote a reply to a game card carries: the game's name.
const GAME_QUOTE: &str = "Dots and Boxes";
/// What a reply to the start entry of a Vyrds game quotes.
const VYRDS_QUOTE: &str = "Vyrds";

/// How long logout waits for its game push unregisters to go out.
const GAME_PUSH_UNREGISTER_WAIT: Duration = Duration::from_secs(5);

pub use protocol::game_push::GamePushSetting;

/// How to open a [`Client`].
/// admin-roles: Server-admins. The owner-admin and the users it promoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAdmins {
    /// The owner-admin (`admin_username` in the server's config).
    pub owner: UserId,
    /// The promoted server-admins, sorted; never the owner.
    pub server_admins: Vec<UserId>,
}

/// hidden-game-groups: Games in a chat are played in its hidden game group.
/// Where a chat's own game events stand with its hidden game group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSetup {
    /// Nothing waits.
    None,
    /// Own game events wait for the group or its referee ("Setting up game…").
    SettingUp,
    /// Own game events failed after the setup wait ("Couldn't set up the
    /// game").
    Failed,
}

#[derive(Clone)]
pub struct ClientConfig {
    /// Where the database lives.
    pub data_dir: PathBuf,
    /// Where the keys live: from [`crate::keystore::open_key_store`], or a
    /// [`crate::keystore::MemoryKeyStore`] in tests.
    pub key_store: Arc<dyn KeyStore>,
    /// The clock; [`SystemClock`] unless a test moves time itself (design D7).
    pub clock: Arc<dyn Clock>,
    /// Where decrypted images are cached, or `None` for `media` inside
    /// [`ClientConfig::data_dir`]. The app points it at a folder the OS
    /// encrypts at rest and leaves out of backups (client-runtime: Image
    /// download and cache).
    pub media_dir: Option<PathBuf>,
    /// The most bytes the media cache holds before it drops the least recently
    /// shown images.
    pub media_cache_bytes: u64,
    /// game-push: where this device keeps its game push keys
    /// ([`crate::game_push::platform_keys`] unless a test passes its own).
    pub game_push_keys: Arc<dyn push_open::GamePushKeys>,
    /// game-push: the app id a registration names (the APNs topic or the
    /// Android package); empty registers nothing.
    pub push_app_id: String,
    /// The app's store version, stated on every request (wire-transport:
    /// Minimum app version is enforced); `None` states none, which a server
    /// with a minimum refuses unless the device is a service account's.
    pub app_version: Option<String>,
    /// The device's model as the platform names it ("iPhone16,2", "MacBook
    /// Air", "Pixel 9"), never the name in the system settings; `None` when the
    /// app does not know. A device nobody named is called by its model's family
    /// (read-state-sync: Device names stay between a user's own devices).
    pub device_model: Option<String>,
}

impl ClientConfig {
    /// A config on the system clock.
    pub fn new(data_dir: impl Into<PathBuf>, key_store: Arc<dyn KeyStore>) -> Self {
        Self {
            data_dir: data_dir.into(),
            key_store,
            clock: Arc::new(SystemClock),
            media_dir: None,
            media_cache_bytes: crate::media::DEFAULT_CACHE_BYTES,
            game_push_keys: crate::game_push::platform_keys(),
            push_app_id: crate::game_push::default_app_id(),
            app_version: None,
            device_model: None,
        }
    }

    /// The same config stating app `version` on every request; an empty one
    /// states none.
    pub fn with_app_version(mut self, version: impl Into<String>) -> Self {
        self.app_version = Some(version.into()).filter(|version| !version.is_empty());
        self
    }

    /// The same config for a device of `model` ([`ClientConfig::device_model`]).
    pub fn with_device_model(mut self, model: impl Into<String>) -> Self {
        self.device_model = Some(model.into());
        self
    }

    /// The same config with game push keys in `keys` (tests).
    pub fn with_game_push_keys(mut self, keys: Arc<dyn push_open::GamePushKeys>) -> Self {
        self.game_push_keys = keys;
        self
    }

    /// The same config registering for game pushes as `app_id`.
    pub fn with_push_app_id(mut self, app_id: impl Into<String>) -> Self {
        self.push_app_id = app_id.into();
        self
    }

    /// The same config with the media cache in `dir`.
    pub fn with_media_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.media_dir = Some(dir.into());
        self
    }

    /// The same config with the media cache capped at `bytes`.
    pub fn with_media_cache_bytes(mut self, bytes: u64) -> Self {
        self.media_cache_bytes = bytes;
        self
    }

    /// The same config on `clock`.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConfig")
            .field("data_dir", &self.data_dir)
            .field("key_store", &self.key_store.kind())
            .field("media_dir", &self.media_dir)
            .finish_non_exhaustive()
    }
}

/// A polaroid card to post (polaroid-cards: Post a card in a channel). Every
/// part is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardDraft {
    /// The picked file or fetched picture (JPEG, PNG, GIF or WebP).
    pub picture: Option<Vec<u8>>,
    /// The caption on the front.
    pub caption: Option<String>,
    /// The `https://` URL its button opens.
    pub link: Option<String>,
    /// The writing on the back.
    pub note: Option<String>,
}

/// Why a [`Client`] call failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ClientError {
    /// The key store failed, or there is none (see
    /// [`KeyStoreError::NoKeychain`]).
    #[error(transparent)]
    KeyStore(#[from] KeyStoreError),
    /// The local store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A blocking task could not run.
    #[error("internal task failed: {0}")]
    Task(String),
    /// Talking to the server failed; [`NetError::ServerIdentity`] means the pin
    /// did not match.
    #[error(transparent)]
    Net(#[from] NetError),
    /// OpenMLS failed.
    #[error(transparent)]
    Mls(#[from] MlsError),
    /// An invite, link request or link approval is not valid.
    #[error(transparent)]
    Payload(#[from] PayloadError),
    /// This device has no account yet (register or link first).
    #[error("this device is not registered")]
    NotRegistered,
    /// This device already has an account.
    #[error("this device is already registered")]
    AlreadyRegistered,
    /// The client is not started or not connected right now.
    #[error("not connected to the server")]
    Offline,
    /// Only the admin's devices may do this.
    #[error("only the admin can do this")]
    NotAdmin,
    /// This device holds no user identity key (it is not the user's first
    /// device), so it cannot certify another device.
    #[error("this device does not hold the user identity key")]
    NotIdentityDevice,
    /// `complete_link` without a `link_request` first.
    #[error("no link request was made on this device")]
    NoLinkRequest,
    /// A challenge answer is too weak (invite-verified-identity: Challenge
    /// answer strength and offline-guess resistance). The string says why.
    #[error("the challenge answer is too weak: {0}")]
    WeakChallengeAnswer(&'static str),
    /// Deriving a challenge proof failed (invite-verified-identity).
    #[error(transparent)]
    Challenge(#[from] protocol::invite_verified_identity::ChallengeError),
    /// The server behind the invite is not the one it names.
    #[error("the server does not match the invite: {0}")]
    ServerMismatch(String),
    /// The pasted invite has expired; a fresh one is needed (device-identity:
    /// Signup with an invite; app-ui: Invite expiry is surfaced).
    #[error("the invite has expired")]
    InviteExpired,
    /// This device is not in the group.
    #[error("this device is not in the group")]
    NoGroup,
    /// The group already exists.
    #[error("the group already exists")]
    AlreadyInGroup,
    /// This device refused a commit and cannot follow the group until it is
    /// re-added.
    #[error("this device stopped following the group: {0}")]
    Stalled(String),
    /// A user's identity key differs from the pinned one; nothing of theirs
    /// is added until the user accepts the new key
    /// ([`Client::accept_identity_key`]).
    #[error("the identity key of {0} changed")]
    IdentityKeyChanged(UserId),
    /// A fetched certificate or KeyPackage did not check out.
    #[error("a certificate does not check out: {0}")]
    Certificate(String),
    /// The server knows no such user.
    #[error("unknown user {0}")]
    UnknownUser(UserId),
    /// The user has no KeyPackages on the server yet, so they cannot be added.
    #[error("{0} has no KeyPackages yet")]
    NoKeyPackages(UserId),
    /// The commit would be larger than the handshake limit.
    #[error("the commit is larger than the server accepts")]
    TooLarge,
    /// The message would encrypt to more than the 65,536-byte ciphertext cap
    /// (message-content: Text only).
    #[error("the message is too long")]
    TooLong,
    /// A mention's range does not fit the text (message-content: Mentions).
    #[error("a mention does not fit the text")]
    InvalidMention,
    /// A card's link is not an `https://` URL a card may carry (polaroid-cards:
    /// Post a card in a channel).
    #[error("the link must start with https://")]
    InvalidCardLink,
    /// An image could not be prepared, sent or opened (message-content: Image
    /// messages).
    #[error(transparent)]
    Media(#[from] MediaError),
    /// The server no longer has the picture: its blob expired or was deleted
    /// (client-runtime: Expired media).
    #[error("the picture has expired")]
    MediaExpired,
    /// This device no longer has the picture to resend.
    #[error("the picture is not on this device any more")]
    MediaNotOnDevice,
    /// A video is longer than the 30-second cap (video-messages: Config-driven
    /// limit); the client enforces duration, which the server never sees.
    #[error("the video is longer than the limit")]
    VideoTooLong,
    /// A video's encrypted blob is over the server's advertised maximum blob size
    /// (video-messages: Config-driven limit).
    #[error("the video is larger than the server accepts")]
    VideoTooLarge,
    /// The bytes handed in are not an MP4 clip (video-messages: Video messages).
    #[error("this is not an MP4 video the app can send")]
    NotAVideo,
    /// No stored chat message has that id (client-runtime: Reply lookup).
    #[error("no such message")]
    NoSuchMessage,
    /// game-push: sealing or storing a game push registration or key failed.
    #[error("game push: {0}")]
    GamePush(String),
    /// vyrds-games: making, posting or sealing with a Vyrds key failed.
    #[error("vyrds: {0}")]
    Vyrds(String),
    /// A pet name is empty, too long or has a control character (activity-pet:
    /// Pick a pet once).
    #[error("the pet's name is not valid")]
    InvalidPetName,
    /// The user's pet is alive, so it can be neither replaced nor renamed
    /// (activity-pet: Pick a pet once).
    #[error("the pet is alive")]
    PetAlive,
    /// The server rejected the commit.
    #[error("the server rejected the commit: {0}")]
    Rejected(String),
    /// admin-roles: Admin sets reach only version 6 apps. A member's app is
    /// too old for a group with more than one admin; it must update first.
    #[error("a member's app must update before the group can have another admin")]
    MemberAppTooOld,
    /// admin-roles: a group keeps at least one admin.
    #[error("a group needs at least one admin")]
    LastAdmin,
    /// invite-proof: Any member's device lets in an invited person. These
    /// people's apps must update first.
    #[error("the apps of {0:?} must update first")]
    AppsTooOld(Vec<UserId>),
    /// invite-proof: People without a valid proof wait for the admin. Nothing but
    /// the server says who this is: compare safety numbers first.
    #[error("nothing proves who {0} is; compare safety numbers")]
    NotProven(UserId),
    /// The owner's device has not vouched for this user yet, so a newcomer would
    /// not follow them.
    #[error("the owner has not vouched for this user yet")]
    NoBadge,
    /// Another phone holds the open invite for this user; it can show it again,
    /// and any other may replace it (invite-proof: Invites are authorized by an
    /// admin's device).
    #[error("another device holds the open invite")]
    InviteOnAnotherDevice,
    /// No comparison of safety numbers with this person has begun, or there is
    /// nothing to compare.
    #[error("no comparison of safety numbers is open")]
    NoComparison,
    /// Not possible yet; retried later.
    #[error("not possible yet")]
    NotYet,

    /// No chat with that id (change `dms`).
    #[error("no such chat")]
    NoSuchChat,

    /// The server closed this DM: its peer was removed (direct-messages: DM
    /// closed on user removal).
    #[error("this DM is closed")]
    ChatClosed,

    /// The server does not know named groups yet (it lists no protocol
    /// version 3).
    #[error("the server does not support groups yet")]
    GroupsUnavailable,

    /// The server does not know channels yet (it lists no protocol version 5).
    #[error("the server does not support channels yet")]
    ChannelsUnavailable,

    /// A channel name is not 1 to 32 of `a-z`, `0-9` and `-`, or is `lobby`
    /// (channels: Admin creates a channel).
    #[error("the channel name is not valid")]
    InvalidChannelName,

    /// A channel with that name exists already and is not archived.
    #[error("a channel with that name exists")]
    ChannelExists,

    /// The server holds the most channels it allows.
    #[error("there are too many channels")]
    TooManyChannels,

    /// The server does not know DMs yet (it lists no protocol version 2).
    #[error("the server does not support DMs yet")]
    DmsUnavailable,

    /// This device may not delete that message (message-deletion: Who may
    /// delete): a non-admin in the lobby or a named group, or another user's
    /// message in a DM.
    #[error("this device may not delete that message")]
    CannotDelete,

    /// The admin account cannot be deleted from the app (account-deletion: The
    /// admin cannot self-delete through the RPC): its only reset path is the
    /// operator-only `server admin-reset` on the host.
    #[error("the admin account cannot be deleted from the app")]
    AdminCannotDelete,

    /// read-state-sync: Device names stay between a user's own devices. The name
    /// is empty, too long or has control characters.
    #[error(
        "a device name has 1 to {} bytes",
        protocol::read_state_sync::MAX_DEVICE_NAME_BYTES
    )]
    BadDeviceName,

    /// The device is not one of this user's.
    #[error("not one of your devices")]
    NotOwnDevice,

    /// Another process runs the core on this data folder (client-runtime: One
    /// running core per database): this one did not start.
    #[error("another app instance is using this device's data")]
    CoreBusy,

    /// The device-local saved-sticker library is at its cap (sticker-library:
    /// Saved sticker library): a save is refused so the app can tell the user.
    #[error("the sticker library is full")]
    StickerLibraryFull,

    /// No saved sticker has that library id (sticker-library: Saved sticker
    /// library).
    #[error("no such saved sticker")]
    NoSuchSticker,

    /// A La Pipopipette game action is not valid (change `la-pipopipette`): the
    /// board size or player count is out of bounds, the game is unknown or
    /// finished, or the move is out of turn or illegal. The core never sends a
    /// knowingly illegal move. The string says which.
    #[error("invalid game action: {0}")]
    InvalidGame(&'static str),

    /// This user has games off, so the device sends nothing of games and
    /// nothing into a game group (no-games: An opted-out device stays silent in
    /// a game group).
    #[error("games are off")]
    GamesOff,

    /// service-accounts: Clients add the referee only to game groups; No DM
    /// with a service account. This user is a service account: it joins no
    /// chat, no DM and no group but a game group, and there only as the
    /// offered referee.
    #[error("{0} is a service account")]
    ServiceAccount(UserId),

    /// The user has games off, so they are not added to a game group (no-games:
    /// Admin devices do not add opted-out members to game groups).
    #[error("{0} has games off")]
    UserGamesOff(UserId),

    /// The user is an admin of these game groups, so games cannot be turned off
    /// until they close them or hand admin to a co-admin (no-games: A
    /// game-group admin cannot turn games off).
    #[error("close or hand over the game groups first: {0:?}")]
    GameGroupAdmin(Vec<String>),
}

pub(crate) struct Running {
    pub(crate) commands: mpsc::Sender<Command>,
    task: tokio::task::JoinHandle<()>,
}

/// The device core: one per device and data directory.
pub struct Client {
    pub(crate) shared: Arc<Shared>,
    /// The data folder: one running engine per folder (client-runtime: One
    /// running core per database).
    data_dir: PathBuf,
    stream: Option<EventStream>,
    pub(crate) running: Mutex<Option<Running>>,
    /// The comparisons of safety numbers the user has begun.
    pub(crate) comparisons: Mutex<HashMap<UserId, crate::invites::OpenComparison>>,
    /// Revokes the devices that logged out offline ([`crate::logout`]).
    revoking: Mutex<Option<tokio::task::AbortHandle>>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("key_store", &self.shared.key_store.kind())
            .finish_non_exhaustive()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(running) = self.running.lock().take() {
            running.task.abort();
        }
        if let Some(revoking) = self.revoking.lock().take() {
            revoking.abort();
        }
    }
}

/// The own identity key and account class a signup pins.
struct OwnIdentity<'a> {
    public: &'a [u8],
    class: AccountClass,
    /// The owner-admin, as an invite or a link approval names them.
    owner: Option<&'a Owner>,
}

/// What a signup knows from its invite.
struct Joining<'a> {
    code: &'a str,
    user: &'a UserId,
    secret: Option<&'a InviteSecret>,
    /// The invite's authorization, if it was fetched already.
    authorization: Option<Vec<u8>>,
    owner: Option<&'a Owner>,
}

/// Runs a key store call off the async runtime (it may wait on a prompt).
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, ClientError> + Send + 'static,
) -> Result<T, ClientError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|error| ClientError::Task(error.to_string()))?
}

/// Encodes the frames of a clip as a video sticker, off the runtime.
async fn encode_frames(
    frames: crate::media::RgbaFrames,
    text: Option<crate::media::TextLayer>,
    sound: Option<Vec<u8>>,
) -> Result<crate::media::EncodedImage, ClientError> {
    blocking(move || {
        Ok(
            crate::media::video_sticker::encode_frames(&frames, text.as_ref(), sound.as_deref())
                .map_err(MediaError::from)?,
        )
    })
    .await
}

/// The session token the last run saved, to resume with (client-runtime: Resume
/// across restart). A key store error or a value this version cannot read is
/// no token: the core then runs the full handshake.
fn load_resume(store: &dyn KeyStore) -> Option<crate::net::ResumeToken> {
    match store.get(KeyName::SessionToken) {
        Ok(Some(saved)) => {
            let token = crate::net::ResumeToken::decode(&saved);
            if token.is_none() {
                tracing::warn!("the saved resume token is not readable; ignoring it");
            }
            token
        }
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(%error, "could not read the saved resume token");
            None
        }
    }
}

/// `Devices.GetServerInfo`, checked against the invite's server id and this
/// core's protocol version.
async fn checked_server_info(conn: &Conn, server_id: &str) -> Result<pb::ServerInfo, ClientError> {
    let info = conn.server_info().await?;
    if info.server_id != server_id {
        return Err(ClientError::ServerMismatch(format!(
            "it is {:?}, the invite names {server_id:?}",
            info.server_id
        )));
    }
    if negotiate_protocol_version(&info.supported_protocol_versions).is_none() {
        return Err(ClientError::ServerMismatch(format!(
            "it speaks none of the protocol versions {SUPPORTED_PROTOCOL_VERSIONS:?}"
        )));
    }
    Ok(info)
}

impl Client {
    /// Opens the client: the database in `data_dir` (created if needed) and
    /// the storage key in the key store (created on first start). The key
    /// store may block, e.g. on a macOS keychain prompt, so this runs off the
    /// async runtime.
    pub async fn open(config: ClientConfig) -> Result<Self, ClientError> {
        let ClientConfig {
            data_dir,
            key_store,
            clock,
            media_dir,
            media_cache_bytes,
            game_push_keys,
            push_app_id,
            app_version,
            device_model,
        } = config;
        let media = MediaCache::new(
            media_dir.unwrap_or_else(|| data_dir.join("media")),
            media_cache_bytes,
        );
        let keys = Arc::clone(&key_store);
        let database = data_dir.join(DATABASE_FILE);
        let store = blocking(move || Ok(Store::open(&database, keys.as_ref())?)).await?;
        let (events, stream) = events::channel();
        tracing::info!(key_store = ?key_store.kind(), "client opened");
        let client = Self {
            shared: Arc::new(Shared {
                store: Arc::new(store),
                key_store,
                clock,
                events,
                session: Mutex::new(None),
                server_knows_dms: std::sync::atomic::AtomicBool::new(false),
                server_knows_named_groups: std::sync::atomic::AtomicBool::new(false),
                server_knows_channels: std::sync::atomic::AtomicBool::new(false),
                server_knows_presence: std::sync::atomic::AtomicBool::new(false),
                max_video_blob_bytes: std::sync::atomic::AtomicU64::new(0),
                max_game_box_rows: std::sync::atomic::AtomicU32::new(0),
                max_game_box_cols: std::sync::atomic::AtomicU32::new(0),
                media,
                game_push_keys,
                push_app_id,
                app_version,
                guessed_name: crate::device_names::guess(
                    device_model.as_deref(),
                    std::env::consts::OS,
                ),
                game_push_dirty: std::sync::atomic::AtomicBool::new(true),
            }),
            stream: Some(stream),
            data_dir,
            running: Mutex::new(None),
            comparisons: Mutex::default(),
            revoking: Mutex::new(None),
        };
        client.revoke_logged_out();
        Ok(client)
    }

    /// Starts revoking the devices that logged out on this installation without
    /// a connection, if any, beside whatever account is in use now.
    fn revoke_logged_out(&self) {
        let task = tokio::spawn(crate::logout::revoke_logged_out(Arc::clone(&self.shared)));
        if let Some(earlier) = self.revoking.lock().replace(task.abort_handle()) {
            earlier.abort();
        }
    }

    /// The one ordered event stream (client-runtime: Events in order). There
    /// is only one: the first call gets it, later calls get `None`.
    pub fn take_events(&mut self) -> Option<EventStream> {
        self.stream.take()
    }

    /// Where this client's keys live.
    pub fn key_store_kind(&self) -> KeyStoreKind {
        self.shared.key_store.kind()
    }

    /// The time on this client's clock.
    pub fn now(&self) -> SystemTime {
        self.shared.clock.now()
    }

    pub(crate) fn account(&self) -> Result<AccountRow, ClientError> {
        self.shared
            .store
            .account()?
            .ok_or(ClientError::NotRegistered)
    }

    /// This device's user, once registered or linked.
    pub fn user_id(&self) -> Result<Option<UserId>, ClientError> {
        Ok(self
            .shared
            .store
            .account()?
            .map(|a| UserId::new(a.username, a.server_id)))
    }

    /// This device's id, once registered or linked.
    pub fn device_id(&self) -> Result<Option<DeviceId>, ClientError> {
        Ok(self.shared.store.account()?.map(|a| a.device_id))
    }

    /// Whether this device's user is the admin (device-identity: Admin
    /// awareness): the admin's app creates the group with
    /// [`Client::create_group`].
    pub fn is_admin(&self) -> Result<bool, ClientError> {
        Ok(self.account()?.is_admin)
    }

    /// Whether this device holds the user identity private key — the user's
    /// first device (device-identity: the identity key lives on the first
    /// device). The app guards logout of such a device (app-ui: Log out this
    /// device): losing it drops the key that proves the user's identity and
    /// signs new device links.
    pub fn holds_identity_key(&self) -> Result<bool, ClientError> {
        Ok(identity_key(self.shared.key_store.as_ref())?.is_some())
    }

    // --- Signup and linking (device-identity) ---

    /// Signs up this device as a user's first device with an invite payload
    /// (device-identity: Signup with an invite): creates the user identity
    /// key, the device auth and MLS keys (in the key store only), a
    /// certificate, calls `Devices.Register`, authenticates, learns whether
    /// the user is the admin, and uploads KeyPackages. Returns the user id
    /// the invite created. Call [`Client::start`] next.
    pub async fn register(&self, invite: &[u8]) -> Result<UserId, ClientError> {
        if self.shared.store.account()?.is_some() {
            return Err(ClientError::AlreadyRegistered);
        }
        let invite = Invite::decode(invite)?;
        // wire-transport: Rotation authority. Stored with the pin before the
        // first connection.
        let trust = ServerTrust {
            pin: invite.tls_pin,
            authority: invite.tls_rotation_authority,
            seq: 0,
            server_id: invite.user.server_id.clone(),
        };
        self.register_core(
            &invite.relay_address,
            &trust,
            Joining {
                code: &invite.code,
                user: &invite.user,
                secret: invite.secret.as_ref(),
                authorization: None,
                owner: invite.owner.as_ref(),
            },
        )
        .await
    }

    /// Signs up this device from a typeable "paper invite" (invite-verified-identity:
    /// a paper invite is typeable and preserves pinned TLS): the relay address,
    /// the user id, the invite code and the short TLS pin `fingerprint`, all
    /// entered by hand. The server's TLS key must match the fingerprint — there
    /// is no trust-on-first-use fallback — and its full pin is captured and
    /// stored for every later connect. Returns the user id the invite created;
    /// call [`Client::start`] next.
    pub async fn register_paper(
        &self,
        relay_address: &str,
        user_id: &UserId,
        code: &str,
        fingerprint: &str,
    ) -> Result<UserId, ClientError> {
        if self.shared.store.account()?.is_some() {
            return Err(ClientError::AlreadyRegistered);
        }
        // invite-proof: a paper invite's code is its secret, and its fingerprint
        // covers the owner too. Older ones carry the code itself.
        if let Some(secret) = InviteSecret::from_paper(code) {
            let (trust, authorization, owner) = self
                .open_paper_invite(relay_address, user_id, &secret, fingerprint)
                .await?;
            return self
                .register_core(
                    relay_address,
                    &trust,
                    Joining {
                        code: &secret.code(),
                        user: user_id,
                        secret: Some(&secret),
                        authorization: Some(authorization),
                        owner: Some(&owner),
                    },
                )
                .await;
        }
        let tls_pin = match crate::net::tls::resolve_pin(relay_address, fingerprint).await {
            Ok(pin) => pin,
            Err(NetError::ServerIdentity) => {
                self.shared.events.emit(Event::ServerIdentityError);
                return Err(NetError::ServerIdentity.into());
            }
            Err(error) => return Err(error.into()),
        };
        let trust = ServerTrust {
            pin: tls_pin,
            authority: None,
            seq: 0,
            server_id: user_id.server_id.clone(),
        };
        self.register_core(
            relay_address,
            &trust,
            Joining {
                code,
                user: user_id,
                secret: None,
                authorization: None,
                owner: None,
            },
        )
        .await
    }

    /// The shared signup path for [`Client::register`] and
    /// [`Client::register_paper`]: fresh keys, a certificate, `Devices.Register`
    /// over the pinned connection, then [`Client::finish_signup`]. The
    /// server must register the user the invite names.
    async fn register_core(
        &self,
        relay_address: &str,
        trust: &ServerTrust,
        joining: Joining<'_>,
    ) -> Result<UserId, ClientError> {
        let expected = joining.user;
        let store = Arc::clone(&self.shared.key_store);
        let (keys, identity) = blocking(move || {
            // device-identity: Fresh keys for a new signup.
            let keys = DeviceKeys::create_fresh(store.as_ref())?;
            let identity = create_identity_key(store.as_ref())?;
            Ok((keys, identity))
        })
        .await?;
        let signed = certificate::sign(
            &identity,
            expected,
            &keys.auth_public(),
            &keys.mls_public(),
            self.now(),
        );
        let conn = self.open_conn(relay_address, trust).await?;
        let info = checked_server_info(&conn, &expected.server_id).await?;
        let identity_public = identity.verifying_key().to_bytes().to_vec();
        let claim = match joining.secret {
            Some(secret) => {
                let authorization = match joining.authorization {
                    Some(authorization) => authorization,
                    None => crate::invites::fetch_invite(&conn, joining.code)
                        .await?
                        .map(|invite| invite.authorization)
                        .unwrap_or_default(),
                };
                crate::invites::claim(
                    secret,
                    &authorization,
                    expected,
                    identity.verifying_key().to_bytes(),
                    keys.device_id(),
                )
            }
            None => Vec::new(),
        };
        let registered = match conn
            .devices()
            .register(pb::RegisterRequest {
                invite_code: joining.code.to_owned(),
                identity_public_key: identity_public.clone(),
                certificate: Some(signed.clone()),
                claim,
            })
            .await
        {
            Ok(response) => response.into_inner(),
            // device-identity: Signup with an invite. The server marks an
            // expired-but-otherwise-valid invite with DEADLINE_EXCEEDED so the
            // app can say it expired (app-ui: Invite expiry is surfaced).
            Err(status) if status.code() == tonic::Code::DeadlineExceeded => {
                return Err(ClientError::InviteExpired);
            }
            Err(status) => return Err(NetError::from(status).into()),
        };
        let user = registered
            .user_id
            .as_ref()
            .map(UserId::from_pb)
            .ok_or_else(|| NetError::Protocol("Register without user_id".into()))?;
        if user != *expected {
            return Err(ClientError::ServerMismatch(format!(
                "registered as {user}, the invite names {expected}"
            )));
        }
        tracing::info!(user = %user, "registered");
        self.finish_signup(
            &conn,
            &keys,
            &user,
            relay_address,
            &info,
            OwnIdentity {
                public: &identity_public,
                class: AccountClass::User,
                owner: joining.owner,
            },
        )
        .await?;
        Ok(user)
    }

    /// service-accounts: Service device registers without an invite. Registers
    /// this device as the device of the service account `user` (the game
    /// referee) on the server at `relay_address` with TLS pin `tls_pin`, with
    /// `Devices.RegisterService`: the identity key must already be in the key
    /// store ([`crate::identity::keys::service_identity_key`]) and is never
    /// replaced; the device keys are fresh. Then it authenticates and uploads
    /// KeyPackages like a signup. Call [`Client::start`] next.
    pub async fn register_service(
        &self,
        relay_address: &str,
        tls_pin: [u8; 32],
        user: &UserId,
    ) -> Result<UserId, ClientError> {
        if self.shared.store.account()?.is_some() {
            return Err(ClientError::AlreadyRegistered);
        }
        let store = Arc::clone(&self.shared.key_store);
        let (keys, identity) = blocking(move || {
            let identity = identity_key(store.as_ref())?;
            let keys = DeviceKeys::create_fresh(store.as_ref())?;
            Ok((keys, identity))
        })
        .await?;
        let identity = identity.ok_or(ClientError::NotIdentityDevice)?;
        let signed = certificate::sign(
            &identity,
            user,
            &keys.auth_public(),
            &keys.mls_public(),
            self.now(),
        );
        let trust = ServerTrust {
            pin: tls_pin,
            authority: None,
            seq: 0,
            server_id: user.server_id.clone(),
        };
        let conn = self.open_conn(relay_address, &trust).await?;
        let info = checked_server_info(&conn, &user.server_id).await?;
        let identity_public = identity.verifying_key().to_bytes().to_vec();
        let registered = conn
            .devices()
            .register_service(pb::RegisterServiceRequest {
                identity_public_key: identity_public.clone(),
                certificate: Some(signed),
            })
            .await
            .map_err(NetError::from)?
            .into_inner();
        let registered_user = registered
            .user_id
            .as_ref()
            .map(UserId::from_pb)
            .ok_or_else(|| NetError::Protocol("RegisterService without user_id".into()))?;
        if registered_user != *user {
            return Err(ClientError::ServerMismatch(format!(
                "registered as {registered_user}, expected {user}"
            )));
        }
        tracing::info!(user = %user, "registered the service account's device");
        self.finish_signup(
            &conn,
            &keys,
            user,
            relay_address,
            &info,
            OwnIdentity {
                public: &identity_public,
                class: AccountClass::Referee,
                owner: None,
            },
        )
        .await?;
        Ok(registered_user)
    }

    /// The new device's half of linking, step 1 (device-identity: Device
    /// linking): creates the device auth and MLS keys and returns the link
    /// request to show as a QR code or text on this device.
    pub async fn link_request(&self) -> Result<Vec<u8>, ClientError> {
        if self.shared.store.account()?.is_some() {
            return Err(ClientError::AlreadyRegistered);
        }
        let store = Arc::clone(&self.shared.key_store);
        // device-identity: Fresh keys for a new signup. Each request starts
        // over; a leftover identity key would make this device act as the
        // user's identity device.
        let keys = blocking(move || {
            store.delete(KeyName::IdentityKey)?;
            Ok(DeviceKeys::create_fresh(store.as_ref())?)
        })
        .await?;
        Ok(LinkRequest {
            auth_public_key: keys.auth_public(),
            mls_signature_public_key: keys.mls_public(),
        }
        .encode())
    }

    /// On the device that holds the user identity key: certifies the device
    /// that showed `request`, uploads its certificate with
    /// `Devices.LinkDevice`, and returns the link approval to show back to it.
    /// This device adds the new one to the group as soon as it has uploaded
    /// KeyPackages. Needs the client started and connected.
    pub async fn approve_link(&self, request: &[u8]) -> Result<Vec<u8>, ClientError> {
        let account = self.account()?;
        let request = LinkRequest::decode(request)?;
        let store = Arc::clone(&self.shared.key_store);
        let identity =
            blocking(move || identity_key(store.as_ref())?.ok_or(ClientError::NotIdentityDevice))
                .await?;
        let user = UserId::new(account.username.clone(), account.server_id.clone());
        let signed = certificate::sign(
            &identity,
            &user,
            &request.auth_public_key,
            &request.mls_signature_public_key,
            self.now(),
        );
        let identity_public = identity.verifying_key().to_bytes();
        let session = self.session()?;
        session
            .conn()
            .devices()
            .link_device(session.request(pb::LinkDeviceRequest {
                certificate: Some(signed),
            })?)
            .await
            .map_err(NetError::from)?;
        self.shared
            .store
            .add_pending_link(&request.device_id(), self.now())?;
        tracing::info!("linked a new device");
        Ok(LinkApproval {
            relay_address: account.relay_address,
            tls_pin: account.tls_pin,
            tls_rotation_authority: account.tls_rotation_authority,
            user,
            identity_key: Some(identity_public),
            owner: self.known_owner()?,
        }
        .encode())
    }

    /// The new device's half of linking, step 2: with the approval the
    /// identity device showed, authenticates with this device's own auth key
    /// (no invite), reads its certificate with `Devices.GetSelf`, pins its
    /// user's identity key and uploads KeyPackages. Call [`Client::start`]
    /// next; the identity device then adds this one to the group.
    pub async fn complete_link(&self, approval: &[u8]) -> Result<UserId, ClientError> {
        if self.shared.store.account()?.is_some() {
            return Err(ClientError::AlreadyRegistered);
        }
        let approval = LinkApproval::decode(approval)?;
        let store = Arc::clone(&self.shared.key_store);
        let keys =
            blocking(move || DeviceKeys::load(store.as_ref())?.ok_or(ClientError::NoLinkRequest))
                .await?;
        let trust = ServerTrust {
            pin: approval.tls_pin,
            authority: approval.tls_rotation_authority,
            seq: 0,
            server_id: approval.user.server_id.clone(),
        };
        let conn = self.open_conn(&approval.relay_address, &trust).await?;
        let info = checked_server_info(&conn, &approval.user.server_id).await?;
        let session = conn
            .authenticate(
                keys.auth(),
                crate::membership::device_ref(&approval.user, &keys.device_id()),
                self.now(),
            )
            .await?;
        // The user's identity key: from the approval, or, if an older app made it,
        // from the server with `Keys.GetIdentityKeys` (key-directory: Identity key
        // lookup).
        let identity = match approval.identity_key {
            Some(key) => key.to_vec(),
            None => crate::keys::identity_keys(&session, std::slice::from_ref(&approval.user))
                .await?
                .remove(&approval.user)
                .map(|(key, _class)| key)
                .ok_or_else(|| {
                    NetError::Protocol("the server has no identity key for this user".into())
                })?,
        };
        self.finish_signup(
            &conn,
            &keys,
            &approval.user,
            &approval.relay_address,
            &info,
            OwnIdentity {
                public: &identity,
                class: AccountClass::User,
                owner: approval.owner.as_ref(),
            },
        )
        .await?;
        tracing::info!(user = %approval.user, "linked to an existing user");
        Ok(approval.user)
    }

    pub(crate) async fn open_conn(
        &self,
        address: &str,
        trust: &ServerTrust,
    ) -> Result<Conn, ClientError> {
        match Conn::open(address, trust, self.shared.app_version.as_deref()).await {
            Ok(conn) => Ok(conn),
            Err(NetError::ServerIdentity) => {
                self.shared.events.emit(Event::ServerIdentityError);
                Err(NetError::ServerIdentity.into())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Shared end of signup and linking: authenticate, `GetSelf`, check the
    /// certificate, pin the own identity key, save the account, upload
    /// KeyPackages.
    async fn finish_signup(
        &self,
        conn: &Conn,
        keys: &DeviceKeys,
        user: &UserId,
        relay_address: &str,
        info: &pb::ServerInfo,
        identity: OwnIdentity<'_>,
    ) -> Result<(), ClientError> {
        let OwnIdentity {
            public: identity_public,
            class,
            owner: vouched_owner,
        } = identity;
        let session = conn
            .authenticate(
                keys.auth(),
                crate::membership::device_ref(user, &keys.device_id()),
                self.now(),
            )
            .await?;
        let me = session
            .conn()
            .devices()
            .get_self(session.request(pb::GetSelfRequest {})?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        let signed = me
            .certificate
            .ok_or_else(|| NetError::Protocol("GetSelf without a certificate".into()))?;
        let cert = certificate::verify(&signed, identity_public)
            .map_err(|problem| ClientError::Certificate(problem.to_string()))?;
        if cert.user != *user
            || cert.device_id != keys.device_id()
            || cert.mls_signature_public_key != keys.mls_public()
        {
            return Err(ClientError::Certificate(
                "the server's certificate for this device is not this device's".into(),
            ));
        }
        let sender = info
            .external_sender
            .as_ref()
            .ok_or_else(|| NetError::Protocol("ServerInfo without the external sender".into()))?;
        let now = self.now();
        let store = &self.shared.store;
        store.pin_identity(&user.to_string(), identity_public, class, now)?;
        // The trust after this connection's handshake: what the payload said,
        // plus an authority or sequence learned from the pinned key.
        let trust = conn.trust();
        let account = AccountRow {
            relay_address: relay_address.to_owned(),
            tls_pin: trust.pin,
            tls_rotation_authority: trust.authority,
            tls_rotation_seq: trust.seq,
            username: user.username.clone(),
            server_id: user.server_id.clone(),
            device_id: keys.device_id(),
            certificate: signed.certificate.clone(),
            certificate_signature: signed.signature.clone(),
            // invite-proof: The invite carries the secret and the owner's key. Who
            // the owner is, is not for the server to say then.
            is_admin: vouched_owner.map_or(me.is_admin, |owner| owner.user == *user),
            pi_sender_key: sender.signature_public_key.clone(),
            pi_sender_credential: sender.credential.clone(),
            created_at: now,
        };
        store.transaction(|| -> Result<(), ClientError> {
            store.save_account(&account)?;
            // invite-proof: The invite carries the secret and the owner's key.
            // What the server says about the owner counts only without it.
            match (vouched_owner, me.owner.as_ref()) {
                (Some(owner), _) => crate::engine::admission::pin_owner(store, owner, now)?,
                (None, Some(owner)) => {
                    store.set_owner_user_id(&UserId::from_pb(owner).to_string())?;
                }
                (None, None) => {}
            }
            Ok(())
        })?;
        // key-directory: KeyPackage upload, so the device can be added.
        let credential = certificate::credential_with_key(&signed, &keys.mls_public());
        let upload = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::keys::new_upload(
                store.mls(),
                &keys.mls_signer(),
                &credential,
                protocol::key_directory::ONE_TIME_KEY_PACKAGES_TARGET,
            )?)
        })?;
        session
            .conn()
            .keys()
            .upload_key_packages(session.request(pb::UploadKeyPackagesRequest {
                key_packages: upload.one_time,
                last_resort_key_package: upload.last_resort,
            })?)
            .await
            .map_err(NetError::from)?;
        store.add_last_resort(&upload.last_resort_ref, now)?;
        // direct-messages: Old apps never join a DM. These list 0xF0A2 and
        // 0xF0A6 already, so the first start needs no second upload.
        store.set_flag(crate::engine::DM_KEY_PACKAGES_FLAG, now)?;
        if me.is_server_admin || me.is_admin {
            store.set_flag(crate::engine::SERVER_ADMIN_FLAG, now)?;
        }
        Ok(())
    }

    // --- Running ---

    /// The app-version advisory the server advertises on `ServerInfo`
    /// (update-nudge; app-ui: Update nudge), fetched with the unauthenticated
    /// `Devices.GetServerInfo` against this device's stored relay and pinned TLS
    /// key. The app calls this before [`Client::start`] to decide whether to
    /// nudge or block on an outdated app version; a blocking state short-circuits
    /// the `Connect` that would otherwise fail opaquely on an unsupported
    /// protocol version. Returns the two advertised version strings verbatim
    /// (empty when the operator set none); the comparison and the fail-open rule
    /// live in the app, and the store link is a client constant, never taken from
    /// the server (app-ui: Update link is a client constant). Requires a
    /// registered account; a network error is the caller's to treat as "no
    /// advisory" (fail-open).
    pub async fn server_advisory(&self) -> Result<ServerAdvisory, ClientError> {
        let account = self.account()?;
        let trust = account_trust(&account);
        let conn = self.open_conn(&account.relay_address, &trust).await?;
        if *conn.trust() != trust {
            let after = conn.trust();
            self.shared
                .store
                .set_tls_trust(&after.pin, after.authority.as_ref(), after.seq)?;
        }
        let info = conn.server_info().await?;
        Ok(ServerAdvisory {
            latest_app_version: info.latest_app_version,
            min_app_version: info.min_app_version,
            display_name: info.display_name,
        })
    }

    /// Starts the engine: connects to the relay from the invite with the
    /// pinned TLS key, authenticates, keeps one `Connect` stream open with
    /// heartbeats, renews the session token and reconnects with backoff
    /// (client-runtime: Connection lifecycle). Calling it again restarts it,
    /// e.g. after a [`Event::ServerIdentityError`].
    pub async fn start(&self) -> Result<(), ClientError> {
        let account = self.account()?;
        let store = Arc::clone(&self.shared.key_store);
        let (keys, identity, resume) = blocking(move || {
            let keys = DeviceKeys::load(store.as_ref())?.ok_or(ClientError::NotRegistered)?;
            // The user identity key is present only on the user's first device;
            // the admin signs attestations with it (invite-verified-identity).
            let identity = identity_key(store.as_ref())?;
            Ok((keys, identity, load_resume(store.as_ref())))
        })
        .await?;
        self.stop();
        // client-runtime: One running core per database. Any other engine on
        // this folder has stopped before this one loads the groups.
        let mut guard = crate::engine::EngineGuard::acquire(&self.data_dir).await?;
        let (commands, receiver) = mpsc::channel(64);
        let engine = Engine::new(
            Arc::clone(&self.shared),
            keys,
            identity,
            account,
            receiver,
            commands.clone(),
            resume,
        )
        .map_err(ClientError::from)?;
        let shared = Arc::clone(&self.shared);
        let task = tokio::spawn(async move {
            tokio::select! {
                () = engine.run() => {}
                () = guard.taken_over() => {
                    tracing::warn!("a newer core started on this database; this engine stopped");
                    *shared.session.lock() = None;
                    shared.events.emit(Event::Connection(
                        crate::events::ConnectionState::Disconnected,
                    ));
                }
            }
            drop(guard);
        });
        *self.running.lock() = Some(Running { commands, task });
        Ok(())
    }

    /// Stops the engine and closes the connection.
    ///
    /// The engine stops at once, wherever it is: everything it does is
    /// stored transactionally, and an own commit in flight is resent by the
    /// next [`Client::start`].
    pub fn stop(&self) {
        if let Some(running) = self.running.lock().take() {
            running.task.abort();
            *self.shared.session.lock() = None;
            self.shared.events.emit(Event::Connection(
                crate::events::ConnectionState::Disconnected,
            ));
        }
    }

    /// The network is back (the app saw a connectivity change): if the engine
    /// is waiting out a backoff delay, it connects at once; if it is connected,
    /// it checks that the connection still works and replaces a dead one. Does
    /// nothing before [`Client::start`] or after [`Event::Removed`] /
    /// [`Event::ServerIdentityError`] (client-runtime: Connection lifecycle).
    pub fn reconnect_now(&self) {
        if let Some(running) = self.running.lock().as_ref() {
            // A full queue means the engine is busy and not waiting.
            let _ = running.commands.try_send(Command::ReconnectNow);
        }
    }

    /// Whether the client has an authenticated connection right now.
    pub fn is_connected(&self) -> bool {
        self.shared.session.lock().is_some()
    }

    /// Re-sync a chat that the core signalled is out of sync: this device is
    /// wedged behind the group's epoch and cannot self-recover. Asks the server
    /// to be re-added (bounded by the per-device daily limit), even though this
    /// device still holds group state (group-membership: Orphaned device
    /// self-recovery; app-ui: Out-of-sync re-sync affordance). The held message
    /// keeps its `msg_id` and is sent once a device able to re-add this one is
    /// online. Does nothing before [`Client::start`].
    pub fn request_resync(&self) {
        if let Some(running) = self.running.lock().as_ref() {
            let _ = running.commands.try_send(Command::Resync);
        }
    }

    /// group-membership: Approved devices return without a person. The devices
    /// that wait for this user's agreement to be back in a chat, oldest first.
    /// Reading and answering them needs no connection.
    pub fn readd_questions(&self) -> Result<Vec<ReaddQuestion>, ClientError> {
        let mut questions = Vec::new();
        for row in self.shared.store.readd_questions()? {
            if let Some(chat) = self.chat_of_group(&row.group_id)? {
                questions.push(ReaddQuestion {
                    chat,
                    user: row.user,
                    device: row.device,
                    agreed: row.agreed,
                    asked_at: row.asked_at,
                });
            }
        }
        Ok(questions)
    }

    /// The user agrees that `device` may be back in `chat`
    /// ([`Client::readd_questions`]). It is added now, or on the next connection,
    /// after its certificate is verified against its user's pinned identity key.
    /// Does nothing without such a question, so the app cannot drive an arbitrary
    /// add.
    pub fn confirm_readd(&self, chat: ChatId, device: DeviceId) -> Result<(), ClientError> {
        let group_id = self.chat_group_id(chat)?;
        if self.shared.store.agree_readd(&group_id, &device)?
            && let Some(running) = self.running.lock().as_ref()
        {
            let _ = running.commands.try_send(Command::ReaddsAgreed);
        }
        Ok(())
    }

    /// The user does not want `device` back in `chat`, or takes back an agreement
    /// that was not carried out yet. The question goes at once and stays away for
    /// [`crate::store::DISMISSED_FOR`], however often the server repeats it.
    pub fn dismiss_readd(&self, chat: ChatId, device: DeviceId) -> Result<(), ClientError> {
        let group_id = self.chat_group_id(chat)?;
        self.shared
            .store
            .dismiss_readd(&group_id, &device, self.now())?;
        Ok(())
    }

    pub(crate) fn session(&self) -> Result<Session, ClientError> {
        self.shared
            .session
            .lock()
            .clone()
            .ok_or(ClientError::Offline)
    }

    pub(crate) async fn job(
        &self,
        make: impl FnOnce(Option<crate::engine::Reply>) -> Job,
    ) -> Result<(), ClientError> {
        let commands = self
            .running
            .lock()
            .as_ref()
            .map(|r| r.commands.clone())
            .ok_or(ClientError::Offline)?;
        let (reply, answer) = oneshot::channel();
        commands
            .send(Command::Job(make(Some(reply))))
            .await
            .map_err(|_| ClientError::Offline)?;
        answer.await.map_err(|_| ClientError::Offline)?
    }

    // --- Admin (group-membership; device-identity: Invites) ---

    /// Admin: creates the group with this device as its only member
    /// (group-membership: Group creation).
    pub async fn create_group(&self) -> Result<(), ClientError> {
        self.job(|reply| Job::CreateGroup { reply }).await
    }

    /// Admin: adds all devices of `user` with one commit and its Welcome,
    /// after checking every device certificate against the user's identity
    /// key (pinned on first sight). Fails with
    /// [`ClientError::IdentityKeyChanged`] if the key differs from the pinned
    /// one.
    pub async fn add_user(&self, user: &UserId) -> Result<(), ClientError> {
        let user = user.clone();
        self.job(|reply| Job::AddUser { user, reply }).await
    }

    /// Admin: removes `user`: commits Removes of all their devices, then
    /// `Admin.RemoveUser`, which revokes the devices and the user's unused
    /// invites (group-membership: Removing a user).
    pub async fn remove_user(&self, user: &UserId) -> Result<(), ClientError> {
        let user = user.clone();
        self.job(|reply| Job::RemoveUser { user, reply }).await
    }

    /// Admin: a new invite for `username` (device-identity: Invites).
    pub async fn create_invite(&self, username: &str) -> Result<InviteInfo, ClientError> {
        self.invite(username, "", false).await
    }

    /// Admin: a new invite for `username` carrying an agreed shared-secret
    /// `question` the joiner answers for the stronger `CHALLENGE` badge
    /// (invite-verified-identity: Challenge invite binds a shared-secret answer
    /// to the joiner's key). The `answer` is agreed out of band; it never
    /// travels to the server (only the question does), and this admin device
    /// keeps it to verify the joiner's proof before minting. The answer must
    /// pass the strength floor ([`protocol::invite_verified_identity::MIN_CHALLENGE_ANSWER_CHARS`]
    /// characters and enough variety); a weak one is
    /// [`ClientError::WeakChallengeAnswer`].
    pub async fn create_invite_with_challenge(
        &self,
        username: &str,
        question: &str,
        answer: &str,
    ) -> Result<InviteInfo, ClientError> {
        if let Some(problem) = protocol::invite_verified_identity::challenge_answer_problem(answer)
        {
            return Err(ClientError::WeakChallengeAnswer(problem));
        }
        let info = self.invite(username, question, false).await?;
        // The agreed answer stays on this admin device, keyed by the joiner's
        // user id (same server as the admin). It never reaches the server.
        let server_id = self.account()?.server_id;
        let user = UserId::new(username.to_owned(), server_id);
        self.shared
            .store
            .store_challenge_answer(&user.to_string(), answer)?;
        Ok(info)
    }

    // --- invite-verified-identity: badges and the challenge flow ---

    /// A user's verified-identity badge, re-derived now from the cached
    /// admin-signed attestation and the current pinned keys
    /// (invite-verified-identity: clients verify a badge against the admin's
    /// pinned key and the pinned subject key). The admin is intrinsically
    /// verified. Unknown or stale attestations read as `Unverified`.
    pub fn verified_state(&self, subject: &UserId) -> Result<VerifiedState, ClientError> {
        let Some(admin) = self.admin_user()? else {
            return Ok(VerifiedState::Unverified);
        };
        if *subject == admin {
            return Ok(VerifiedState::Admin);
        }
        let Some(admin_pin) = self.shared.store.pinned_identity_key(&admin.to_string())? else {
            return Ok(VerifiedState::Unverified);
        };
        Ok(crate::verified_identity::verified_state(
            &self.shared.store,
            &admin,
            &admin_pin.key,
            subject,
        )?)
    }

    /// Fetches the stored attestation of each of `users` from the server and
    /// caches those that verify against the admin's pinned identity key
    /// (invite-verified-identity: attestations are stored and served
    /// self-verifying). A member calls this to learn others' badges; the server
    /// cannot forge a record (it holds no admin key). Users the server has no
    /// record for, or whose record does not verify, are left untouched.
    pub async fn refresh_attestations(&self, users: &[UserId]) -> Result<(), ClientError> {
        if users.is_empty() {
            return Ok(());
        }
        let Some(admin) = self.admin_user()? else {
            return Ok(());
        };
        let session = self.session()?;
        crate::verified_identity::refresh(&self.shared.store, &session, &admin, users).await
    }

    /// Joiner: the agreed challenge question for this device's user, if its
    /// invite carried one (invite-verified-identity: Challenge invite binds a
    /// shared-secret answer to the joiner's key). `None` means an ordinary
    /// invite with no challenge.
    pub async fn challenge_question(&self) -> Result<Option<String>, ClientError> {
        let user = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let session = self.session()?;
        let response = session
            .conn()
            .keys()
            .get_invite_challenge(session.request(pb::GetInviteChallengeRequest {
                user_id: Some(user.to_pb()),
            })?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        Ok(response.has_question.then_some(response.question))
    }

    /// Joiner: binds the agreed `answer` to this device's identity key and
    /// uploads the proof (invite-verified-identity: Challenge invite binds a
    /// shared-secret answer to the joiner's key). The answer must pass the
    /// strength floor; a weak one is [`ClientError::WeakChallengeAnswer`]. The
    /// server stores only the derived proof — never the answer. The admin mints
    /// the `CHALLENGE` badge after verifying the proof.
    pub async fn answer_challenge(&self, answer: &str) -> Result<(), ClientError> {
        if let Some(problem) = protocol::invite_verified_identity::challenge_answer_problem(answer)
        {
            return Err(ClientError::WeakChallengeAnswer(problem));
        }
        let user = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let store = Arc::clone(&self.shared.key_store);
        let identity =
            blocking(move || identity_key(store.as_ref())?.ok_or(ClientError::NotIdentityDevice))
                .await?;
        let identity_public = identity.verifying_key().to_bytes();
        let proof = protocol::invite_verified_identity::challenge_proof(
            answer,
            protocol::invite_verified_identity::UserIdParts {
                username: &user.username,
                server_id: &user.server_id,
            },
            &identity_public,
        )?;
        let session = self.session()?;
        session
            .conn()
            .keys()
            .put_challenge_proof(session.request(pb::PutChallengeProofRequest {
                proof: proof.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        Ok(())
    }

    /// Admin: verifies the joiner's uploaded challenge proof against the agreed
    /// answer this device holds and, on success, mints a `CHALLENGE`-method
    /// attestation (invite-verified-identity: Challenge invite binds a
    /// shared-secret answer to the joiner's key). Idempotent and safe to call
    /// while waiting: it reports [`ChallengeOutcome::ProofNotUploaded`] until
    /// the joiner uploads one.
    pub async fn verify_challenge(&self, user: &UserId) -> Result<ChallengeOutcome, ClientError> {
        let Some(answer) = self.shared.store.challenge_answer(&user.to_string())? else {
            return Ok(ChallengeOutcome::NoChallenge);
        };
        let store = Arc::clone(&self.shared.key_store);
        let identity =
            blocking(move || identity_key(store.as_ref())?.ok_or(ClientError::NotIdentityDevice))
                .await?;
        let session = self.session()?;
        let response = session
            .conn()
            .keys()
            .get_invite_challenge(session.request(pb::GetInviteChallengeRequest {
                user_id: Some(user.to_pb()),
            })?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        if response.proof.is_empty() {
            return Ok(ChallengeOutcome::ProofNotUploaded);
        }
        let Some(pinned) = self.shared.store.pinned_identity_key(&user.to_string())? else {
            // The joiner is not pinned yet — treat as not ready.
            return Ok(ChallengeOutcome::ProofNotUploaded);
        };
        let ok = protocol::invite_verified_identity::verify_challenge_proof(
            &answer,
            protocol::invite_verified_identity::UserIdParts {
                username: &user.username,
                server_id: &user.server_id,
            },
            &pinned.key,
            &response.proof,
        );
        if !ok {
            return Ok(ChallengeOutcome::WrongAnswer);
        }
        self.put_attestation(
            &identity,
            user,
            &pinned.key,
            protocol::invite_verified_identity::AttestationKind::VerifiedIdentity,
            Some(protocol::invite_verified_identity::AttestationMethod::Challenge),
        )
        .await?;
        Ok(ChallengeOutcome::Verified)
    }

    /// Admin: revokes `user`'s badge (invite-verified-identity: Admin revokes a
    /// badge) by minting a later `REVOKED` attestation that supersedes the
    /// verified one. Clients then read the user as revoked, not verified.
    pub async fn revoke_badge(&self, user: &UserId) -> Result<(), ClientError> {
        let store = Arc::clone(&self.shared.key_store);
        let identity =
            blocking(move || identity_key(store.as_ref())?.ok_or(ClientError::NotIdentityDevice))
                .await?;
        // Bind the subject's currently pinned key if known, else the key the
        // existing attestation names, so the record is well-formed.
        let subject_key = match self.shared.store.pinned_identity_key(&user.to_string())? {
            Some(pinned) => pinned.key,
            None => self
                .shared
                .store
                .cached_attestation(&user.to_string())?
                .map(|c| c.subject_identity_key)
                .unwrap_or_default(),
        };
        self.put_attestation(
            &identity,
            user,
            &subject_key,
            protocol::invite_verified_identity::AttestationKind::Revoked,
            None,
        )
        .await
    }

    /// Signs an attestation for `subject` of `kind`/`method`, binding
    /// `subject_key`, uploads it with `Admin.PutAttestation` and caches it
    /// locally. The caller holds the admin identity key (`identity`).
    async fn put_attestation(
        &self,
        identity: &ed25519_dalek::SigningKey,
        subject: &UserId,
        subject_key: &[u8],
        kind: protocol::invite_verified_identity::AttestationKind,
        method: Option<protocol::invite_verified_identity::AttestationMethod>,
    ) -> Result<(), ClientError> {
        let issued_at = self
            .now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let signer = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let attestation = crate::verified_identity::signed_attestation(
            identity,
            &signer,
            subject,
            subject_key,
            kind,
            method,
            issued_at,
        );
        let session = self.session()?;
        session
            .conn()
            .admin()
            .put_attestation(session.request(pb::PutAttestationRequest {
                attestation: Some(attestation.clone()),
            })?)
            .await
            .map_err(NetError::from)?;
        if let Some(cached) = crate::verified_identity::cached_from_pb(&attestation) {
            self.shared.store.cache_attestation(&cached)?;
        }
        Ok(())
    }

    /// Admin: the unused invites.
    pub async fn list_invites(&self) -> Result<Vec<InviteInfo>, ClientError> {
        let session = self.session()?;
        let response = session
            .conn()
            .admin()
            .list_invites(session.request(pb::ListInvitesRequest {})?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        response.invites.iter().map(invite_info).collect()
    }

    // --- Own devices (device-identity) ---

    /// read-state-sync: Device names stay between a user's own devices. The
    /// names this device knows, its own always included; an own device without
    /// an entry is shown by its short id. Read from the store, so it works
    /// offline.
    pub fn device_names(&self) -> Result<BTreeMap<DeviceId, String>, ClientError> {
        let own = self.account()?.device_id;
        let mut names: BTreeMap<DeviceId, String> = self
            .shared
            .store
            .device_names()?
            .into_iter()
            .map(|(device, name)| (device, name.name))
            .collect();
        names
            .entry(own)
            .or_insert_with(|| self.shared.guessed_name.to_owned());
        Ok(names)
    }

    /// Names `device`, this one or another of this user's. It shows at once,
    /// offline as well, and reaches the user's other devices when they are next
    /// online together, and nobody else.
    pub fn rename_device(&self, device: &DeviceId, name: &str) -> Result<(), ClientError> {
        let account = self.account()?;
        let user = UserId::new(account.username, account.server_id);
        let name = crate::device_names::valid(name).ok_or(ClientError::BadDeviceName)?;
        let own = *device == account.device_id
            || self
                .members()?
                .iter()
                .any(|member| member.user == user && member.device == *device)
            || self
                .shared
                .store
                .own_devices()?
                .iter()
                .any(|listed| listed.device == *device);
        if !own {
            return Err(ClientError::NotOwnDevice);
        }
        let store = &self.shared.store;
        let now = crate::clock::unix_millis(self.now());
        let set_at = crate::device_names::renamed_at(store.device_names()?.get(device), now);
        let name = DeviceName {
            name: name.to_owned(),
            set_at,
        };
        store.set_device_name(device, &name)?;
        self.shared.events.emit(Event::DeviceNamesChanged);
        if let Some(running) = self.running.lock().as_ref() {
            let _ = running.commands.try_send(Command::DeviceRenamed);
        }
        Ok(())
    }

    /// Revokes another device of this user (device-identity: Device
    /// revocation) and removes it from the group.
    pub async fn revoke_device(&self, device: &DeviceId) -> Result<(), ClientError> {
        let session = self.session()?;
        session
            .conn()
            .devices()
            .revoke_device(session.request(pb::RevokeDeviceRequest {
                device_id: device.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        self.shared.store.remove_pending_link(device)?;
        self.shared.store.drop_device_name(device)?;
        self.shared.store.drop_own_device(device)?;
        self.shared.events.emit(Event::DeviceNamesChanged);
        let device = *device;
        self.job(|reply| Job::RemoveDevice { device, reply }).await
    }

    /// account-deletion: User deletes their own account. Calls the self-service
    /// `Devices.DeleteAccount` — which targets this caller's own user, since the
    /// request carries no user id — and on an OK response wipes this device with
    /// [`Client::reset`]. On any error nothing is wiped and the account stays
    /// usable (account-deletion: No wipe without server confirmation). The admin
    /// device never calls the RPC and gets [`ClientError::AdminCannotDelete`]
    /// (account-deletion: The admin cannot self-delete through the RPC); the
    /// server refuses the admin as the backstop.
    pub async fn delete_account(&self) -> Result<(), ClientError> {
        if self.is_admin()? {
            return Err(ClientError::AdminCannotDelete);
        }
        let session = self.session()?;
        session
            .conn()
            .devices()
            .delete_account(session.request(pb::DeleteAccountRequest {})?)
            .await
            .map_err(NetError::from)?;
        self.reset().await
    }

    /// client-runtime: Logout clears local state and returns to first-run.
    /// Signs this device out locally. If the stream is live, best-effort
    /// self-revoke via `Devices.RevokeDevice` for this device's own id, so the
    /// group sheds this leaf at once and peers see a clean membership change
    /// (device-identity: Device revocation, self-revoke), for at most
    /// [`LOGOUT_WAIT`](crate::logout::LOGOUT_WAIT); then, whatever that call's
    /// outcome and whether or not it was connected, wipe this device with
    /// [`Client::reset`] and return to onboarding. After a failed or skipped
    /// self-revoke a [`LogoutRecord`] stays in the key store, and the revoke
    /// follows once there is a connection. Unlike [`Client::delete_account`],
    /// this sends no `Devices.DeleteAccount`: the account and the user's other
    /// devices are untouched.
    pub async fn logout(&self) -> Result<(), ClientError> {
        self.unregister_game_push().await;
        let told = tokio::time::timeout(crate::logout::LOGOUT_WAIT, self.revoke_itself()).await;
        let left = match told {
            Ok(Ok(())) => false,
            Ok(Err(error)) => {
                tracing::warn!(%error, "logout self-revoke failed; wiping locally anyway");
                !matches!(&error, ClientError::Net(error) if crate::logout::is_settled(error))
            }
            Err(_) => {
                tracing::warn!("logout self-revoke timed out; wiping locally anyway");
                true
            }
        };
        if left && let Err(error) = self.keep_logout_record().await {
            tracing::warn!(%error, "cannot keep a record of this logout");
        }
        self.reset().await?;
        if left {
            self.revoke_logged_out();
        }
        Ok(())
    }

    /// Revokes this device at the server.
    async fn revoke_itself(&self) -> Result<(), ClientError> {
        let device = self.account()?.device_id;
        let session = self.session()?;
        session
            .conn()
            .devices()
            .revoke_device(session.request(pb::RevokeDeviceRequest {
                device_id: device.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        Ok(())
    }

    /// Keeps what is needed to revoke this device later.
    async fn keep_logout_record(&self) -> Result<(), ClientError> {
        let Some(account) = self.shared.store.account()? else {
            return Ok(());
        };
        let now = self.now();
        let store = Arc::clone(&self.shared.key_store);
        blocking(move || {
            let Some(keys) = DeviceKeys::load(store.as_ref())? else {
                return Ok(());
            };
            let record = LogoutRecord {
                address: account.relay_address,
                pin: account.tls_pin,
                device: account.device_id,
                auth_key: zeroize::Zeroizing::new(keys.auth().to_bytes()),
                at: now,
            };
            Ok(crate::logout::remember(store.as_ref(), record)?)
        })
        .await
    }

    /// client-runtime: Device reset. Returns this device to a clean no-account
    /// state: stops the engine and connection, forgets the session, wipes every
    /// local table (account, groups, DMs, message history, pending jobs and the
    /// OpenMLS group state), clears the media cache files and deletes the device's identity, auth and MLS
    /// signature keys and its saved session token from the key store. The
    /// storage key that seals the now-empty local database at rest is kept — it
    /// holds no account or identity material, and removing it without recreating
    /// the database would strand it (design D7). Afterwards [`Client::user_id`]
    /// is `None` and the app returns to onboarding. Used after a successful
    /// [`Client::delete_account`] (account-deletion: The initiating device wipes
    /// itself on success).
    pub async fn reset(&self) -> Result<(), ClientError> {
        use std::sync::atomic::Ordering::Relaxed;
        self.stop();
        *self.shared.session.lock() = None;
        self.shared.server_knows_dms.store(false, Relaxed);
        self.shared.server_knows_named_groups.store(false, Relaxed);
        self.shared.server_knows_channels.store(false, Relaxed);
        self.shared.server_knows_presence.store(false, Relaxed);
        self.shared.max_video_blob_bytes.store(0, Relaxed);
        self.shared.max_game_box_rows.store(0, Relaxed);
        self.shared.max_game_box_cols.store(0, Relaxed);
        let store = Arc::clone(&self.shared.store);
        let key_store = Arc::clone(&self.shared.key_store);
        let media = self.shared.media.clone();
        blocking(move || {
            store.wipe()?;
            // The decrypted pictures, voice messages and clips are files outside
            // the database: they go too.
            media.clear()?;
            for name in [
                KeyName::IdentityKey,
                KeyName::DeviceAuthKey,
                KeyName::MlsSignatureKey,
                KeyName::SessionToken,
                // vyrds-games: A device announces its Vyrds key. Logout
                // deletes the private key.
                KeyName::VyrdsDeviceKey,
            ] {
                key_store.delete(name)?;
            }
            Ok(())
        })
        .await
    }

    /// Registers, replaces or (with `None`) clears this device's push token
    /// (device-identity: Push token registration). The app calls it on each
    /// connect and when the platform rotates the token (app-ui: Push
    /// notifications).
    pub async fn set_push_token(&self, token: Option<PushToken>) -> Result<(), ClientError> {
        // game-push: Each device holds its own game push key. A new token
        // rotates the game push keys and re-registers with every referee.
        let (platform, token_text) = token.as_ref().map_or((0, String::new()), |t| {
            let platform = match t.platform {
                PushPlatform::Fcm => pb::PushPlatform::Fcm,
                PushPlatform::Apns => pb::PushPlatform::Apns,
            } as i32;
            (platform, t.token.clone())
        });
        if self
            .shared
            .store
            .set_game_push_token(platform, &token_text)?
        {
            crate::game_push::sync::forget_keys(&self.shared)?;
            self.wake_game_push();
        }
        let session = self.session()?;
        let push_token = token.map(|t| pb::PushToken {
            platform: match t.platform {
                PushPlatform::Fcm => pb::PushPlatform::Fcm,
                PushPlatform::Apns => pb::PushPlatform::Apns,
            } as i32,
            token: t.token,
        });
        session
            .conn()
            .devices()
            .update_push_token(session.request(pb::UpdatePushTokenRequest { push_token })?)
            .await
            .map_err(NetError::from)?;
        Ok(())
    }

    // --- Identity keys (key-directory: Clients verify the identity chain) ---

    /// The user accepted `user`'s new identity key in the UI (after an
    /// [`Event::IdentityKeyChanged`]): it becomes the pinned key and adding
    /// their devices works again. On admin devices this also adds the user's
    /// devices that wait for it (group-membership: Automatic add of new
    /// users). Returns `false` if no new key is pending.
    pub fn accept_identity_key(&self, user: &UserId) -> Result<bool, ClientError> {
        let id = user.to_string();
        let Some(pinned) = self.shared.store.pinned_identity_key(&id)? else {
            return Ok(false);
        };
        let Some(pending) = pinned.pending else {
            return Ok(false);
        };
        // invite-proof: the owner's key decides about every Welcome, so a new one
        // is only taken after comparing safety numbers.
        if self.user_id()?.as_ref() != Some(user) && self.admin_user()?.as_ref() == Some(user) {
            return Err(ClientError::NotProven(user.clone()));
        }
        let accepted = self
            .shared
            .store
            .accept_identity_key(&id, &pending, self.now())?;
        if accepted
            && self.is_group_admin(ChatId::MAIN)?
            && let Some(running) = self.running.lock().as_ref()
        {
            // If the queue is full the next JoinNotice (at the next connect)
            // adds them instead.
            let _ = running.commands.try_send(Command::Job(Job::AddUser {
                user: user.clone(),
                reply: None,
            }));
        }
        Ok(accepted)
    }

    /// The owner acknowledges `user`'s changed safety number after an
    /// [`Event::IdentityKeyChanged`] (admin-recovery: Admin re-key forces peer
    /// re-trust). It promotes a key the admin-gated path kept waiting (as
    /// [`Client::accept_identity_key`] does, re-adding on admin devices) and
    /// clears a pending-re-trust mark left by the auto-repin path, so the
    /// identity is treated as verified again. Returns `true` if anything was
    /// acknowledged. Trust is withheld until this is called: no path accepts a
    /// changed key as verified on its own.
    pub fn acknowledge_identity_key(&self, user: &UserId) -> Result<bool, ClientError> {
        let promoted = self.accept_identity_key(user)?;
        let cleared = self
            .shared
            .store
            .acknowledge_retrust(&user.to_string(), self.now())?;
        Ok(promoted || cleared)
    }

    /// The users whose identity is unverified / pending re-trust: a changed key
    /// is waiting to be accepted, or the pinned key was auto-repinned and not
    /// yet acknowledged (admin-recovery: Admin re-key forces peer re-trust).
    pub fn identity_retrust_pending(&self) -> Result<Vec<UserId>, ClientError> {
        let ids = self.shared.store.identity_retrust_pending()?;
        Ok(ids.iter().filter_map(|id| UserId::parse(id)).collect())
    }

    // --- Messaging (message-content; client-runtime: Send status) ---

    /// Sends a text message (message-content: Text only). It is stored with
    /// its plaintext as sending first (client-runtime: Local message store)
    /// and sent as soon as the engine can, also after a restart; its status
    /// arrives as [`Event::SendStatus`]. Fails with [`ClientError::TooLong`]
    /// for text that would encrypt to more than the ciphertext cap.
    pub fn send_text(&self, text: &str) -> Result<MessageId, ClientError> {
        self.send_message(text, &[], None)
    }

    /// Sends a text message with `mentions` (UTF-8 byte ranges of `text`;
    /// message-content: Mentions), answering the stored chat message
    /// `reply_to` if set (message-content: Replies; client-runtime: Reply
    /// lookup), like [`Client::send_text`]. Fails with
    /// [`ClientError::InvalidMention`] for a range a receiver would drop,
    /// and with [`ClientError::NoSuchMessage`] when `reply_to` is not a
    /// stored chat message; nothing is stored then.
    pub fn send_message(
        &self,
        text: &str,
        mentions: &[crate::Mention],
        reply_to: Option<MessageId>,
    ) -> Result<MessageId, ClientError> {
        let reply = reply_to.map(|id| self.reply_ref(id)).transpose()?;
        let content = crate::messaging::encode_message(text, mentions, reply.as_ref(), self.now())
            .map_err(too_long)?;
        self.send_content(&content)
    }

    /// The `ReplyTo` for answering the stored chat message `id`.
    fn reply_ref(&self, id: MessageId) -> Result<crate::messaging::ReplyTo, ClientError> {
        use crate::messaging::Decoded;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        // The quote text plus what the original was, so a receiver without the
        // original renders the right preview (message-content: Reply quote
        // describes the original's kind): a text excerpt, a picture's caption +
        // ThumbHash (for a thumbnail), or a voice duration.
        let (quote, original_kind, original_duration_ms, original_thumbhash) =
            match crate::messaging::decode(&stored.content).body {
                Decoded::Text(text) => (text.text, ReplyOriginalKind::Text, 0, Vec::new()),
                // Replying to a picture quotes its caption (if any) and carries
                // its ThumbHash so the quote shows a thumbnail.
                Decoded::Image(image) => (
                    image.caption.unwrap_or_default(),
                    ReplyOriginalKind::Image,
                    0,
                    image.thumbhash,
                ),
                // A voice message has no text to quote; carry its duration.
                Decoded::Audio(audio) => (
                    String::new(),
                    ReplyOriginalKind::Audio,
                    audio.duration_ms,
                    Vec::new(),
                ),
                // Replying to a video quotes its caption (if any), as a picture
                // reply quotes its caption, and carries its first-frame ThumbHash
                // so the quote shows a thumbnail; `original_kind` carries the kind
                // so a receiver without the clip renders a video preview, never the
                // "needs a newer version" placeholder (message-content: Reply quote
                // describes the original's kind; Video caption and mentions).
                Decoded::Video(video) => (
                    video.caption.unwrap_or_default(),
                    ReplyOriginalKind::Video,
                    0,
                    video.thumbhash,
                ),
                // A body this core cannot decode has no kind to carry.
                Decoded::Unsupported => (String::new(), ReplyOriginalKind::Text, 0, Vec::new()),
                // channels: a directory is never shown, so never replied to.
                Decoded::ChannelDirectory(_)
                | Decoded::RefereeHello { .. }
                | Decoded::SealedToReferee(_)
                | Decoded::VyrdsDeviceKey(_)
                | Decoded::VyrdsToReferee(_)
                | Decoded::VyrdsFromReferee(_)
                | Decoded::Reaction(_)
                | Decoded::GameGroupRequest => return Err(ClientError::NoSuchMessage),
                // A game card (its `GameStart` anchor or its result card) is a
                // chat message like any other: the quote names the game, as text
                // every receiver can render (la-pipopipette: A game card can be
                // replied to). A move or join shows no tile, so it has no reply.
                Decoded::GameEvent(event) => {
                    if crate::messaging::to_message(&self.shared.store, &stored, &self.own_user()?)
                        .is_none()
                    {
                        return Err(ClientError::NoSuchMessage);
                    }
                    let quote = match event.kind {
                        crate::games::GameKind::Vyrds => VYRDS_QUOTE,
                        _ => GAME_QUOTE,
                    };
                    (quote.to_owned(), ReplyOriginalKind::Text, 0, Vec::new())
                }
                Decoded::Profile(_) | Decoded::GroupSettings { .. } | Decoded::Delete(_) => {
                    return Err(ClientError::NoSuchMessage);
                }
            };
        let user = UserId::parse(&stored.sender_user).ok_or(ClientError::NoSuchMessage)?;
        Ok(crate::messaging::ReplyTo {
            user,
            device: stored.sender_device,
            msg_id: stored.msg_id,
            quote,
            original_kind,
            original_duration_ms,
            original_thumbhash,
        })
    }

    /// The messages in the main group whose mention of this user (or
    /// everyone) is not seen yet, in chat order (client-runtime: Unseen
    /// mentions).
    pub fn unseen_mentions(&self) -> Result<Vec<MessageId>, ClientError> {
        Ok(self.shared.store.unseen_mentions()?)
    }

    /// [`Client::unseen_mentions`] in chat `chat` (change `dms`).
    pub fn unseen_mentions_in(&self, chat: ChatId) -> Result<Vec<MessageId>, ClientError> {
        Ok(self.shared.store.unseen_mentions_in(chat.0)?)
    }

    // --- Chats (direct-messages; app-ui: Chat list) ---

    /// Whether the server this device last connected to knows DMs (it lists
    /// protocol version 2); the app offers "Message" only then.
    pub fn dms_available(&self) -> bool {
        self.shared
            .server_knows_dms
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the server this device last connected to knows named groups (it
    /// lists protocol version 3); the app offers "Create group" only then.
    pub fn named_groups_available(&self) -> bool {
        self.shared
            .server_knows_named_groups
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The chats: the lobby first, then the named groups and the DMs, newest
    /// message first, closed ones last (app-ui: Chat list).
    pub fn chats(&self) -> Result<Vec<Chat>, ClientError> {
        // One consistent read-only snapshot: the list neither waits for nor
        // blocks the engine's writes (change `chat-list-fast-load`).
        self.shared.store.snapshot_read(|| self.chats_now())
    }

    fn chats_now(&self) -> Result<Vec<Chat>, ClientError> {
        let store = &self.shared.store;
        let me = self.own_user()?;
        // no-games: Games are hidden from an opted-out user; invite cards do
        // not count as unread, and game groups are not listed. Every game the
        // store folds is a Pipopipette game.
        let games_hidden = !self.plays(GameSwitch::Pipopipette)?;
        let summary = |id: ChatId, kind: ChatKind, group_id: &[u8]| -> Result<Chat, ClientError> {
            let games_waiting = if games_hidden {
                0
            } else {
                store.games_waiting_in(id.0, &me)?
            };
            Ok(Chat {
                id,
                kind,
                unread: store.unread_in(id.0)?.saturating_add(games_waiting),
                unseen_mentions: u32::try_from(store.unseen_mentions_in(id.0)?.len())
                    .unwrap_or(u32::MAX),
                last_message_at: store.last_message_at(id.0)?,
                // notification-prefs: Mute a conversation. Per-conversation
                // marker; whole-app mute is shown globally, not per row.
                muted: store.is_conversation_muted(group_id)?,
                history_floor: store.has_history_floor(id.0)?,
            })
        };
        let mut chats = Vec::new();
        if let Some(main) = store.group()? {
            chats.push(summary(ChatId::MAIN, ChatKind::Lobby, &main.group_id)?);
        }
        let mut others = Vec::new();
        // channels: Joined channels in the chat list.
        for channel in store.channels()? {
            if !channel.joined {
                continue;
            }
            others.push(summary(
                ChatId(channel.chat),
                ChatKind::Channel {
                    name: channel.name,
                    archived: channel.archived_at.is_some(),
                },
                &[],
            )?);
        }
        for dm in store.dms()? {
            let closed = dm.closed_at.is_some();
            // hidden-game-groups: Hidden game groups never appear in any list;
            // nor do the old visible game groups, which have no chat.
            if dm.channels_group || dm.game {
                continue;
            }
            if dm.named {
                others.push(summary(
                    ChatId(dm.chat),
                    ChatKind::Group {
                        name: dm.name,
                        closed,
                    },
                    &dm.group_id,
                )?);
                continue;
            }
            let Some(peer) = UserId::parse(&dm.peer) else {
                continue;
            };
            // A DM with a blocked peer is hidden from the chat list (moderation:
            // A blocked user is hidden); it reappears on unblock.
            if store.is_user_blocked(&peer.to_string())? {
                continue;
            }
            let waiting = !closed && !self.dm_has_peer(&dm.group_id, &peer)?;
            others.push(summary(
                ChatId(dm.chat),
                ChatKind::Dm {
                    peer,
                    waiting,
                    closed,
                },
                &dm.group_id,
            )?);
        }
        others.sort_by(|a, b| {
            let closed = |c: &Chat| {
                matches!(
                    c.kind,
                    ChatKind::Dm { closed: true, .. }
                        | ChatKind::Group { closed: true, .. }
                        | ChatKind::Channel { archived: true, .. }
                )
            };
            closed(a)
                .cmp(&closed(b))
                .then(b.last_message_at.cmp(&a.last_message_at))
                .then(a.id.cmp(&b.id))
        });
        chats.extend(others);
        Ok(chats)
    }

    // --- Named groups (multi-group; admin only to create and moderate) ---

    /// Admin: creates a named group with `name` (if given) and adds the
    /// version 3 devices of `members`, which finishes in the background
    /// ([`Event::ChatsChanged`]); returns its chat. Fails with
    /// [`ClientError::NotAdmin`] on other devices and
    /// [`ClientError::GroupsUnavailable`] on a server below version 3.
    pub async fn create_named_group(
        &self,
        name: Option<&str>,
        members: &[UserId],
    ) -> Result<ChatId, ClientError> {
        let mut group_id = [0u8; 16];
        getrandom::fill(&mut group_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let (name, members) = (name.map(str::to_owned), members.to_vec());
        self.job(move |reply| Job::CreateNamedGroup {
            group_id: group_id.to_vec(),
            name,
            members,
            game: false,
            reply,
        })
        .await?;
        let chat = self
            .shared
            .store
            .dm_by_group(&group_id)?
            .ok_or(ClientError::NoSuchChat)?;
        Ok(ChatId(chat.chat))
    }

    /// Admin: creates a game group with `name` (if given), which finishes in
    /// the background ([`Event::ChatsChanged`]); returns its chat. A game group
    /// is a named group that also carries the game marker (game-referee design
    /// D5): the server sees and governs a named group, clients recognise the
    /// game. Fails with [`ClientError::NotAdmin`] on other devices and
    /// [`ClientError::GroupsUnavailable`] on a server below version 3.
    pub async fn create_game_group(&self, name: Option<&str>) -> Result<ChatId, ClientError> {
        let mut group_id = [0u8; 16];
        getrandom::fill(&mut group_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let name = name.map(str::to_owned);
        self.job(move |reply| Job::CreateNamedGroup {
            group_id: group_id.to_vec(),
            name,
            members: Vec::new(),
            game: true,
            reply,
        })
        .await?;
        let chat = self
            .shared
            .store
            .dm_by_group(&group_id)?
            .ok_or(ClientError::NoSuchChat)?;
        Ok(ChatId(chat.chat))
    }

    pub(crate) fn named_group(&self, chat: ChatId) -> Result<crate::store::DmRow, ClientError> {
        self.shared
            .store
            .dm_by_chat(chat.0)?
            .filter(|row| row.named && !row.channels_group && row.channel.is_none())
            .ok_or(ClientError::NoSuchChat)
    }

    // --- Channels (channels; open rooms inside the one channels group) ---

    /// Whether the server this device last connected to knows channels (it
    /// lists protocol version 5).
    pub fn channels_available(&self) -> bool {
        self.shared
            .server_knows_channels
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// app-shell: Bottom navigation. Whether the app shows Channels: this device
    /// has the channels group, or is an admin's that can create the first
    /// channel, and with it the group.
    pub fn shows_channels(&self) -> Result<bool, ClientError> {
        Ok(self.shared.store.channels_group()?.is_some()
            || (self.channels_available() && self.is_admin()?))
    }

    /// channels: Browse and read without joining. Every live channel this
    /// device knows, by name; archived ones only if joined (an archived channel
    /// leaves the Channels list). Unread counts only joined ones.
    pub fn channels(&self) -> Result<Vec<Channel>, ClientError> {
        let mut channels = self.known_channels()?;
        channels.retain(|c| c.joined || !c.archived);
        Ok(channels)
    }

    /// Every channel the directory has named, by name, archived ones included:
    /// what a channel mention can open (app-ui: Names in messages open what
    /// they name).
    pub fn known_channels(&self) -> Result<Vec<Channel>, ClientError> {
        let store = &self.shared.store;
        let mut out = Vec::new();
        if store.channels_group()?.is_none() {
            return Ok(out);
        }
        for channel in store.channels()? {
            let Some(name) = channel.name else {
                continue;
            };
            let archived = channel.archived_at.is_some();
            out.push(Channel {
                id: ChatId(channel.chat),
                channel_id: channel.channel_id,
                name,
                joined: channel.joined,
                archived,
                unread: if channel.joined {
                    store.unread_in(channel.chat)?
                } else {
                    0
                },
                last_message_at: store.last_message_at(channel.chat)?,
            });
        }
        Ok(out)
    }

    /// app-shell: A new channel shows a dot. Whether this device knows a live
    /// channel the user neither joined nor has had in view.
    pub fn has_unseen_channel(&self) -> Result<bool, ClientError> {
        let store = &self.shared.store;
        Ok(store.channels_group()?.is_some() && store.has_unseen_channel()?)
    }

    /// Records that the user had the Channels list in view, on this device only.
    pub fn mark_channels_seen(&self) -> Result<(), ClientError> {
        Ok(self.shared.store.mark_channels_seen()?)
    }

    /// The channel `chat`, or [`ClientError::NoSuchChat`].
    fn channel_row(&self, chat: ChatId) -> Result<crate::store::ChannelRow, ClientError> {
        self.shared
            .store
            .channel_by_chat(chat.0)?
            .ok_or(ClientError::NoSuchChat)
    }

    /// Admin: creates the channel `name` (without `#`) and joins it; creates
    /// the channels group first if the server has none. Returns its chat.
    /// [`ClientError::InvalidChannelName`] unless 1 to 32 of `a-z0-9-` and not
    /// `lobby`; [`ClientError::ChannelsUnavailable`] below protocol version 5.
    pub async fn create_channel(&self, name: &str) -> Result<ChatId, ClientError> {
        if !protocol::channels::valid_channel_name(name) {
            return Err(ClientError::InvalidChannelName);
        }
        let mut channel_id = [0u8; 16];
        getrandom::fill(&mut channel_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let name = name.to_owned();
        self.job(move |reply| Job::CreateChannel {
            channel_id,
            name,
            reply,
        })
        .await?;
        let channel = self
            .shared
            .store
            .channel(&channel_id)?
            .ok_or(ClientError::NoSuchChat)?;
        Ok(ChatId(channel.chat))
    }

    /// Admin: archives the channel `chat` for everyone: read-only, gone from
    /// the Channels list, history kept (channels: Admin archives a channel).
    pub async fn archive_channel(&self, chat: ChatId) -> Result<(), ClientError> {
        let channel = self.channel_row(chat)?;
        self.job(move |reply| Job::ArchiveChannel {
            channel_id: channel.channel_id,
            reply,
        })
        .await
    }

    /// Joins the channel `chat`: it shows in the chat list, counts toward
    /// unread and wakes this user's devices (channels: Join and leave a
    /// channel). Not for an archived channel.
    pub async fn join_channel(&self, chat: ChatId) -> Result<(), ClientError> {
        let channel = self.channel_row(chat)?;
        if channel.archived_at.is_some() {
            return Err(ClientError::ChatClosed);
        }
        self.set_channel_subscription(channel.channel_id, true)
            .await
    }

    /// Leaves the channel `chat`: it leaves the chat list and stops waking this
    /// user's devices; still readable from the Channels list. First resigns the
    /// user's unfinished games in it (channels: Leaving a channel resigns its
    /// games).
    pub async fn leave_channel(&self, chat: ChatId) -> Result<(), ClientError> {
        let channel = self.channel_row(chat)?;
        if self.is_connected() && channel.archived_at.is_none() {
            for game_id in self.games_to_leave(chat)? {
                self.leave_game(chat, game_id)?;
            }
        }
        self.set_channel_subscription(channel.channel_id, false)
            .await
    }

    /// The games of the channel `chat` that leaving it resigns: the unfinished
    /// ones this user is in, and those whose own start or join is still sending.
    fn games_to_leave(&self, chat: ChatId) -> Result<Vec<[u8; 16]>, ClientError> {
        use crate::games::content::GameAction;
        let store = &self.shared.store;
        let mut games: Vec<[u8; 16]> = self
            .unfinished_games()?
            .into_iter()
            .filter(|(in_chat, _)| *in_chat == chat)
            .map(|(_, game_id)| game_id)
            .collect();
        for message in store.outgoing_in_flight()? {
            if message.chat == chat.0
                && let crate::messaging::Decoded::GameEvent(event) =
                    crate::messaging::decode(&message.content).body
                && event.kind == crate::games::GameKind::Pipopipette
                && matches!(event.action, GameAction::Start { .. } | GameAction::Join)
                && !games.contains(&event.game_id)
            {
                games.push(event.game_id);
            }
        }
        let mut leaving = Vec::with_capacity(games.len());
        for game_id in games {
            if !store.own_game_resign_sending(chat.0, &game_id)? {
                leaving.push(game_id);
            }
        }
        Ok(leaving)
    }

    async fn set_channel_subscription(
        &self,
        channel_id: [u8; 16],
        subscribed: bool,
    ) -> Result<(), ClientError> {
        self.job(move |reply| Job::SetChannelSubscription {
            channel_id,
            subscribed,
            reply,
        })
        .await
    }

    /// Admin: adds the version 3 devices of `user` to the named group `chat`.
    pub async fn add_to_group(&self, chat: ChatId, user: &UserId) -> Result<(), ClientError> {
        let row = self.named_group(chat)?;
        let user = user.clone();
        self.job(move |reply| Job::AddToGroup {
            group_id: row.group_id,
            user,
            reply,
        })
        .await
    }

    /// Admin: removes all devices of `user` from the named group `chat`; they
    /// stay in the lobby.
    pub async fn remove_from_group(&self, chat: ChatId, user: &UserId) -> Result<(), ClientError> {
        let row = self.named_group(chat)?;
        let user = user.clone();
        self.job(move |reply| Job::RemoveFromGroup {
            group_id: row.group_id,
            user,
            reply,
            after: None,
        })
        .await
    }

    /// Admin: sets the name of the named group `chat` for every member
    /// (message-content: Group settings travel encrypted). The lobby's name is
    /// fixed: it is [`ClientError::NoSuchChat`] here.
    pub fn rename_group(&self, chat: ChatId, name: &str) -> Result<MessageId, ClientError> {
        if !self.is_group_admin(chat)? {
            return Err(ClientError::NotAdmin);
        }
        let row = self.named_group(chat)?;
        if row.closed_at.is_some() {
            return Err(ClientError::ChatClosed);
        }
        let content =
            crate::messaging::encode_group_settings(Some(name), self.now()).map_err(too_long)?;
        self.shared.store.set_named_name(&row.group_id, name)?;
        let id = self.queue_content(chat.0, &content)?;
        self.shared.events.emit(Event::ChatsChanged);
        Ok(id)
    }

    /// Admin: closes the named group `chat` (`Admin.CloseGroup`). It becomes
    /// read-only for everyone; the lobby cannot be closed.
    pub async fn close_group(&self, chat: ChatId) -> Result<(), ClientError> {
        let row = self.named_group(chat)?;
        self.job(move |reply| Job::CloseGroup {
            group_id: row.group_id,
            reply,
        })
        .await
    }

    /// message-deletion: Remove a closed DM. Tells the server
    /// (`Dms.RemoveClosedDm`, so the DM leaves the user's other devices too),
    /// then deletes the DM, its stored messages and its read mark here. Nothing
    /// is deleted if the server call fails. [`ClientError::NoSuchChat`] unless
    /// `chat` is a closed DM; an open DM, a group and the lobby cannot be
    /// removed this way.
    pub async fn remove_closed_dm(&self, chat: ChatId) -> Result<(), ClientError> {
        let row = self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .filter(|row| !row.named && row.closed_at.is_some())
            .ok_or(ClientError::NoSuchChat)?;
        self.job(move |reply| Job::RemoveClosedDm {
            group_id: row.group_id,
            reply,
        })
        .await
    }

    /// message-deletion: Remove a closed group. As [`Client::remove_closed_dm`],
    /// for a named group the admin closed: the server's removed set first (so it
    /// leaves the user's other devices too), then the local delete. Nothing is
    /// deleted if the server call fails. [`ClientError::NoSuchChat`] unless
    /// `chat` is a closed named group; an open group, a game group, the lobby
    /// and a channel cannot be removed.
    pub async fn remove_closed_group(&self, chat: ChatId) -> Result<(), ClientError> {
        let row = self.named_group(chat)?;
        if row.closed_at.is_none() || row.game {
            return Err(ClientError::NoSuchChat);
        }
        self.job(move |reply| Job::RemoveClosedDm {
            group_id: row.group_id,
            reply,
        })
        .await
    }

    // --- Notification prefs (notification-prefs; change `mute-notifications`) ---

    /// Mutes or unmutes `target` (notification-prefs: Mute a conversation; Mute
    /// the whole app). Tells the server (`Prefs.SetMutePref`, so the preference
    /// reaches this user's other devices), then records it here. Nothing changes
    /// locally if the server call fails (an old server answers `UNIMPLEMENTED`,
    /// surfaced as [`ClientError`], and the conversation stays unmuted).
    /// [`ClientError::NoSuchChat`] for an unknown conversation.
    pub async fn set_mute_pref(&self, target: MuteTarget, muted: bool) -> Result<(), ClientError> {
        let (scope, group_id) = match target {
            // channels: leaving is how a channel is silenced; it has no mute
            // of its own (muting would silence the whole channels group).
            MuteTarget::Conversation(chat) if chat.0 < 0 => return Err(ClientError::NoSuchChat),
            MuteTarget::Conversation(chat) => {
                (pb::MuteScope::Conversation, self.group_id_of(chat)?)
            }
            MuteTarget::Global => (pb::MuteScope::Global, Vec::new()),
        };
        self.job(move |reply| Job::SetMutePref {
            scope,
            group_id,
            muted,
            reply,
        })
        .await
    }

    /// The user's mute preferences, as this device holds them
    /// (notification-prefs: Mute preference sync).
    pub fn mute_prefs(&self) -> Result<MutePrefs, ClientError> {
        let store = &self.shared.store;
        let mut muted_chats = Vec::new();
        for group_id in store.muted_group_ids()? {
            if let Some(chat) = self.chat_of_group(&group_id)? {
                muted_chats.push(chat);
            }
        }
        Ok(MutePrefs {
            muted_chats,
            muted_all: store.muted_all()?,
        })
    }

    // --- Presence (manual-presence; change `manual-presence`) ---

    /// Sets this user's own manual presence flag (manual-presence: Setting your
    /// status): records it on this device at once, then sends it to the server —
    /// now if connected to a server that knows presence, else on the next
    /// connect. The flag is durable and manual: it is unaffected by connection
    /// state and the server keeps it until the user changes it, distributing it
    /// to everyone who shares a conversation with this user.
    pub fn set_presence(&self, status: Presence) -> Result<(), ClientError> {
        self.shared.store.set_self_presence(status.to_protocol())?;
        if let Some(running) = self.running.lock().as_ref() {
            let _ = running.commands.try_send(Command::SetPresence(status));
        }
        Ok(())
    }

    /// This user's own manual presence flag, as this device holds it
    /// (manual-presence: Manual status, never inferred).
    pub fn my_presence(&self) -> Result<Presence, ClientError> {
        Ok(Presence::from_protocol(
            self.shared.store.self_presence()?.status,
        ))
    }

    /// The manual presence flag this device last learned for `user`, or `None`
    /// when it has learned none — the UI then shows no dot rather than guess a
    /// colour (manual-presence: Presence indicator on avatars).
    pub fn presence_of(&self, user: &UserId) -> Result<Option<Presence>, ClientError> {
        Ok(self
            .shared
            .store
            .peer_presence(&user.to_string())?
            .map(Presence::from_protocol))
    }

    /// Whether notifications for `chat` are silenced right now: whole-app mute,
    /// or this conversation muted individually (notification-prefs).
    pub fn is_muted(&self, chat: ChatId) -> Result<bool, ClientError> {
        if self.shared.store.muted_all()? {
            return Ok(true);
        }
        match self.group_id_of(chat) {
            Ok(group_id) => Ok(self.shared.store.is_conversation_muted(&group_id)?),
            // An unknown or not-yet-joined conversation cannot be muted.
            Err(ClientError::NoSuchChat | ClientError::NoGroup) => Ok(false),
            Err(error) => Err(error),
        }
    }

    // --- Local notifications (change `smarter-notifications`) ---

    /// What to show as this device's notifications right now: per conversation
    /// with unread messages its type and unread count, plus the pending
    /// admin-events (local-notifications: The device builds the notification
    /// locally). Metadata only: no sender, body or caption exists in the
    /// result. Recomputed from the core's unread state on every call, so a
    /// missed, collapsed or duplicated wake cannot change the count
    /// (local-notifications: Unread count, not push count). Muted and closed
    /// conversations are left out, and whole-app mute silences everything
    /// (the local gate for `mute-notifications`).
    pub fn notification_summary(&self) -> Result<NotificationSummary, ClientError> {
        let store = &self.shared.store;
        let chats = self.chats()?;
        let events = store
            .admin_events()?
            .into_iter()
            .map(|(id, kind, group_id)| crate::notification::StoredEvent { id, kind, group_id })
            .collect();
        let games = self.pending_game_notifications(&chats)?;
        Ok(crate::notification::build(
            &chats,
            store.muted_all()?,
            events,
            games,
            |group_id| self.chat_of_group(group_id).ok().flatten(),
        ))
    }

    /// The finished games, across every conversation, whose game-over the local
    /// player has not yet seen (local-notifications: Game over raises a
    /// first-person notification). A game is folded from its own event log and
    /// included only when it is finished with a decisive or tied result, the
    /// local user was one of its players, and it is not already marked seen
    /// (`game_notified`). A spectator's game and a game cancelled before a move
    /// raise nothing. The mute and closed gates are applied in
    /// [`crate::notification::build`].
    fn pending_game_notifications(
        &self,
        chats: &[crate::events::Chat],
    ) -> Result<Vec<crate::notification::GameNotification>, ClientError> {
        use crate::games::GameResult;
        use crate::notification::{GameNotification, GameOverOutcome};
        let store = &self.shared.store;
        let Some(me) = self.user_id()? else {
            return Ok(Vec::new());
        };
        if !self.plays(GameSwitch::Pipopipette)? {
            return Ok(Vec::new());
        }
        let mut pending = Vec::new();
        for chat in chats {
            let notified = store.games_notified_in_chat(chat.id.0)?;
            for game_id in store.games_in_chat(chat.id.0)? {
                if notified.contains(&game_id) {
                    continue;
                }
                let Some(game) = store.game(chat.id.0, &game_id)? else {
                    continue;
                };
                if !game.is_finished() {
                    continue;
                }
                let scores = game.scores();
                // Only a player is notified; a spectator sees no win/lose.
                if !scores.iter().any(|(user, _)| *user == me) {
                    continue;
                }
                let outcome = match game.result() {
                    Some(GameResult::Winner(user)) if user == me => GameOverOutcome::Won,
                    Some(GameResult::Winner(_)) => GameOverOutcome::Lost,
                    Some(GameResult::Tie(users)) if users.contains(&me) => GameOverOutcome::Tied,
                    Some(GameResult::Tie(_)) => GameOverOutcome::Lost,
                    // Cancelled before a move, or voided by a removal:
                    // nothing to report.
                    Some(GameResult::NoContest | GameResult::Void) | None => continue,
                };
                let your_score = scores
                    .iter()
                    .find(|(user, _)| *user == me)
                    .map(|(_, boxes)| *boxes)
                    .unwrap_or(0);
                let top_other_score = scores
                    .iter()
                    .filter(|(user, _)| *user != me)
                    .map(|(_, boxes)| *boxes)
                    .max()
                    .unwrap_or(0);
                pending.push(GameNotification {
                    chat: chat.id,
                    kind: ConversationKind::of(&chat.kind),
                    name: crate::notification::chat_name(&chat.kind),
                    game_id,
                    outcome,
                    your_score,
                    top_other_score,
                });
            }
        }
        Ok(pending)
    }

    /// Marks each given `(chat, game_id)`'s game-over as seen, so the summary
    /// leaves it out from then on (the app calls this after it shows a game-over
    /// notification, or when the user is in the app).
    pub fn clear_game_notifications(
        &self,
        games: &[(ChatId, [u8; 16])],
    ) -> Result<(), ClientError> {
        for (chat, game_id) in games {
            self.shared.store.mark_game_notified(chat.0, game_id)?;
        }
        Ok(())
    }

    /// The type of the conversation whose wire `group_id` is `group_id`, from the
    /// device's local record alone: no message is read or decrypted
    /// (local-notifications: Conversation type without decryption). `None` for a
    /// group this device does not know.
    pub fn conversation_kind_of_group(
        &self,
        group_id: &[u8],
    ) -> Result<Option<ConversationKind>, ClientError> {
        let store = &self.shared.store;
        if store.is_main(group_id)? {
            return Ok(Some(ConversationKind::Lobby));
        }
        Ok(store.dm_by_group(group_id)?.map(|dm| {
            if dm.named {
                ConversationKind::NamedGroup
            } else {
                ConversationKind::Dm
            }
        }))
    }

    /// The wire `group_id` of `chat` (the id a push-woken device sees on an
    /// `Envelope`); [`NoSuchChat`](ClientError::NoSuchChat) for an unknown one.
    pub fn chat_group_id(&self, chat: ChatId) -> Result<Vec<u8>, ClientError> {
        self.group_id_of(chat)
    }

    /// Forgets the pending admin-events up to `up_to` (the largest
    /// [`AdminEvent::id`] the app notified for, or the user is looking at the
    /// app and needs no notification for them).
    pub fn clear_admin_events(&self, up_to: i64) -> Result<(), ClientError> {
        self.shared.store.clear_admin_events(up_to)?;
        Ok(())
    }

    // --- Moderation (block + report; change `report-and-block`) ---

    /// Blocks `user` on this device (moderation: Block a user): records the id
    /// in the local block list so the display and notification paths skip the
    /// user's messages and DM. Local only — it writes no RPC and no server
    /// marker, and never travels to the user's other devices or to the blocked
    /// user (design D1). Idempotent; blocking never changes group membership or
    /// MLS state.
    pub fn block_user(&self, user: &UserId) -> Result<(), ClientError> {
        self.shared.store.block_user(&user.to_string())?;
        Ok(())
    }

    /// Unblocks `user` on this device (moderation: Block a user — Unblock): the
    /// user's stored messages and any DM are shown again. Idempotent.
    pub fn unblock_user(&self, user: &UserId) -> Result<(), ClientError> {
        self.shared.store.unblock_user(&user.to_string())?;
        Ok(())
    }

    /// Whether this device has blocked `user`.
    pub fn is_blocked(&self, user: &UserId) -> Result<bool, ClientError> {
        Ok(self.shared.store.is_user_blocked(&user.to_string())?)
    }

    /// The users this device has blocked, sorted (moderation: Block a user).
    pub fn blocked_users(&self) -> Result<Vec<UserId>, ClientError> {
        Ok(self
            .shared
            .store
            .blocked_users()?
            .iter()
            .filter_map(|id| crate::messaging::parse_user(id))
            .collect())
    }

    /// Reports `target` to the admin (moderation: Report a message; Report a DM
    /// message; Report a user) by sending a report `Content.Text` over a DM with
    /// the admin, reusing the existing DM path. A group/lobby message report
    /// carries a reference (reported user + group id + wire `msg_id`); a DM
    /// message report quotes the offending text (reply-quote rules); a user
    /// report carries only the reported user and the reason. No new wire message
    /// is added, and no DM key or ciphertext leaves this device.
    pub async fn report(&self, target: ReportTarget, reason: &str) -> Result<(), ClientError> {
        let report = self.compose_report(target, reason)?;
        let admin = self.admin_user()?.ok_or(ClientError::NoGroup)?;
        let text = crate::moderation::compose(&report);
        let chat = self.open_dm(&admin).await?;
        self.send_message_in(chat, &text, &[], None)?;
        Ok(())
    }

    /// Builds the [`Report`] for `target`, reading the reported user from the
    /// stored message's authenticated sender and referencing a group/lobby
    /// message or quoting a DM one.
    fn compose_report(&self, target: ReportTarget, reason: &str) -> Result<Report, ClientError> {
        let reason = reason.to_string();
        match target {
            ReportTarget::User(user) => Ok(Report {
                reported: user,
                reason,
                kind: ReportKind::User,
            }),
            ReportTarget::Message(id) => {
                let stored = self
                    .shared
                    .store
                    .message(id)?
                    .ok_or(ClientError::NoSuchMessage)?;
                let reported = crate::messaging::parse_user(&stored.sender_user)
                    .ok_or(ClientError::NoSuchMessage)?;
                // A DM chat (not the lobby, not a named group) means the admin
                // is not a member, so the report must quote the content.
                let is_dm = match self.shared.store.dm_by_chat(stored.chat)? {
                    Some(dm) => !dm.named,
                    None => false,
                };
                let kind = if is_dm {
                    ReportKind::Dm {
                        quote: protocol::message_content::reply_quote(&quotable_text(
                            &stored.content,
                        )),
                    }
                } else {
                    ReportKind::Group {
                        group_id: self.group_id_of(ChatId(stored.chat))?,
                        msg_id: stored.msg_id.to_vec(),
                    }
                };
                Ok(Report {
                    reported,
                    reason,
                    kind,
                })
            }
        }
    }

    /// Parses a report `Content.Text` the admin received (moderation: A report
    /// reaches the admin), or `None` for an ordinary message. The admin's app
    /// calls it to present a report distinctly from a DM.
    pub fn parse_report(&self, text: &str) -> Option<Report> {
        crate::moderation::parse(text)
    }

    /// The chat whose wire `group_id` this is, or `None` for an unknown group
    /// (game-push: A game push opens its game group). The channels' shared game
    /// group gives the channel of the newest game this user takes part in, or
    /// `None` without one.
    pub fn chat_for_group_id(&self, group_id: &[u8]) -> Result<Option<ChatId>, ClientError> {
        let store = &self.shared.store;
        if let Some(parent) = store.game_group_parent(group_id)?
            && store.is_channels_group(&parent)?
        {
            return Ok(store
                .latest_channel_game_chat(&self.own_user()?)?
                .map(ChatId));
        }
        self.chat_of_group(group_id)
    }

    /// The chat `group_id` belongs to, or `None` for an unknown group. A hidden
    /// game group belongs to its chat, and one with no valid link to no chat
    /// (game-push: A game push opens its game group).
    fn chat_of_group(&self, group_id: &[u8]) -> Result<Option<ChatId>, ClientError> {
        let store = &self.shared.store;
        if store.is_main(group_id)? {
            return Ok(Some(ChatId::MAIN));
        }
        let Some(dm) = store.dm_by_group(group_id)? else {
            return Ok(None);
        };
        if !dm.game {
            return Ok(Some(ChatId(dm.chat)));
        }
        match store.game_group_parent(group_id)? {
            Some(parent) if parent != group_id => self.chat_of_group(&parent),
            _ => Ok(None),
        }
    }

    /// The members of `chat` who are away: every device of theirs is paused
    /// (device-pause: A paused device stays a member). They are in the member
    /// lists as before, and messages to a chat with nobody else in it wait for
    /// them. Empty for a closed chat; a channel answers for the channels group.
    pub fn away_members(&self, chat: ChatId) -> Result<Vec<UserId>, ClientError> {
        let store = &self.shared.store;
        let own = self.own_user()?;
        let Some(group_id) = self.group_behind(chat)? else {
            return Ok(Vec::new());
        };
        let group = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::mls::group::load(store.mls(), &group_id)?)
        })?;
        Ok(group
            .map(|group| crate::membership::pause::away_users(&group))
            .unwrap_or_default()
            .into_iter()
            .filter(|user| *user != own)
            .collect())
    }

    /// The member devices of the named group `chat`, as this device sees
    /// them (the admin's member picker), paused ones included; empty once the
    /// group is closed.
    pub fn group_members(&self, chat: ChatId) -> Result<Vec<Member>, ClientError> {
        let Some(group) = self.load_named_group(chat)? else {
            return Ok(Vec::new());
        };
        let mut members = self.listed_members(&group)?;
        members.sort();
        Ok(members)
    }

    /// Those of [`Client::group_members`] that read what is sent to `chat` now:
    /// the ones that are not paused.
    pub fn present_members(&self, chat: ChatId) -> Result<Vec<Member>, ClientError> {
        let Some(group) = self.load_named_group(chat)? else {
            return Ok(Vec::new());
        };
        let mut members = self.listed_members(&group)?;
        members.retain(|member| !crate::membership::pause::is_paused(&group, &member.device));
        members.sort();
        Ok(members)
    }

    fn load_named_group(
        &self,
        chat: ChatId,
    ) -> Result<Option<openmls::prelude::MlsGroup>, ClientError> {
        let row = self.named_group(chat)?;
        let store = &self.shared.store;
        store.transaction(|| Ok(crate::mls::group::load(store.mls(), &row.group_id)?))
    }

    /// service-accounts: Service accounts are never listed. The member devices
    /// of `group` whose user's pinned class is `ACCOUNT_CLASS_USER`.
    fn listed_members(
        &self,
        group: &openmls::prelude::MlsGroup,
    ) -> Result<Vec<Member>, ClientError> {
        let store = &self.shared.store;
        let devices = crate::membership::pause::member_devices(group);
        let mut classes = std::collections::BTreeMap::new();
        for (user, _) in &devices {
            let user = user.to_string();
            if let std::collections::btree_map::Entry::Vacant(entry) = classes.entry(user) {
                let class = store.pinned_class(entry.key())?;
                entry.insert(class);
            }
        }
        let all = devices
            .into_iter()
            .map(|(user, device)| Member { user, device });
        Ok(crate::engine::step::hidden::listed(all, |member| {
            classes
                .get(&member.user.to_string())
                .copied()
                .unwrap_or(AccountClass::User)
        }))
    }

    /// Whether a device of `peer` can read the DM `group_id` now, as this device
    /// sees it.
    fn dm_has_peer(&self, group_id: &[u8], peer: &UserId) -> Result<bool, ClientError> {
        let store = &self.shared.store;
        let group = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::mls::group::load(store.mls(), group_id)?)
        })?;
        Ok(group.is_some_and(|g| !crate::membership::leaves_of_user(&g, peer).is_empty()))
    }

    /// The open DM with `user`, opening it first if there is none
    /// (direct-messages: Opening a DM). It can be written to at once; its
    /// messages go out once one of the peer's devices is in it.
    pub async fn open_dm(&self, user: &UserId) -> Result<ChatId, ClientError> {
        let peer = user.to_string();
        // direct-messages: No DM with a service account.
        if self.shared.store.pinned_class(&peer)?.is_service() {
            return Err(ClientError::ServiceAccount(user.clone()));
        }
        if let Some(dm) = self.shared.store.open_dm_with(&peer)? {
            return Ok(ChatId(dm.chat));
        }
        let wanted = user.clone();
        self.job(|reply| Job::OpenDm {
            peer: wanted,
            reply,
        })
        .await?;
        self.shared
            .store
            .open_dm_with(&peer)?
            .map(|dm| ChatId(dm.chat))
            .ok_or(ClientError::NoSuchChat)
    }

    /// The peer of DM `chat`; `None` for the main group.
    pub fn dm_peer(&self, chat: ChatId) -> Result<Option<UserId>, ClientError> {
        if chat.is_main() {
            return Ok(None);
        }
        let dm = self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .ok_or(ClientError::NoSuchChat)?;
        Ok(UserId::parse(&dm.peer))
    }

    /// The user has seen chat `chat` up to its newest message (app-ui: Chat
    /// list, the unread mark).
    pub fn mark_chat_read(&self, chat: ChatId) -> Result<(), ClientError> {
        let newest = self
            .shared
            .store
            .history_in(chat.0, 1)?
            .last()
            .map(|m| m.id.0);
        if let Some(up_to) = newest {
            self.shared.store.mark_chat_read(chat.0, up_to)?;
            // read-state-sync: push the advanced mark to this user's other
            // connected devices (debounced by the engine).
            if let Some(running) = self.running.lock().as_ref() {
                let _ = running.commands.try_send(Command::ReadAdvanced(chat.0));
            }
        }
        // The user viewed the chat: the app clears its posted notifications on
        // this, whether or not the mark moved (local-notifications: Reading a
        // conversation clears its notifications).
        self.shared.events.emit(Event::ChatRead { chat });
        Ok(())
    }

    /// The read mark of chat `chat`: the local id of the newest message read
    /// last, or [`MessageId`] 0 when it was never read (app-ui: the unread
    /// divider's snapshot). Only reads; never advances the mark.
    pub fn read_mark(&self, chat: ChatId) -> Result<MessageId, ClientError> {
        Ok(MessageId(self.shared.store.chat_read_mark(chat.0)?))
    }

    /// [`Client::send_message`] in chat `chat` (change `dms`). Fails with
    /// [`ClientError::NoSuchChat`] or [`ClientError::ChatClosed`] for a DM it
    /// cannot write to.
    pub fn send_message_in(
        &self,
        chat: ChatId,
        text: &str,
        mentions: &[crate::Mention],
        reply_to: Option<MessageId>,
    ) -> Result<MessageId, ClientError> {
        if chat.is_main() {
            return self.send_message(text, mentions, reply_to);
        }
        let dm = self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .ok_or(ClientError::NoSuchChat)?;
        if dm.closed_at.is_some() {
            return Err(ClientError::ChatClosed);
        }
        let reply = reply_to.map(|id| self.reply_ref(id)).transpose()?;
        let content = crate::messaging::encode_message(text, mentions, reply.as_ref(), self.now())
            .map_err(too_long)?;
        self.queue_content(chat.0, &content)
    }

    // --- Reactions (pet-reactions) ---

    /// Reacts to message `id` of `chat` with `pose` (pet-reactions: React with a
    /// pet pose; One reaction per person): it replaces the user's reaction
    /// there, and the pose the user already has removes it. Queued silently,
    /// connected or not. Fails with [`ClientError::NoSuchMessage`] for a game
    /// card, a deleted message or one the server has not accepted, and with
    /// [`ClientError::ChatClosed`] in a closed chat or an archived channel.
    pub fn react(
        &self,
        chat: ChatId,
        id: MessageId,
        pose: crate::pet::ReactionPose,
    ) -> Result<(), ClientError> {
        let store = &self.shared.store;
        if !chat.is_main() {
            let dm = store.dm_by_chat(chat.0)?.ok_or(ClientError::NoSuchChat)?;
            let archived = store
                .channel_by_chat(chat.0)?
                .is_some_and(|channel| channel.archived_at.is_some());
            if dm.closed_at.is_some() || archived {
                return Err(ClientError::ChatClosed);
            }
        }
        let own = self.own_user()?;
        let stored = store
            .message(id)?
            .filter(|m| m.chat == chat.0 && m.server_seq.is_some())
            .ok_or(ClientError::NoSuchMessage)?;
        if !crate::messaging::to_message(store, &stored, &own)
            .is_some_and(|message| can_be_reacted_to(&message.body))
        {
            return Err(ClientError::NoSuchMessage);
        }
        let own_name = own.to_string();
        let same = store
            .reactions_in(chat.0)?
            .get(&(stored.sender_device, stored.msg_id))
            .is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.user == own_name && r.pose == pose.to_wire())
            });
        let content = crate::messaging::encode_reaction(
            &crate::messaging::ReactionContent {
                target_user: UserId::parse(&stored.sender_user)
                    .ok_or(ClientError::NoSuchMessage)?,
                target_device: stored.sender_device,
                target_msg_id: stored.msg_id,
                pose: if same { 0 } else { pose.to_wire() },
            },
            self.now(),
        );
        self.queue_content(chat.0, &content)?;
        Ok(())
    }

    // --- Deleting (message-deletion) ---

    /// Deletes the stored chat message `id` in chat `chat` for everyone
    /// (message-deletion: Who may delete). An own message the server never
    /// accepted (still `sending` or `failed`) is cleared locally in any chat —
    /// a cancel-send + remove with no tombstone, a failed tombstone and a delete
    /// still waiting included. For
    /// a delivered (accepted) message: in the lobby and named groups only an
    /// admin device may delete, any message; in a DM only the user's own
    /// message. It queues a superseding `Content.Delete`, sent like any message;
    /// clients show a tombstone, and the server drops the target's undelivered
    /// copies. A media delete also purges the stored blob once the delete is
    /// accepted. Returns the local id of the queued delete. Fails with
    /// [`ClientError::CannotDelete`] when this device may not delete it,
    /// [`ClientError::NoSuchMessage`] when there is no such chat message in
    /// `chat`, or [`ClientError::ChatClosed`] for a closed DM.
    pub fn delete_message(&self, chat: ChatId, id: MessageId) -> Result<MessageId, ClientError> {
        use crate::messaging::Decoded;
        let account = self.account()?;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        if stored.chat != chat.0 {
            return Err(ClientError::NoSuchMessage);
        }
        let body = crate::messaging::decode(&stored.content).body;
        // State the chat never shows is no message to delete.
        if matches!(
            body,
            Decoded::Profile(_)
                | Decoded::GroupSettings { .. }
                | Decoded::Reaction(_)
                | Decoded::GameGroupRequest
        ) {
            return Err(ClientError::NoSuchMessage);
        }
        // message-deletion: Sender clears their own unsent message. Asked before
        // any other rule, so nothing the server never accepted can get stuck: a
        // failed tombstone and a delete still waiting included. The outbox only
        // sends rows still in the store, so removing the row cancels the send.
        if stored.outgoing
            && matches!(
                stored.status,
                Some(SendStatus::Sending) | Some(SendStatus::Failed { .. })
            )
        {
            if self.shared.store.delete_unsent_own(id)? {
                self.wipe_media_of(&stored.content)?;
            }
            return Ok(id);
        }
        if stored.deleted || matches!(body, Decoded::Delete(_)) {
            return Err(ClientError::NoSuchMessage);
        }
        let own_user = UserId::new(account.username.clone(), account.server_id.clone());
        // Who may delete: an admin in the lobby/named groups; the sender in a DM.
        let is_group = if chat.is_main() {
            true
        } else {
            let dm = self
                .shared
                .store
                .dm_by_chat(chat.0)?
                .ok_or(ClientError::NoSuchChat)?;
            if dm.closed_at.is_some() {
                return Err(ClientError::ChatClosed);
            }
            dm.named
        };
        let target_user = UserId::parse(&stored.sender_user).ok_or(ClientError::NoSuchMessage)?;
        if is_group {
            if !self.is_group_admin(chat)? {
                return Err(ClientError::CannotDelete);
            }
        } else if target_user != own_user {
            return Err(ClientError::CannotDelete);
        }
        let content = crate::messaging::encode_delete(
            &crate::messaging::DeleteContent {
                target_user,
                target_device: stored.sender_device,
                target_msg_id: stored.msg_id,
            },
            self.now(),
        )
        .map_err(too_long)?;
        self.queue_content(chat.0, &content)
    }

    // --- Images (message-content: Image messages; client-runtime: Image
    // encode pipeline, Blob crypto and send order, Image download and cache,
    // Expired media) ---

    /// Sends a picked image to the main group: [`Client::send_image_in`].
    pub async fn send_image(
        &self,
        picked: &[u8],
        caption: Option<&str>,
        mentions: &[crate::Mention],
    ) -> Result<MessageId, ClientError> {
        self.send_image_in(ChatId::MAIN, picked, caption, mentions)
            .await
    }

    /// Sends an image with an optional caption (and `mentions` of it, UTF-8
    /// byte ranges) to chat `chat`. `picked` is the file as the picker gave it
    /// (JPEG, PNG, GIF or WebP): the core turns it into a WebP of at most
    /// 2048 px and 2 MB with no metadata and keeps it in its media cache.
    ///
    /// The message is stored and queued at once, like text, connected or not.
    /// When the outbox reaches it with a connection it encrypts the picture
    /// under a fresh key, uploads the blob and only then sends the message
    /// (client-runtime: Blob crypto and send order), so a receiver never sees
    /// an image whose blob is missing. It shows as sending until then.
    pub async fn send_image_in(
        &self,
        chat: ChatId,
        picked: &[u8],
        caption: Option<&str>,
        mentions: &[crate::Mention],
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        let picked = picked.to_vec();
        let encoded =
            blocking(move || Ok(crate::media::encode::encode(&picked).map_err(MediaError::from)?))
                .await?;
        self.queue_encoded(chat, encoded, caption, mentions, None)
            .await
    }

    // --- Polaroid cards (polaroid-cards, change `channels-tab-and-cards`) ---

    /// Fetches `link` once and returns the caption and picture its page offers
    /// for a new card (polaroid-cards: The link fills in the card). The linked
    /// site sees this device's address. The defaults are empty when the site
    /// gives nothing or cannot be reached. Fails with
    /// [`ClientError::InvalidCardLink`] for a link a card may not carry.
    pub async fn card_from_link(
        &self,
        link: &str,
    ) -> Result<crate::cards::CardDefaults, ClientError> {
        if protocol::cards::card_link_host(link).is_none() {
            return Err(ClientError::InvalidCardLink);
        }
        Ok(match crate::cards::fetch::Fetcher::new() {
            Some(fetcher) => {
                crate::cards::defaults(&fetcher, link, protocol::cards::CARD_FETCH_TIMEOUT).await
            }
            None => crate::cards::CardDefaults::default(),
        })
    }

    /// Posts a polaroid card in any open chat (polaroid-cards: Post a card in a
    /// channel): a picture message with `Image.card` set, queued like
    /// [`Client::send_image_in`]. Empty text counts as none, and a card with no
    /// picture gets a plain one.
    ///
    /// Fails with [`ClientError::InvalidCardLink`], [`ClientError::TooLong`]
    /// for a caption or note over its limit, and as
    /// [`Client::send_image_in`] does for a chat that cannot be posted in.
    pub async fn send_card_in(
        &self,
        chat: ChatId,
        draft: CardDraft,
    ) -> Result<MessageId, ClientError> {
        use protocol::cards::{card_link_host, valid_card_caption, valid_card_note};
        self.account()?;
        self.check_can_queue(chat)?;
        let text = |text: Option<String>| {
            text.map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let (caption, link, note) = (text(draft.caption), text(draft.link), text(draft.note));
        if link.as_deref().is_some_and(|l| card_link_host(l).is_none()) {
            return Err(ClientError::InvalidCardLink);
        }
        if !caption.as_deref().is_none_or(valid_card_caption)
            || !note.as_deref().is_none_or(valid_card_note)
        {
            return Err(ClientError::TooLong);
        }
        let look = format!(
            "{}{}",
            caption.as_deref().unwrap_or_default(),
            link.as_deref().unwrap_or_default()
        );
        let picture = draft.picture;
        let encoded = blocking(move || {
            Ok(match picture {
                Some(picked) => crate::media::encode::encode(&picked),
                None => crate::cards::plain::picture(&look),
            }
            .map_err(MediaError::from)?)
        })
        .await?;
        let card = crate::messaging::CardContent { link, note };
        self.queue_encoded(chat, encoded, caption.as_deref(), &[], Some(card))
            .await
    }

    /// Sends a subject cutout as a sticker to the main group:
    /// [`Client::send_sticker_in`].
    pub async fn send_sticker(
        &self,
        cutout: crate::media::RgbaCutout,
    ) -> Result<MessageId, ClientError> {
        self.send_sticker_in(ChatId::MAIN, cutout, None).await
    }

    /// Sends a sticker — a transparent-background subject cutout — to chat
    /// `chat` (photo-sticker: Sticker is an image; Sticker styling and encode).
    /// `cutout` is the straight-alpha RGBA a `SegmentationSource` produced on the
    /// device; the core trims it, encodes WebP preserving the alpha and sends it
    /// down the unchanged image blob path (upload-then-`APPLICATION` order,
    /// cache, ack-delete, expiry, resend), so a sticker is an ordinary `Image`
    /// on the wire. The native side encodes nothing and never sees the key.
    ///
    /// Like an image it is queued at once, connected or not, and shows as
    /// sending until the blob is uploaded and the message accepted. A sticker
    /// carries no caption or mentions; `text` is drawn into the picture
    /// (photo-sticker: Text drawn into a sticker).
    pub async fn send_sticker_in(
        &self,
        chat: ChatId,
        cutout: crate::media::RgbaCutout,
        text: Option<crate::media::TextLayer>,
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        let encoded = blocking(move || {
            Ok(crate::media::encode::encode_cutout(&cutout, text.as_ref())
                .map_err(MediaError::from)?)
        })
        .await?;
        self.queue_encoded(chat, encoded, None, &[], None).await
    }

    /// Sends the frames of a clip as a video sticker to chat `chat`
    /// (video-sticker: Video sticker is an animated image): the core encodes one
    /// animated WebP and sends it down the unchanged image path. `sound` is the WAV
    /// of the same part of the clip, when the user keeps it.
    pub async fn send_video_sticker_in(
        &self,
        chat: ChatId,
        frames: crate::media::RgbaFrames,
        text: Option<crate::media::TextLayer>,
        sound: Option<Vec<u8>>,
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        let encoded = encode_frames(frames, text, sound).await?;
        self.queue_encoded(chat, encoded, None, &[], None).await
    }

    /// Resends the image of the own message `id` as a new message with a fresh
    /// blob, key and `msg_id`, from the picture this device kept: for when the
    /// first blob expired on the server (client-runtime: Expired media). Fails with
    /// [`ClientError::MediaNotOnDevice`] when the picture is no longer cached.
    pub async fn resend_image(&self, id: MessageId) -> Result<MessageId, ClientError> {
        use crate::messaging::Decoded;
        self.account()?;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Image(image) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if !stored.outgoing {
            return Err(ClientError::NoSuchMessage);
        }
        let chat = ChatId(stored.chat);
        self.check_can_queue(chat)?;
        let webp = self
            .cached_webp(&image.blob_id)
            .await?
            .ok_or(ClientError::MediaNotOnDevice)?;
        let encoded = crate::media::EncodedImage {
            webp,
            width: image.width,
            height: image.height,
            thumbhash: image.thumbhash,
        };
        // Drop the old failed message so its bubble does not linger beside the
        // resend (local only; it was never accepted).
        if self.shared.store.delete_failed_own(id)? {
            self.wipe_media_of(&stored.content)?;
        }
        self.queue_encoded(
            chat,
            encoded,
            image.caption.as_deref(),
            &image.mentions,
            image.card,
        )
        .await
    }

    /// Sends the picture or clip of message `id` into chat `chat` as a new
    /// message with a fresh blob, key and `msg_id`, whoever sent the original
    /// (client-runtime: Forward media). It comes from this device's cache, else
    /// it is downloaded first; nothing is encoded again. The caption goes along,
    /// its mentions do not.
    ///
    /// Fails with [`ClientError::NoSuchMessage`] for anything but a picture or a
    /// video, for a card, and for a message that was deleted, also while its
    /// media downloaded; with [`ClientError::MediaExpired`] when the media is
    /// gone; and with [`ClientError::VideoTooLarge`] for a clip over the
    /// server's limit now in force.
    pub async fn forward_media(
        &self,
        id: MessageId,
        chat: ChatId,
    ) -> Result<MessageId, ClientError> {
        use crate::messaging::Decoded;
        self.account()?;
        self.check_can_queue(chat)?;
        match self.stored_body(id)? {
            Decoded::Image(image) if image.card.is_none() => {
                let webp = self.download_image(id).await?;
                if !matches!(self.stored_body(id)?, Decoded::Image(_)) {
                    return Err(ClientError::NoSuchMessage);
                }
                let encoded = crate::media::EncodedImage {
                    webp,
                    width: image.width,
                    height: image.height,
                    thumbhash: image.thumbhash,
                };
                self.queue_encoded(chat, encoded, image.caption.as_deref(), &[], None)
                    .await
            }
            Decoded::Video(video) => {
                self.check_video_fits(&video)?;
                let path = self.download_video(id).await?;
                let mp4 =
                    blocking(move || Ok(std::fs::read(path).map_err(MediaError::from)?)).await;
                if !matches!(self.stored_body(id)?, Decoded::Video(_)) {
                    return Err(ClientError::NoSuchMessage);
                }
                self.queue_encoded_video(
                    chat,
                    mp4?,
                    video.duration_ms,
                    video.width,
                    video.height,
                    video.thumbhash,
                    video.caption.as_deref(),
                    &[],
                )
                .await
            }
            _ => Err(ClientError::NoSuchMessage),
        }
    }

    /// The picture of image message `id` as a file for the phone's gallery: a
    /// JPEG, or a PNG when it has transparency (client-runtime: Gallery copy of
    /// a picture). Downloaded first when it is not on this device. Fails like
    /// [`Client::download_image`], and with [`ClientError::NoSuchMessage`] when
    /// the message was deleted meanwhile.
    pub async fn gallery_image(
        &self,
        id: MessageId,
    ) -> Result<crate::media::GalleryImage, ClientError> {
        let webp = self.download_image(id).await?;
        let image = blocking(move || {
            Ok(crate::media::encode::gallery_copy(&webp).map_err(MediaError::from)?)
        })
        .await?;
        match self.stored_body(id)? {
            crate::messaging::Decoded::Image(_) => Ok(image),
            _ => Err(ClientError::NoSuchMessage),
        }
    }

    /// What stored message `id` holds now.
    fn stored_body(&self, id: MessageId) -> Result<crate::messaging::Decoded, ClientError> {
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        Ok(crate::messaging::decode(&stored.content).body)
    }

    /// Caches `image`, then stores its message as waiting for its blob and
    /// wakes the outbox, which uploads the blob and sends the message.
    async fn queue_encoded(
        &self,
        chat: ChatId,
        image: crate::media::EncodedImage,
        caption: Option<&str>,
        mentions: &[crate::Mention],
        card: Option<crate::messaging::CardContent>,
    ) -> Result<MessageId, ClientError> {
        let (blob_id, blob_key) = crate::media::crypto::fresh().map_err(MediaError::from)?;
        let (blob_size, media_size) = blob_sizes(
            image.webp.len(),
            protocol::blob_store::MAX_BLOB_BYTES as u64,
        );
        let content = crate::messaging::ImageContent {
            blob_id,
            blob_key,
            width: image.width,
            height: image.height,
            thumbhash: image.thumbhash,
            blob_size,
            media_size,
            caption: caption.map(str::to_owned),
            mentions: mentions.to_vec(),
            card,
        };
        // A bad caption or mention is refused before anything is kept.
        let encoded = crate::messaging::encode_image(&content, self.now()).map_err(too_long)?;
        // The sender cannot decrypt its own message, so it keeps the picture;
        // the outbox encrypts and uploads it from here.
        self.cache_webp(&blob_id, image.webp, true).await?;
        match self.queue_content_with(chat.0, &encoded, true) {
            Ok(id) => Ok(id),
            Err(error) => {
                let store = Arc::clone(&self.shared.store);
                let cache = self.shared.media.clone();
                let _ = blocking(move || Ok(cache.remove(&store, &blob_id)?)).await;
                Err(error)
            }
        }
    }

    // --- Sticker library (sticker-library: Saved sticker library,
    // client-runtime: Saved sticker store). A device-local store of saved
    // stickers; a saved sticker is an ordinary transparent `Image`, so re-sending
    // one reuses the image path with no re-encode. Never uploaded. ---

    /// Saves a fresh subject cutout to the device-local sticker library
    /// (sticker-library: Save a sticker). The core encodes the WebP-with-alpha
    /// exactly as [`Client::send_sticker_in`] does, then stores it; returns its
    /// library id (the existing one if the same sticker was already saved).
    /// Fails with [`ClientError::StickerLibraryFull`] at the cap.
    pub async fn save_sticker_cutout(
        &self,
        cutout: crate::media::RgbaCutout,
        text: Option<crate::media::TextLayer>,
    ) -> Result<i64, ClientError> {
        self.account()?;
        let encoded = blocking(move || {
            Ok(crate::media::encode::encode_cutout(&cutout, text.as_ref())
                .map_err(MediaError::from)?)
        })
        .await?;
        self.save_encoded_sticker(encoded).await
    }

    /// Saves the frames of a clip to the sticker library, encoded as
    /// [`Client::send_video_sticker_in`] does. Returns its library id.
    pub async fn save_video_sticker(
        &self,
        frames: crate::media::RgbaFrames,
        text: Option<crate::media::TextLayer>,
        sound: Option<Vec<u8>>,
    ) -> Result<i64, ClientError> {
        self.account()?;
        let encoded = encode_frames(frames, text, sound).await?;
        self.save_encoded_sticker(encoded).await
    }

    /// Saves an image imported from the phone (JPEG, PNG, GIF or WebP file bytes)
    /// to the sticker library (sticker-library: Import or export a sticker). The
    /// core encodes it within the limits of a sticker; it is not run through the
    /// cutout, so a picture without transparency gets round corners (photo-sticker:
    /// Sticker limits). Returns its library id.
    pub async fn save_sticker_imported(&self, picked: &[u8]) -> Result<i64, ClientError> {
        self.account()?;
        let picked = picked.to_vec();
        let encoded = blocking(move || {
            Ok(crate::media::sticker::encode_import(&picked).map_err(MediaError::from)?)
        })
        .await?;
        self.save_encoded_sticker(encoded).await
    }

    /// Saves a copy of the received image message `id` to the sticker library
    /// (sticker-library: Save a sticker). The already-downloaded WebP is copied
    /// into the library, made smaller when it is over the limits of a sticker, so the saved sticker survives the message's expiry or
    /// deletion (The library stays on the device). Returns its library id.
    pub async fn save_sticker_from_message(&self, id: MessageId) -> Result<i64, ClientError> {
        use crate::messaging::Decoded;
        self.account()?;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Image(image) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        let webp = self.download_image(id).await?;
        let picture = crate::media::EncodedImage {
            webp,
            width: image.width,
            height: image.height,
            thumbhash: image.thumbhash,
        };
        let encoded = blocking(move || {
            Ok(crate::media::sticker::within_limits(picture).map_err(MediaError::from)?)
        })
        .await?;
        self.save_encoded_sticker(encoded).await
    }

    /// The saved stickers, most-recent first (sticker-library: Saved sticker
    /// library).
    pub async fn list_saved_stickers(
        &self,
    ) -> Result<Vec<crate::store::SavedSticker>, ClientError> {
        self.account()?;
        let store = Arc::clone(&self.shared.store);
        blocking(move || Ok(store.sticker_list()?)).await
    }

    /// The encoded transparent WebP of saved sticker `id`, for display or for
    /// export through the OS (sticker-library: Import or export a sticker). Fails
    /// with [`ClientError::NoSuchSticker`] if it is not in the library.
    pub async fn saved_sticker_webp(&self, id: i64) -> Result<Vec<u8>, ClientError> {
        self.account()?;
        let store = Arc::clone(&self.shared.store);
        let bytes = blocking(move || Ok(store.sticker_bytes(id)?)).await?;
        Ok(bytes.ok_or(ClientError::NoSuchSticker)?.webp)
    }

    /// Removes saved sticker `id` from the library (sticker-library: Manage your
    /// stickers). Messages already sent are untouched.
    pub async fn delete_saved_sticker(&self, id: i64) -> Result<(), ClientError> {
        self.account()?;
        let store = Arc::clone(&self.shared.store);
        blocking(move || Ok(store.sticker_delete(id).map(|_| ())?)).await
    }

    /// Reorders the library to `ids`, front first (sticker-library: Manage your
    /// stickers). The app passes the full current order.
    pub async fn reorder_saved_stickers(&self, ids: Vec<i64>) -> Result<(), ClientError> {
        self.account()?;
        let store = Arc::clone(&self.shared.store);
        blocking(move || Ok(store.sticker_reorder(&ids)?)).await
    }

    /// Sends saved sticker `id` to the main group: [`Client::send_saved_sticker_in`].
    pub async fn send_saved_sticker(&self, id: i64) -> Result<MessageId, ClientError> {
        self.send_saved_sticker_in(ChatId::MAIN, id).await
    }

    /// Sends saved sticker `id` into chat `chat` as an ordinary `Image`, reusing
    /// its already-encoded bytes with **no re-cutout and no re-encode**
    /// (sticker-library: A saved sticker is still an ordinary image): the stored
    /// WebP goes straight into the unchanged blob upload-then-`APPLICATION` send
    /// order, cache, ack-delete, expiry and resend. Queued at once like any
    /// image. Fails with [`ClientError::NoSuchSticker`] if it is not saved.
    pub async fn send_saved_sticker_in(
        &self,
        chat: ChatId,
        id: i64,
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        let store = Arc::clone(&self.shared.store);
        let bytes = blocking(move || Ok(store.sticker_bytes(id)?))
            .await?
            .ok_or(ClientError::NoSuchSticker)?;
        let encoded = crate::media::EncodedImage {
            webp: bytes.webp,
            width: bytes.width,
            height: bytes.height,
            thumbhash: bytes.thumbhash,
        };
        self.queue_encoded(chat, encoded, None, &[], None).await
    }

    /// Hashes an encoded sticker and stores it in the device-local library,
    /// deduplicated and bounded by the cap (sticker-library: Saved sticker
    /// library). Returns the library id (existing on a duplicate).
    async fn save_encoded_sticker(
        &self,
        sticker: crate::media::EncodedImage,
    ) -> Result<i64, ClientError> {
        use sha2::{Digest, Sha256};
        let crate::media::EncodedImage {
            webp,
            width,
            height,
            thumbhash,
        } = sticker;
        let content_hash = Sha256::digest(&webp).to_vec();
        let store = Arc::clone(&self.shared.store);
        let now = self.now();
        let outcome = blocking(move || {
            Ok(store.sticker_save(&webp, width, height, &thumbhash, &content_hash, now)?)
        })
        .await?;
        match outcome {
            crate::store::StickerSaveOutcome::Saved(id)
            | crate::store::StickerSaveOutcome::Duplicate(id) => Ok(id),
            crate::store::StickerSaveOutcome::Full => Err(ClientError::StickerLibraryFull),
        }
    }

    // --- Voice messages (message-content: Audio messages; audio-messages:
    // Recording and encoding; the blob send order, download, cache and expiry
    // are the image ones) ---

    /// Sends a recorded voice message to the main group: [`Client::send_audio_in`].
    pub async fn send_audio(
        &self,
        wav: &[u8],
        reply_to: Option<MessageId>,
    ) -> Result<MessageId, ClientError> {
        self.send_audio_in(ChatId::MAIN, wav, reply_to).await
    }

    /// Sends a voice message to chat `chat`. `wav` is the file the recorder wrote
    /// (16-bit PCM, mono or stereo): the core turns it into OGG/Opus mono at the
    /// voice bitrate, refuses one longer than two minutes, computes the waveform
    /// and keeps the clip in its media cache.
    ///
    /// The message is stored and queued at once, like an image, connected or
    /// not; the outbox uploads the blob and then sends it (client-runtime: Blob
    /// crypto and send order). It shows as sending until then.
    pub async fn send_audio_in(
        &self,
        chat: ChatId,
        wav: &[u8],
        reply_to: Option<MessageId>,
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        // Resolve the answered message before the slow encode, so a bad
        // reply-to fails fast and stores nothing (message-content: Voice replies).
        let reply = reply_to.map(|id| self.reply_ref(id)).transpose()?;
        let wav = wav.to_vec();
        let encoded =
            blocking(move || Ok(crate::media::audio::encode(&wav).map_err(MediaError::from)?))
                .await?;
        self.queue_encoded_audio(chat, encoded, reply).await
    }

    /// Resends the clip of the own voice message `id` as a new message with a
    /// fresh blob, key and `msg_id`, from the clip this device kept (client-runtime:
    /// Expired media). Fails with [`ClientError::MediaNotOnDevice`] when the clip
    /// is no longer cached.
    pub async fn resend_audio(&self, id: MessageId) -> Result<MessageId, ClientError> {
        use crate::messaging::Decoded;
        self.account()?;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Audio(audio) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if !stored.outgoing {
            return Err(ClientError::NoSuchMessage);
        }
        let chat = ChatId(stored.chat);
        self.check_can_queue(chat)?;
        let path = self
            .cached_audio_path(&audio.blob_id)
            .await?
            .ok_or(ClientError::MediaNotOnDevice)?;
        let reply = audio.reply.clone();
        let ogg = blocking(move || Ok(std::fs::read(path).map_err(MediaError::from)?)).await?;
        let encoded = crate::media::EncodedAudio {
            ogg,
            duration_ms: audio.duration_ms,
            waveform: audio.waveform,
        };
        // Drop the old failed message so its bubble does not linger beside the
        // resend (it was never accepted; local only). A sending/accepted one is
        // left untouched.
        if self.shared.store.delete_failed_own(id)? {
            self.wipe_media_of(&stored.content)?;
        }
        // A resent voice message keeps what the original answered, if anything.
        self.queue_encoded_audio(chat, encoded, reply).await
    }

    /// Caches `audio`, then stores its message as waiting for its blob and wakes
    /// the outbox, which uploads the blob and sends the message.
    async fn queue_encoded_audio(
        &self,
        chat: ChatId,
        audio: crate::media::EncodedAudio,
        reply: Option<crate::messaging::ReplyTo>,
    ) -> Result<MessageId, ClientError> {
        let (blob_id, blob_key) = crate::media::crypto::fresh().map_err(MediaError::from)?;
        let (blob_size, media_size) =
            blob_sizes(audio.ogg.len(), protocol::blob_store::MAX_BLOB_BYTES as u64);
        let content = crate::messaging::AudioContent {
            blob_id,
            blob_key,
            blob_size,
            media_size,
            duration_ms: audio.duration_ms,
            waveform: audio.waveform,
            reply,
        };
        let encoded = crate::messaging::encode_audio(&content, self.now()).map_err(too_long)?;
        // The sender cannot decrypt its own message, so it keeps the clip; the
        // outbox encrypts and uploads it from here.
        self.cache_blob(crate::media::MediaKind::Audio, &blob_id, audio.ogg, true)
            .await?;
        match self.queue_content_with(chat.0, &encoded, true) {
            Ok(id) => Ok(id),
            Err(error) => {
                let store = Arc::clone(&self.shared.store);
                let cache = self.shared.media.clone();
                let _ = blocking(move || Ok(cache.remove(&store, &blob_id)?)).await;
                Err(error)
            }
        }
    }

    // --- Video messages (message-content: Video messages; video-messages:
    // Video normalization in a native plugin). The core does the blob crypto
    // only; the already-normalized H.264/MP4 arrives from the app's native
    // plugin. The blob send order, download, cache, ack-delete, expiry and
    // resend are the image/audio ones. ---

    /// The advertised maximum blob size to enforce a video against
    /// (video-messages: Config-driven limit): what the server last advertised, or
    /// the protocol default before the first connect.
    fn max_video_blob_bytes(&self) -> u64 {
        let advertised = self
            .shared
            .max_video_blob_bytes
            .load(std::sync::atomic::Ordering::Relaxed);
        if advertised == 0 {
            protocol::video::DEFAULT_MAX_VIDEO_BYTES as u64
        } else {
            advertised
        }
    }

    /// The largest box-grid side a game may use as `(rows, cols)`: what the server
    /// last advertised in `ServerInfo.Limits`, or [`protocol::games::MAX_BOX_SIDE`]
    /// on each axis the server has not advertised yet (la-pipopipette: Board-size
    /// and player-count bounds).
    pub fn max_game_box_sides(&self) -> (u32, u32) {
        let advertised = |value: u32| {
            if value == 0 {
                protocol::games::MAX_BOX_SIDE
            } else {
                value
            }
        };
        (
            advertised(
                self.shared
                    .max_game_box_rows
                    .load(std::sync::atomic::Ordering::Relaxed),
            ),
            advertised(
                self.shared
                    .max_game_box_cols
                    .load(std::sync::atomic::Ordering::Relaxed),
            ),
        )
    }

    /// Sends a normalized video to the main group: [`Client::send_video_in`].
    #[allow(clippy::too_many_arguments)]
    pub async fn send_video(
        &self,
        mp4: &[u8],
        duration_ms: u32,
        width: u32,
        height: u32,
        first_frame_rgba: &[u8],
        frame_width: u32,
        frame_height: u32,
        caption: Option<&str>,
        mentions: &[crate::Mention],
    ) -> Result<MessageId, ClientError> {
        self.send_video_in(
            ChatId::MAIN,
            mp4,
            duration_ms,
            width,
            height,
            first_frame_rgba,
            frame_width,
            frame_height,
            caption,
            mentions,
        )
        .await
    }

    /// Sends a video to chat `chat`. `mp4` is the already-normalized clip the
    /// native plugin produced (H.264/MP4 + AAC at the 480p/~1 Mbps target, trimmed
    /// to ≤ 30 s); the core does not transcode (video-messages: Video
    /// normalization in a native plugin). `first_frame_rgba` is the clip's first
    /// frame as RGBA (`frame_width` x `frame_height`), from which the core
    /// computes the body's ThumbHash — pass an empty slice to send no blur.
    ///
    /// The core refuses a clip longer than 30 s ([`ClientError::VideoTooLong`]),
    /// one whose encrypted blob would exceed the server's advertised maximum blob
    /// size ([`ClientError::VideoTooLarge`]), and bytes that are not an MP4
    /// ([`ClientError::NotAVideo`]). Otherwise it encrypts the clip under a fresh
    /// key, keeps it in its media cache, and queues the message; the outbox
    /// uploads the blob and only then sends it (client-runtime: Blob crypto and
    /// send order), so a receiver never sees a video whose blob is missing. It
    /// shows as sending until then. Video is allowed in the lobby, named groups
    /// and DMs, like an image.
    #[allow(clippy::too_many_arguments)]
    pub async fn send_video_in(
        &self,
        chat: ChatId,
        mp4: &[u8],
        duration_ms: u32,
        width: u32,
        height: u32,
        first_frame_rgba: &[u8],
        frame_width: u32,
        frame_height: u32,
        caption: Option<&str>,
        mentions: &[crate::Mention],
    ) -> Result<MessageId, ClientError> {
        self.account()?;
        self.check_can_queue(chat)?;
        if duration_ms == 0 || duration_ms > protocol::video::MAX_VIDEO_DURATION_MS {
            return Err(ClientError::VideoTooLong);
        }
        if width == 0 || height == 0 || !crate::media::video::looks_like_mp4(mp4) {
            return Err(ClientError::NotAVideo);
        }
        if protocol::video::blob_size(mp4.len()) > self.max_video_blob_bytes() {
            return Err(ClientError::VideoTooLarge);
        }
        let thumbhash =
            crate::media::video::first_frame_thumbhash(first_frame_rgba, frame_width, frame_height)
                .unwrap_or_default();
        self.queue_encoded_video(
            chat,
            mp4.to_vec(),
            duration_ms,
            width,
            height,
            thumbhash,
            caption,
            mentions,
        )
        .await
    }

    /// Resends the clip of the own video message `id` as a new message with a
    /// fresh blob, key and `msg_id`, from the clip this device kept
    /// (client-runtime: Expired media). Fails with
    /// [`ClientError::MediaNotOnDevice`] when the clip is no longer cached.
    pub async fn resend_video(&self, id: MessageId) -> Result<MessageId, ClientError> {
        use crate::messaging::Decoded;
        self.account()?;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Video(video) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if !stored.outgoing {
            return Err(ClientError::NoSuchMessage);
        }
        let chat = ChatId(stored.chat);
        self.check_can_queue(chat)?;
        self.check_video_fits(&video)?;
        let path = self
            .cached_video_path(&video.blob_id)
            .await?
            .ok_or(ClientError::MediaNotOnDevice)?;
        let mp4 = blocking(move || Ok(std::fs::read(path).map_err(MediaError::from)?)).await?;
        // The resend keeps the original's ThumbHash, dimensions and caption.
        self.queue_encoded_video(
            chat,
            mp4,
            video.duration_ms,
            video.width,
            video.height,
            video.thumbhash,
            video.caption.as_deref(),
            &video.mentions,
        )
        .await
    }

    /// Refuses a stored clip the server would reject if it were sent again: the
    /// advertised cap may have dropped since. A padded clip is judged by its
    /// media: sending pads it to a bucket under the cap in force.
    fn check_video_fits(&self, video: &crate::messaging::VideoContent) -> Result<(), ClientError> {
        let unpadded = match video.media_size {
            0 => video.blob_size,
            media => media.saturating_add(protocol::message_padding::BLOB_OVERHEAD),
        };
        if unpadded > self.max_video_blob_bytes() {
            return Err(ClientError::VideoTooLarge);
        }
        Ok(())
    }

    /// Caches `mp4`, then stores its message as waiting for its blob and wakes the
    /// outbox, which uploads the blob and sends the message.
    #[allow(clippy::too_many_arguments)]
    async fn queue_encoded_video(
        &self,
        chat: ChatId,
        mp4: Vec<u8>,
        duration_ms: u32,
        width: u32,
        height: u32,
        thumbhash: Vec<u8>,
        caption: Option<&str>,
        mentions: &[crate::Mention],
    ) -> Result<MessageId, ClientError> {
        let (blob_id, blob_key) = crate::media::crypto::fresh().map_err(MediaError::from)?;
        let (blob_size, media_size) = blob_sizes(mp4.len(), self.max_video_blob_bytes());
        let content = crate::messaging::VideoContent {
            blob_id,
            blob_key,
            blob_size,
            media_size,
            duration_ms,
            width,
            height,
            thumbhash,
            caption: caption.map(str::to_owned),
            mentions: mentions.to_vec(),
        };
        let encoded = crate::messaging::encode_video(&content, self.now()).map_err(too_long)?;
        // The sender cannot decrypt its own message, so it keeps the clip; the
        // outbox encrypts and uploads it from here.
        self.cache_blob(crate::media::MediaKind::Video, &blob_id, mp4, true)
            .await?;
        match self.queue_content_with(chat.0, &encoded, true) {
            Ok(id) => Ok(id),
            Err(error) => {
                let store = Arc::clone(&self.shared.store);
                let cache = self.shared.media.clone();
                let _ = blocking(move || Ok(cache.remove(&store, &blob_id)?)).await;
                Err(error)
            }
        }
    }

    /// The clip of video message `id` as the path of an MP4 file in this device's
    /// media cache, for a player to open: from the cache if it is there, else
    /// downloaded, decrypted and cached, and the blob acked so the server can
    /// delete it once everyone has it. The file stays in the core's media
    /// directory; Dart never copies it. Fails with [`ClientError::MediaExpired`]
    /// when the server no longer has it, and with [`ClientError::Offline`] when it
    /// must download and is not connected.
    pub async fn download_video(&self, id: MessageId) -> Result<std::path::PathBuf, ClientError> {
        use crate::messaging::Decoded;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Video(video) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if let Some(path) = self.cached_video_path(&video.blob_id).await? {
            return Ok(path);
        }
        if self.shared.store.is_media_expired(&video.blob_id)? {
            return Err(ClientError::MediaExpired);
        }
        let blob = self.fetch_blob(ChatId(stored.chat), &video.blob_id).await?;
        let (key, blob_id, media_size) = (video.blob_key, video.blob_id, video.media_size);
        let mp4 = blocking(move || {
            let mp4 = crate::media::crypto::decrypt_media(&key, &blob_id, &blob, media_size)
                .map_err(MediaError::from)?;
            // Only a clip the core recognizes as MP4 is cached and played.
            if !crate::media::video::looks_like_mp4(&mp4) {
                return Err(ClientError::NotAVideo);
            }
            Ok(mp4)
        })
        .await?;
        self.keep_downloaded(crate::media::MediaKind::Video, id, &blob_id, mp4)
            .await?;
        self.ack_blob(ChatId(stored.chat), &blob_id).await;
        self.cached_video_path(&blob_id)
            .await?
            .ok_or(ClientError::MediaNotOnDevice)
    }

    /// The path of video message `id`'s clip if this device has it cached; never
    /// touches the network.
    pub async fn cached_video(
        &self,
        id: MessageId,
    ) -> Result<Option<std::path::PathBuf>, ClientError> {
        use crate::messaging::Decoded;
        let Some(stored) = self.shared.store.message(id)? else {
            return Ok(None);
        };
        let Decoded::Video(video) = crate::messaging::decode(&stored.content).body else {
            return Ok(None);
        };
        self.cached_video_path(&video.blob_id).await
    }

    async fn cached_video_path(
        &self,
        blob_id: &crate::media::BlobId,
    ) -> Result<Option<std::path::PathBuf>, ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(move || Ok(cache.get_path(&store, &blob_id, now)?)).await
    }

    /// The clip of voice message `id` as the path of an OGG/Opus file in this
    /// device's media cache, for a player to open: from the cache if it is there,
    /// else downloaded, decrypted and cached, and the blob acked so the server can
    /// delete it once everyone has it. The file stays in the core's media
    /// directory; Dart never copies it. Fails with [`ClientError::MediaExpired`]
    /// when the server no longer has it, and with [`ClientError::Offline`] when it
    /// must download and is not connected.
    pub async fn download_audio(&self, id: MessageId) -> Result<std::path::PathBuf, ClientError> {
        use crate::messaging::Decoded;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Audio(audio) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if let Some(path) = self.cached_audio_path(&audio.blob_id).await? {
            return Ok(path);
        }
        if self.shared.store.is_media_expired(&audio.blob_id)? {
            return Err(ClientError::MediaExpired);
        }
        let blob = self.fetch_blob(ChatId(stored.chat), &audio.blob_id).await?;
        let (key, blob_id, media_size) = (audio.blob_key, audio.blob_id, audio.media_size);
        let ogg = blocking(move || {
            let ogg = crate::media::crypto::decrypt_media(&key, &blob_id, &blob, media_size)
                .map_err(MediaError::from)?;
            // Only a clip the core can read is cached and played.
            if !crate::media::audio::is_ogg_opus(&ogg) {
                return Err(MediaError::Audio(crate::media::AudioError::Unsupported).into());
            }
            Ok(ogg)
        })
        .await?;
        self.keep_downloaded(crate::media::MediaKind::Audio, id, &blob_id, ogg)
            .await?;
        self.ack_blob(ChatId(stored.chat), &blob_id).await;
        self.cached_audio_path(&blob_id)
            .await?
            .ok_or(ClientError::MediaNotOnDevice)
    }

    /// The path of voice message `id`'s clip if this device has it cached; never
    /// touches the network.
    pub async fn cached_audio(
        &self,
        id: MessageId,
    ) -> Result<Option<std::path::PathBuf>, ClientError> {
        use crate::messaging::Decoded;
        let Some(stored) = self.shared.store.message(id)? else {
            return Ok(None);
        };
        let Decoded::Audio(audio) = crate::messaging::decode(&stored.content).body else {
            return Ok(None);
        };
        self.cached_audio_path(&audio.blob_id).await
    }

    async fn cached_audio_path(
        &self,
        blob_id: &crate::media::BlobId,
    ) -> Result<Option<std::path::PathBuf>, ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(move || Ok(cache.get_path(&store, &blob_id, now)?)).await
    }

    async fn cache_blob(
        &self,
        kind: crate::media::MediaKind,
        blob_id: &crate::media::BlobId,
        bytes: Vec<u8>,
        own: bool,
    ) -> Result<(), ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(move || Ok(cache.put_as(&store, kind, &blob_id, &bytes, own, now)?)).await
    }

    /// Caches what was just downloaded for message `id`. Fails with
    /// [`ClientError::NoSuchMessage`], and keeps nothing, when the message was
    /// deleted meanwhile.
    async fn keep_downloaded(
        &self,
        kind: crate::media::MediaKind,
        id: MessageId,
        blob_id: &crate::media::BlobId,
        bytes: Vec<u8>,
    ) -> Result<(), ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(
            move || match cache.put_downloaded(&store, kind, id, &blob_id, &bytes, now)? {
                true => Ok(()),
                false => Err(ClientError::NoSuchMessage),
            },
        )
        .await
    }

    /// Forgets the plain copy of the media in `content`, whose message is gone
    /// from this device (client-runtime: Deleted media is wiped from the cache).
    fn wipe_media_of(&self, content: &[u8]) -> Result<(), ClientError> {
        let blob_id = crate::messaging::blob_of(content)
            .and_then(|id| crate::media::BlobId::try_from(id.as_slice()).ok());
        if let Some(blob_id) = blob_id {
            self.shared.media.remove(&self.shared.store, &blob_id)?;
        }
        Ok(())
    }

    /// Whether chat `chat` takes a message now, as text does: the main group
    /// exists, or the DM exists and is open. (An image waits in the outbox
    /// until its chat can send, like any message.)
    fn check_can_queue(&self, chat: ChatId) -> Result<(), ClientError> {
        if chat.is_main() {
            if self.shared.store.group()?.is_none() {
                return Err(ClientError::NoGroup);
            }
            return Ok(());
        }
        let dm = self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .ok_or(ClientError::NoSuchChat)?;
        if dm.closed_at.is_some() {
            return Err(ClientError::ChatClosed);
        }
        Ok(())
    }

    /// The picture of image message `id`, opened: from this device's media
    /// cache if it is there, else downloaded, decrypted and cached, and the
    /// blob acked so the server can delete it once everyone has it. Returns the
    /// WebP bytes. Fails with [`ClientError::MediaExpired`] when the server no
    /// longer has it, and with [`ClientError::Offline`] when it must download
    /// and is not connected.
    pub async fn download_image(&self, id: MessageId) -> Result<Vec<u8>, ClientError> {
        use crate::messaging::Decoded;
        let stored = self
            .shared
            .store
            .message(id)?
            .ok_or(ClientError::NoSuchMessage)?;
        let Decoded::Image(image) = crate::messaging::decode(&stored.content).body else {
            return Err(ClientError::NoSuchMessage);
        };
        if let Some(webp) = self.cached_webp(&image.blob_id).await? {
            return Ok(webp);
        }
        if self.shared.store.is_media_expired(&image.blob_id)? {
            return Err(ClientError::MediaExpired);
        }
        let blob = self.fetch_blob(ChatId(stored.chat), &image.blob_id).await?;
        let (key, blob_id, media_size) = (image.blob_key, image.blob_id, image.media_size);
        let webp = blocking(move || {
            let webp = crate::media::crypto::decrypt_media(&key, &blob_id, &blob, media_size)
                .map_err(MediaError::from)?;
            // Only a picture the core can read is cached and shown.
            crate::media::encode::webp_size(&webp)
                .ok_or(MediaError::Image(crate::media::ImageError::Unsupported))?;
            Ok(webp)
        })
        .await?;
        self.keep_downloaded(crate::media::MediaKind::Image, id, &blob_id, webp.clone())
            .await?;
        self.ack_blob(ChatId(stored.chat), &blob_id).await;
        Ok(webp)
    }

    /// Downloads the ciphertext of blob `blob_id` in chat `chat`. A blob the
    /// server no longer has is remembered as expired and fails with
    /// [`ClientError::MediaExpired`] (client-runtime: Expired media).
    async fn fetch_blob(
        &self,
        chat: ChatId,
        blob_id: &crate::media::BlobId,
    ) -> Result<Vec<u8>, ClientError> {
        let group_id = self.group_id_of(chat)?;
        let session = self.session()?;
        let downloaded = session
            .conn()
            .blobs()
            .download_blob(session.request(pb::DownloadBlobRequest {
                group_id,
                blob_id: blob_id.to_vec(),
            })?)
            .await;
        match downloaded {
            Ok(response) => Ok(response.into_inner().ciphertext),
            Err(status) if status.code() == tonic::Code::NotFound => {
                self.shared.store.mark_media_expired(blob_id, self.now())?;
                Err(ClientError::MediaExpired)
            }
            Err(status) => Err(NetError::from(status).into()),
        }
    }

    /// Acks a downloaded blob so the server can delete it once everyone has it.
    /// Best effort: if the ack is lost the blob simply lives its 30 days.
    async fn ack_blob(&self, chat: ChatId, blob_id: &crate::media::BlobId) {
        let acked = async {
            let group_id = self.group_id_of(chat)?;
            let session = self.session()?;
            session
                .conn()
                .blobs()
                .ack_blob(session.request(pb::AckBlobRequest {
                    group_id,
                    blob_id: blob_id.to_vec(),
                })?)
                .await
                .map_err(|status| ClientError::from(NetError::from(status)))
        }
        .await;
        if let Err(error) = acked {
            tracing::warn!(%error, "could not ack a downloaded blob");
        }
    }

    /// The picture of image message `id` if this device has it cached; never
    /// touches the network.
    pub async fn cached_image(&self, id: MessageId) -> Result<Option<Vec<u8>>, ClientError> {
        use crate::messaging::Decoded;
        let Some(stored) = self.shared.store.message(id)? else {
            return Ok(None);
        };
        let Decoded::Image(image) = crate::messaging::decode(&stored.content).body else {
            return Ok(None);
        };
        self.cached_webp(&image.blob_id).await
    }

    /// The sound of video sticker message `id` as the path of an OGG/Opus file, for a
    /// player to open; `None` when the picture is not on this device or carries no
    /// sound (video-sticker: Sound in a video sticker). The file is in the media cache
    /// and is removed with the picture.
    pub async fn sticker_sound(
        &self,
        id: MessageId,
    ) -> Result<Option<std::path::PathBuf>, ClientError> {
        use crate::messaging::Decoded;
        let Some(stored) = self.shared.store.message(id)? else {
            return Ok(None);
        };
        let Decoded::Image(image) = crate::messaging::decode(&stored.content).body else {
            return Ok(None);
        };
        let Some(webp) = self.cached_webp(&image.blob_id).await? else {
            return Ok(None);
        };
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        blocking(move || {
            Ok(match crate::media::sticker::sound_of(&webp) {
                Some(sound) => cache.put_sound(&store, &image.blob_id, sound)?,
                None => None,
            })
        })
        .await
    }

    async fn cached_webp(
        &self,
        blob_id: &crate::media::BlobId,
    ) -> Result<Option<Vec<u8>>, ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(move || Ok(cache.get(&store, &blob_id, now)?)).await
    }

    async fn cache_webp(
        &self,
        blob_id: &crate::media::BlobId,
        webp: Vec<u8>,
        own: bool,
    ) -> Result<(), ClientError> {
        let store = Arc::clone(&self.shared.store);
        let cache = self.shared.media.clone();
        let (blob_id, now) = (*blob_id, self.now());
        blocking(move || Ok(cache.put(&store, &blob_id, &webp, own, now)?)).await
    }

    /// The group id of chat `chat`, whether or not it can send now.
    fn group_id_of(&self, chat: ChatId) -> Result<Vec<u8>, ClientError> {
        if chat.is_main() {
            return Ok(self
                .shared
                .store
                .group()?
                .ok_or(ClientError::NoGroup)?
                .group_id);
        }
        Ok(self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .ok_or(ClientError::NoSuchChat)?
            .group_id)
    }

    /// [`Client::history`] of chat `chat` (change `dms`).
    pub fn history_in(&self, chat: ChatId, limit: usize) -> Result<Vec<Message>, ClientError> {
        self.shared
            .store
            .snapshot_read(|| self.history_in_now(chat, limit))
    }

    fn history_in_now(&self, chat: ChatId, limit: usize) -> Result<Vec<Message>, ClientError> {
        let own = self.own_user()?;
        let blocked = self.blocked_set()?;
        let store = &self.shared.store;
        let reactions = store.reactions_in(chat.0)?;
        let mut species = HashMap::new();
        let mut out = Vec::new();
        for stored in store.history_in(chat.0, limit)? {
            let Some(mut message) = crate::messaging::to_message(store, &stored, &own) else {
                continue;
            };
            if is_blocked_in(&blocked, &message) {
                continue;
            }
            if let Some(rows) = reactions.get(&(stored.sender_device, stored.msg_id))
                && can_be_reacted_to(&message.body)
            {
                message.reactions = self.shown_reactions(rows, &own, &blocked, &mut species)?;
            }
            out.push(message);
        }
        Ok(out)
    }

    /// The reactions `rows` as the UI shows them (pet-reactions: The reactor's
    /// own pet; Blocked users' reactions are hidden). A pose this version does
    /// not know is left out. `species` remembers each reactor's.
    fn shown_reactions(
        &self,
        rows: &[crate::store::ReactionRow],
        own: &UserId,
        blocked: &std::collections::HashSet<String>,
        species: &mut HashMap<String, Option<crate::pet::PetSpecies>>,
    ) -> Result<Vec<Reaction>, ClientError> {
        let mut out = Vec::new();
        for row in rows {
            let (Some(user), Some(pose)) = (
                UserId::parse(&row.user),
                crate::pet::ReactionPose::from_wire(row.pose),
            ) else {
                continue;
            };
            let is_own = user == *own;
            if !is_own && blocked.contains(&row.user) {
                continue;
            }
            let species = match species.get(&row.user) {
                Some(known) => *known,
                None => {
                    let profile = self.shared.store.profile(&row.user)?;
                    let found = profile.and_then(|p| p.pet).map(|pet| pet.species);
                    species.insert(row.user.clone(), found);
                    found
                }
            };
            out.push(Reaction {
                user,
                own: is_own,
                pose,
                species,
            });
        }
        Ok(out)
    }

    /// This device's block list as a set of `UserId` strings, for filtering a
    /// batch of messages or chats (moderation: A blocked user is hidden).
    fn blocked_set(&self) -> Result<std::collections::HashSet<String>, ClientError> {
        Ok(self.shared.store.blocked_users()?.into_iter().collect())
    }

    /// Marks the mention in message `id` seen; `false` if it had none
    /// unseen (client-runtime: Unseen mentions).
    pub fn mark_mention_seen(&self, id: MessageId) -> Result<bool, ClientError> {
        Ok(self.shared.store.mark_mention_seen(id)?)
    }

    /// Sets this user's display name and "about" text for every member
    /// (message-content: User-owned profiles); `None` clears one. Members
    /// apply it to this user only.
    pub fn set_profile(
        &self,
        display_name: Option<&str>,
        about: Option<&str>,
    ) -> Result<MessageId, ClientError> {
        // message-content: Pet identity merges, never replaces: a display-name
        // edit still carries the user's current pet.
        let own = self.own_user()?.to_string();
        let stored = self.shared.store.profile(&own)?.unwrap_or_default();
        let profile = ProfileRow {
            display_name: display_name.map(str::to_owned),
            about: about.map(str::to_owned),
            pet: stored.pet,
            pet_coarse: stored.pet_coarse,
            pet_share: stored.pet_share,
            games_off: stored.games_off,
            games_off_at: stored.games_off_at,
            vyrds_on: stored.vyrds_on,
            vyrds_on_at: stored.vyrds_on_at,
            pipopipette_off: stored.pipopipette_off,
            pipopipette_off_at: stored.pipopipette_off_at,
        };
        let now = self.now();
        let content = crate::messaging::encode_profile(&profile, now).map_err(too_long)?;
        let id = self.send_content(&content)?;
        // Stored now, like every other profile setter, so a pet or sharing
        // change made before the server accepts this one keeps the name.
        self.shared.store.set_profile(&own, &profile, now)?;
        self.emit_own_profile_changed(&own);
        Ok(id)
    }

    /// The user's pet as the UI shows it, derived from activity (activity-pet:
    /// Activity drives the pet's state). `app_active` is whether the app is in
    /// the foreground. Detects an overfeed death and records it; a change not
    /// yet sent in a `Profile` is sent once this device is in the group.
    pub fn pet_state(&self, app_active: bool) -> Result<PetState, ClientError> {
        let store = &self.shared.store;
        let now_ms = ms(self.now());
        let own = self.own_user()?.to_string();
        let Some(mut identity) = store.profile(&own)?.and_then(|p| p.pet) else {
            return Ok(PetState::None);
        };
        let mut bucket = store.pet_bucket(now_ms)?;
        if identity.is_alive() && bucket.overfeed_death_due(now_ms) {
            identity = identity.died_at(now_ms, DeathCause::Overfeeding);
            self.save_pet(&own, identity.clone(), None)?;
        }
        self.publish_pet_if_needed(&own);
        if let Some((_, cause)) = identity.died.filter(|_| !identity.is_alive()) {
            return Ok(PetState::Dead {
                species: identity.species,
                name: identity.name,
                cause,
            });
        }
        bucket = bucket.settled(now_ms);
        store.set_pet_bucket(&bucket)?;
        let idle_age = self
            .pet_active_at()?
            .map(|at| Duration::from_millis(u64::try_from(now_ms - at).unwrap_or(0)))
            .unwrap_or_default();
        let animation = derive_animation(Signals {
            idle_age,
            fullness: bucket.fullness,
            app_active,
            since_last_sent: bucket
                .last_sent_ms
                .map(|at| Duration::from_millis(u64::try_from(now_ms - at).unwrap_or(0))),
        });
        self.publish_coarse_if_changed(&own, animation.band());
        Ok(PetState::Alive {
            species: identity.species,
            name: identity.name,
            animation,
            fullness: bucket.fullness,
        })
    }

    /// When this device last saw the user active, for the pet's danger clock: now
    /// while connected, however long ago the stream opened. An absence long
    /// enough to kill the pet counts until the engine has settled it.
    fn pet_active_at(&self) -> Result<Option<i64>, ClientError> {
        let now_ms = ms(self.now());
        let last = self.shared.store.pet_last_connect()?;
        let absent = last.is_some_and(|at| idle_death_due(at, now_ms));
        Ok(if self.is_connected() && !absent {
            Some(now_ms)
        } else {
            last
        })
    }

    /// Sends the user's `Profile` with the pet's coarse band when the band
    /// changed and `PET_STATE_MIN_RESEND` has passed since the last such send
    /// (message-content: Coarse pet state travels in the profile). Tries again
    /// on the next call if this device is not in the group yet.
    fn publish_coarse_if_changed(&self, own: &str, band: PetBand) {
        let store = &self.shared.store;
        let now_ms = ms(self.now());
        let Ok(Some(mut row)) = store.profile(own) else {
            return;
        };
        // A failed read of the last send counts as never sent, as before.
        let last_sent = store.pet_coarse_sent_at().ok().flatten();
        if !crate::pet::coarse_band_due(
            row.pet_share == Some(true),
            row.pet_coarse,
            band,
            last_sent,
            now_ms,
        ) {
            return;
        }
        row.pet_coarse = Some(band);
        let Ok(content) = crate::messaging::encode_profile(&row, self.now()) else {
            return;
        };
        if self.send_content(&content).is_ok() {
            let _ = store.set_profile(own, &row, self.now());
            let _ = store.set_pet_coarse_sent_at(now_ms);
            self.emit_own_profile_changed(own);
        }
    }

    /// Picks a pet: its species and name, once, until it dies (activity-pet:
    /// Pick a pet once). Starts a fresh bucket and sends the identity in the
    /// user's `Profile`.
    pub fn pick_pet(&self, species: PetSpecies, name: &str) -> Result<(), ClientError> {
        let store = &self.shared.store;
        let now_ms = ms(self.now());
        let own = self.own_user()?.to_string();
        let name = clean_name(name).ok_or(ClientError::InvalidPetName)?;
        let stored = store.profile(&own)?.and_then(|p| p.pet);
        if stored.as_ref().is_some_and(PetIdentity::is_alive) {
            return Err(ClientError::PetAlive);
        }
        // Later than the pet it replaces, so every device takes it.
        let born = stored.as_ref().map_or(now_ms, |p| {
            let after_death = p.died.map_or(0, |(at, _)| at + 1);
            now_ms.max(p.born_at_ms + 1).max(after_death)
        });
        self.account()?;
        store.set_pet_bucket(&Bucket::new(now_ms))?;
        // The absence that killed the last pet is over.
        store.touch_pet_connect(now_ms)?;
        self.save_pet(
            &own,
            PetIdentity::born(species, name, born),
            Some(PetBand::Healthy),
        )?;
        store.set_pet_coarse_sent_at(now_ms)?;
        self.publish_pet_if_needed(&own);
        Ok(())
    }

    /// Stores `identity` as the user's pet (merged) and marks it to be sent.
    fn save_pet(
        &self,
        own: &str,
        identity: PetIdentity,
        band: Option<PetBand>,
    ) -> Result<(), ClientError> {
        let store = &self.shared.store;
        let now = self.now();
        let mut row = store.profile(own)?.unwrap_or_default();
        row.pet = Some(identity);
        row.pet_coarse = band;
        store.set_profile(own, &row, now)?;
        store.set_pet_published(false, ms(now))?;
        self.emit_own_profile_changed(own);
        Ok(())
    }

    /// Sends the user's profile with the pet if a pet change is waiting and
    /// this device is in the group; otherwise tries again on the next call.
    fn publish_pet_if_needed(&self, own: &str) {
        let store = &self.shared.store;
        if !store.pet_unpublished().unwrap_or(false) {
            return;
        }
        let Ok(Some(row)) = store.profile(own) else {
            return;
        };
        let Ok(content) = crate::messaging::encode_profile(&row, self.now()) else {
            return;
        };
        if self.send_content(&content).is_ok() {
            let _ = store.set_pet_published(true, ms(self.now()));
        }
    }

    /// Whether pet nudges are on; off until the user turns them on
    /// (app-ui: Pet nudges are opt-in).
    pub fn pet_notifications(&self) -> Result<bool, ClientError> {
        Ok(self.shared.store.pet_notifications()?)
    }

    /// Turns pet nudges on or off.
    pub fn set_pet_notifications(&self, on: bool) -> Result<(), ClientError> {
        Ok(self
            .shared
            .store
            .set_pet_notifications(on, ms(self.now()))?)
    }

    /// Tells the app this user's own profile changed (a pet or sharing change
    /// made on this device), so its lists refresh without a restart.
    fn emit_own_profile_changed(&self, own: &str) {
        let Ok(Some(row)) = self.shared.store.profile(own) else {
            return;
        };
        self.shared.events.emit(Event::ProfileChanged {
            user: self.own_user().unwrap_or_else(|_| UserId::new("", "")),
            display_name: row.display_name,
            about: row.about,
        });
    }

    /// Whether other members may see this user's pet's mood; off until the user
    /// turns it on (app-ui: Pet sharing is opt-in).
    pub fn pet_sharing(&self) -> Result<bool, ClientError> {
        let own = self.own_user()?.to_string();
        Ok(self
            .shared
            .store
            .profile(&own)?
            .and_then(|p| p.pet_share)
            .unwrap_or(false))
    }

    /// Turns pet sharing on or off and tells every member at once (message-content:
    /// Pet sharing is opt-in). Turning it on sends the current band without
    /// waiting out `PET_STATE_MIN_RESEND`; turning it off withdraws it.
    pub fn set_pet_sharing(&self, on: bool) -> Result<(), ClientError> {
        let store = &self.shared.store;
        let now = self.now();
        let own = self.own_user()?.to_string();
        let mut row = store.profile(&own)?.unwrap_or_default();
        row.pet_share = Some(on);
        if !on {
            row.pet_coarse = None;
        }
        store.set_profile(&own, &row, now)?;
        store.set_pet_coarse_sent_at(0)?;
        store.set_pet_published(false, ms(now))?;
        self.publish_pet_if_needed(&own);
        if on {
            let _ = self.pet_state(true)?;
        }
        self.emit_own_profile_changed(&own);
        Ok(())
    }

    /// Whether this user turned games off (no-games: A user can turn games off).
    /// Off means on: a user who never touched the switch plays games.
    pub fn games_off(&self) -> Result<bool, ClientError> {
        let Some(own) = self.user_id()? else {
            return Ok(false);
        };
        self.user_games_off(&own)
    }

    /// Whether `user`'s latest profile says they have games off (no-games:
    /// Others' devices do not invite an opted-out member).
    pub fn user_games_off(&self, user: &UserId) -> Result<bool, ClientError> {
        Ok(self
            .shared
            .store
            .profile(&user.to_string())?
            .and_then(|p| p.games_off)
            .unwrap_or(false))
    }

    /// no-games: Each game has its own switch. This user's game settings, as
    /// their profile carries them.
    pub fn game_settings(&self) -> Result<GameSettings, ClientError> {
        let Some(own) = self.user_id()? else {
            return Ok(GameSettings::default());
        };
        self.user_game_settings(&own)
    }

    /// The game settings `user`'s latest profile carries.
    pub fn user_game_settings(&self, user: &UserId) -> Result<GameSettings, ClientError> {
        Ok(self
            .shared
            .store
            .profile(&user.to_string())?
            .map_or_else(GameSettings::default, |p| {
                GameSettings::from_profile(p.games_off, p.pipopipette_off, p.vyrds_on)
            }))
    }

    /// Whether this user plays `game`.
    pub fn plays(&self, game: GameSwitch) -> Result<bool, ClientError> {
        Ok(self.game_settings()?.plays(game))
    }

    /// Whether `user`'s latest profile says they play `game`: the player
    /// pickers offer only those who do.
    pub fn user_plays(&self, user: &UserId, game: GameSwitch) -> Result<bool, ClientError> {
        Ok(self.user_game_settings(user)?.plays(game))
    }

    /// The unfinished games this user is in, across every conversation, oldest
    /// first per chat: the ones turning games off resigns (no-games: Turning
    /// games off resigns unfinished games).
    pub fn unfinished_games(&self) -> Result<Vec<(ChatId, [u8; 16])>, ClientError> {
        let own = self.own_user()?;
        let store = &self.shared.store;
        let mut chats = vec![ChatId::MAIN];
        for dm in store.dms()? {
            if !dm.channels_group && dm.closed_at.is_none() {
                chats.push(ChatId(dm.chat));
            }
        }
        for channel in store.channels()? {
            chats.push(ChatId(channel.chat));
        }
        let mut games = Vec::new();
        for chat in chats {
            for game_id in store.games_in_chat(chat.0)? {
                if let Some(game) = store.game(chat.0, &game_id)?
                    && crate::games::opt_out::must_resign(&own, &game)
                    && !store
                        .game_exit(chat.0, &game_id)?
                        .is_some_and(|row| row.cleared.left())
                {
                    games.push((chat, game_id));
                }
            }
        }
        Ok(games)
    }

    /// The names of the open game groups this user is an admin of: while there
    /// are any, games cannot be turned off (no-games: A game-group admin cannot
    /// turn games off).
    pub fn game_groups_administered(&self) -> Result<Vec<String>, ClientError> {
        let own = self.own_user()?;
        let mut names = Vec::new();
        for dm in self.shared.store.dms()? {
            if dm.game
                && dm.joined
                && dm.closed_at.is_none()
                && self.shared.store.game_group_parent(&dm.group_id)?.is_none()
                && self.group_admins(ChatId(dm.chat))?.contains(&own)
            {
                names.push(dm.name.unwrap_or_default());
            }
        }
        Ok(names)
    }

    /// Turns every game off, or Pipopipette back on, for this user (no-games: A
    /// user can turn games off): the one switch of an app that offers
    /// Pipopipette alone. See [`Client::set_game_on`].
    pub fn set_games_off(&self, off: bool) -> Result<(), ClientError> {
        let current = self.game_settings()?;
        let next = if off {
            current
                .with(GameSwitch::Pipopipette, false)
                .with(GameSwitch::Vyrds, false)
        } else {
            current.with(GameSwitch::Pipopipette, true)
        };
        self.apply_game_settings(current, next)
    }

    /// Turns one game on or off for this user and tells every member through
    /// the lobby (no-games: Each game has its own switch). That switch changes
    /// that game only, and `games_off` is true exactly while every game is off.
    /// Turning the last game off is refused with
    /// [`ClientError::GameGroupAdmin`] while the user administers a game group.
    /// Turning Pipopipette off first resigns every game in
    /// [`Client::unfinished_games`], and turning Vyrds off every game in
    /// [`Client::unfinished_vyrds_games`], then sends the `Profile`. No
    /// unfinished game holds it up (game-exit: Turning a game off never waits).
    pub fn set_game_on(&self, game: GameSwitch, on: bool) -> Result<(), ClientError> {
        let current = self.game_settings()?;
        self.apply_game_settings(current, current.with(game, on))
    }

    fn apply_game_settings(
        &self,
        current: GameSettings,
        next: GameSettings,
    ) -> Result<(), ClientError> {
        let store = &self.shared.store;
        let own = self.own_user()?.to_string();
        if store.group()?.is_none() {
            return Err(ClientError::NoGroup);
        }
        if next.games_off && !current.games_off {
            let admin_of = self.game_groups_administered()?;
            if !admin_of.is_empty() {
                return Err(ClientError::GameGroupAdmin(admin_of));
            }
        }
        if current.plays(GameSwitch::Pipopipette) && !next.plays(GameSwitch::Pipopipette) {
            for (chat, game_id) in self.unfinished_games()? {
                self.resign_game(chat, game_id)?;
            }
        }
        // vyrds-games: Turning Vyrds off resigns unfinished games.
        if current.plays(GameSwitch::Vyrds) && !next.plays(GameSwitch::Vyrds) {
            for (chat, game_id) in self.unfinished_vyrds_games()? {
                self.exit_game(chat, game_id)?;
            }
        }
        let now = self.now();
        let mut row = store.profile(&own)?.unwrap_or_default();
        row.games_off = Some(next.games_off);
        row.games_off_at = Some(ms(now));
        row.pipopipette_off = Some(next.pipopipette_off);
        row.pipopipette_off_at = Some(ms(now));
        row.vyrds_on = Some(next.vyrds_on);
        row.vyrds_on_at = Some(ms(now));
        store.set_profile(&own, &row, now)?;
        let content = crate::messaging::encode_profile(&row, now).map_err(too_long)?;
        self.send_content(&content)?;
        self.emit_own_profile_changed(&own);
        // game-push: registrations resume when games come back on.
        self.wake_game_push();
        self.shared.events.emit(Event::ChatsChanged);
        Ok(())
    }

    /// When the pet will start reading hungry from inactivity, for the app to
    /// schedule a local nudge: two days after this device's last connect (or
    /// after now while connected, since the app is then still connecting).
    /// `None` before the first connect.
    pub fn pet_hungry_at(&self) -> Result<Option<SystemTime>, ClientError> {
        let last = self.pet_active_at()?;
        Ok(last.map(|at| {
            crate::clock::from_unix_millis(at) + protocol::activity_pet::IDLE_HUNGRY_AFTER
        }))
    }

    fn send_content(&self, content: &[u8]) -> Result<MessageId, ClientError> {
        self.account()?;
        if self.shared.store.group()?.is_none() {
            return Err(ClientError::NoGroup);
        }
        self.queue_content(crate::store::MAIN_CHAT, content)
    }

    /// Starts a La Pipopipette game in `chat` on a `box_rows`×`box_cols` board
    /// (change `la-pipopipette`). `invitees` are the other named players in turn
    /// order; this device's user is the starter and goes first. `open_seats` are
    /// seats any conversation member may claim. The board size and the total
    /// player count (starter + invitees + seats) are validated against
    /// `protocol::games`; a start out of bounds is refused. Playable in a DM, a
    /// named group, the lobby or a channel, where `invitees` must be empty
    /// (channels: Channel games have open seats only). Returns the new 16-byte
    /// game id.
    /// (la-pipopipette: Starting a game; Board-size and player-count bounds.)
    pub fn start_game(
        &self,
        chat: ChatId,
        box_rows: u32,
        box_cols: u32,
        invitees: &[UserId],
        open_seats: u32,
        move_timeout_ms: u32,
    ) -> Result<[u8; 16], ClientError> {
        use crate::games::content::{DecodedGameEvent, GameAction};
        let me = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        if !protocol::games::box_grid_in_bounds(box_rows, box_cols) {
            return Err(ClientError::InvalidGame("board size out of bounds"));
        }
        // la-pipopipette: keep each side within the server-advertised maximum,
        // falling back to the hard ceiling when the server advertised none.
        let (max_rows, max_cols) = self.max_game_box_sides();
        if box_rows > max_rows || box_cols > max_cols {
            return Err(ClientError::InvalidGame(
                "board exceeds the server's advertised maximum",
            ));
        }
        if self.shared.store.channel_by_chat(chat.0)?.is_some() {
            if !self.shared.store.flag(crate::engine::CHANNEL_GAMES_FLAG)? {
                return Err(ClientError::InvalidGame(
                    "the server does not support games in channels",
                ));
            }
            if !crate::engine::step::hidden::channel_start_allowed(invitees, &me) {
                return Err(ClientError::InvalidGame(
                    "a game in a channel has open seats only",
                ));
            }
        }
        let mut players = vec![me];
        for user in invitees {
            if !players.contains(user) {
                players.push(user.clone());
            }
        }
        let named = u32::try_from(players.len()).unwrap_or(u32::MAX);
        let total = named.saturating_add(open_seats);
        if !protocol::games::player_count_in_bounds(total) {
            return Err(ClientError::InvalidGame("player count out of bounds"));
        }
        let mut game_id = [0u8; 16];
        getrandom::fill(&mut game_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let event = DecodedGameEvent {
            game_id,
            kind: crate::games::GameKind::Pipopipette,
            action: GameAction::Start {
                box_rows,
                box_cols,
                players,
                open_seats,
                move_timeout_ms,
            },
        };
        self.queue_game(chat, &event)?;
        Ok(game_id)
    }

    /// la-pipopipette: Starting a game; hidden-game-groups: Games in a chat are
    /// played in its hidden game group. Queues the own game event `event` of
    /// `chat`: through the chat's hidden game group (creating or asking for it
    /// first), never into the chat itself, or into a game group's own log. An
    /// event of a game that started in the chat itself before hidden game
    /// groups is refused: that game is void.
    pub(crate) fn queue_game(
        &self,
        chat: ChatId,
        event: &crate::games::content::DecodedGameEvent,
    ) -> Result<MessageId, ClientError> {
        use crate::engine::step::hidden::{self as rule, Route};
        use crate::games::content::GameAction;
        let content = crate::messaging::encode_game(event, self.now()).map_err(too_long)?;
        let store = &self.shared.store;
        let channel = store.channel_by_chat(chat.0)?;
        if channel
            .as_ref()
            .is_some_and(|channel| channel.archived_at.is_some())
        {
            return Err(ClientError::ChatClosed);
        }
        let is_start = matches!(event.action, GameAction::Start { .. });
        let legacy_game = !is_start
            && !store.is_hidden_game(chat.0, &event.game_id)?
            && store.game(chat.0, &event.game_id)?.is_some();
        match rule::route(self.parent_rule_of(chat)?, legacy_game) {
            Route::InGroup => return self.queue_content(chat.0, &content),
            Route::Refused => return Err(ClientError::InvalidGame("the game was cancelled")),
            Route::HiddenGroup => {}
        }
        let game = match event.kind {
            crate::games::GameKind::Pipopipette => GameSwitch::Pipopipette,
            crate::games::GameKind::Vyrds => GameSwitch::Vyrds,
        };
        if !self.plays(game)? && !matches!(event.action, GameAction::Resign) {
            return Err(ClientError::GamesOff);
        }
        let account = self.account()?;
        // vyrds-games: A device announces its Vyrds key, before its user's
        // first Vyrds game in the game group. In a chat with no game group
        // yet the key follows the start (the engine's Vyrds pass).
        if event.kind == crate::games::GameKind::Vyrds
            && matches!(event.action, GameAction::Start { .. } | GameAction::Join)
            && let Some(game_group) = store.game_group_of_parent(&self.group_id_of(chat)?)?
            && store
                .dm_by_group(&game_group)?
                .is_some_and(|row| row.joined)
        {
            crate::vyrds::device_key::post_if_due(&self.shared, &account, &game_group, self.now())?;
        }
        let mut msg_id = [0u8; 16];
        getrandom::fill(&mut msg_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let user = UserId::new(account.username, account.server_id).to_string();
        let mut join = None;
        let id = store.transaction(|| -> Result<MessageId, StoreError> {
            let id = store.insert_outgoing_via_game_group(
                chat.0,
                &OutgoingMessage {
                    msg_id,
                    sender_user: &user,
                    sender_device: account.device_id,
                    content: &content,
                    created_at: self.now(),
                },
            )?;
            store.mark_hidden_game(chat.0, &event.game_id)?;
            // channels: Playing joins the channel.
            if matches!(event.action, GameAction::Start { .. } | GameAction::Join) {
                join = self.join_by_taking_part(chat.0)?;
            }
            Ok(id)
        })?;
        self.announce_join(join);
        if let Some(running) = self.running.lock().as_ref() {
            let parent_group_id = self.group_id_of(chat)?;
            if store.game_group_of_parent(&parent_group_id)?.is_none() {
                let _ = running
                    .commands
                    .try_send(Command::Job(Job::CreateGameGroup {
                        parent_group_id,
                        reply: None,
                    }));
            }
            let _ = running.commands.try_send(Command::Outbox);
        }
        Ok(id)
    }

    /// The hidden game group rule of `chat`, `None` for a chat that has none
    /// (the channels group's own hidden chat, a game group). A channel's games
    /// run in the channels group's one.
    fn parent_rule_of(
        &self,
        chat: ChatId,
    ) -> Result<Option<crate::engine::step::hidden::ParentRule>, ClientError> {
        use crate::engine::step::hidden::ParentRule;
        if chat.is_main() {
            return Ok(Some(ParentRule::Admin));
        }
        let Some(row) = self.shared.store.dm_by_chat(chat.0)? else {
            return Ok(None);
        };
        Ok(if row.channel.is_some() {
            Some(ParentRule::Admin)
        } else if row.channels_group || row.game {
            None
        } else if row.named {
            Some(ParentRule::Admin)
        } else {
            Some(ParentRule::Dm)
        })
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// Where `chat`'s own game events stand with its hidden game group: waiting
    /// ("Setting up game…"), failed after the setup wait ("Couldn't set up the
    /// game"), or neither.
    pub fn game_setup(&self, chat: ChatId) -> Result<GameSetup, ClientError> {
        let store = &self.shared.store;
        Ok(if store.has_unsent_via_game_group(chat.0)? {
            GameSetup::SettingUp
        } else if store.has_failed_via_game_group(chat.0)? {
            GameSetup::Failed
        } else {
            GameSetup::None
        })
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// Queues `chat`'s own game events that failed to set up again, with a
    /// fresh setup wait.
    pub fn retry_game_setup(&self, chat: ChatId) -> Result<(), ClientError> {
        if self
            .shared
            .store
            .retry_failed_via_game_group(chat.0, self.now())?
            > 0
            && let Some(running) = self.running.lock().as_ref()
        {
            let _ = running.commands.try_send(Command::Outbox);
        }
        Ok(())
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// Drops `chat`'s own game events that failed to set up or still wait to be;
    /// they were never sent. Needs no connection.
    pub fn dismiss_game_setup(&self, chat: ChatId) -> Result<(), ClientError> {
        self.shared.store.drop_unsent_via_game_group(chat.0)?;
        self.shared.events.emit(Event::ChatsChanged);
        Ok(())
    }

    /// The chat of the hidden game group `group_id`'s parent, if it is linked
    /// (hidden-game-groups: Hidden game groups never appear in any list).
    pub fn game_group_parent(&self, chat: ChatId) -> Result<Option<ChatId>, ClientError> {
        let Some(row) = self.shared.store.dm_by_chat(chat.0)? else {
            return Ok(None);
        };
        if !row.game {
            return Ok(None);
        }
        self.chat_of_group(&row.group_id)
    }

    /// game-referee: the open game groups this device is in, hidden or not, for
    /// the referee daemon, which is in no chat ([`Client::chats`] lists none of
    /// them).
    pub fn game_group_chats(&self) -> Result<Vec<ChatId>, ClientError> {
        Ok(self
            .shared
            .store
            .dms()?
            .into_iter()
            .filter(|row| row.game && row.joined && row.closed_at.is_none())
            .map(|row| ChatId(row.chat))
            .collect())
    }

    /// service-accounts: The server offers one referee to its clients. The
    /// referee `Devices.GetSelf` last named, if it is on another server (The
    /// referee lives on its own game server).
    pub fn offered_referee(&self) -> Result<Option<UserId>, ClientError> {
        let account = self.account()?;
        Ok(self
            .shared
            .store
            .offered_referee()?
            .as_deref()
            .and_then(UserId::parse)
            .filter(|referee| referee.server_id != account.server_id))
    }

    /// hidden-game-groups: Games need the server's referee. Whether the server
    /// offers games: it names a referee ([`Client::offered_referee`]). The app
    /// shows no game surface while it does not.
    pub fn games_offered(&self) -> Result<bool, ClientError> {
        Ok(self.offered_referee()?.is_some())
    }

    /// channels: Games in a channel. Whether the server offers games
    /// ([`Client::games_offered`]) and takes them in channels too.
    pub fn channel_games_offered(&self) -> Result<bool, ClientError> {
        Ok(self.games_offered()? && self.shared.store.flag(crate::engine::CHANNEL_GAMES_FLAG)?)
    }

    /// service-accounts: Clients learn the account class with the identity
    /// key. `user`'s pinned account class; one not pinned yet is a user.
    pub fn account_class(&self, user: &UserId) -> Result<AccountClass, ClientError> {
        Ok(self.shared.store.pinned_class(&user.to_string())?)
    }

    /// service-accounts: Service accounts are never listed; Only a service
    /// referee can be named referee. The referee of the game in `chat` (a chat,
    /// or a game group), shown only as "Referee": the user its game group's
    /// settings named, if that user's pinned class is `ACCOUNT_CLASS_REFEREE`
    /// and it is on another server.
    pub fn game_referee(&self, chat: ChatId) -> Result<Option<UserId>, ClientError> {
        let account = self.account()?;
        let store = &self.shared.store;
        let group_id = match self.group_id_of(chat) {
            Ok(group_id) => group_id,
            Err(ClientError::NoGroup | ClientError::NoSuchChat) => return Ok(None),
            Err(error) => return Err(error),
        };
        let game_group = match store.dm_by_group(&group_id)? {
            Some(row) if row.game => group_id,
            _ => match store.game_group_of_parent(&group_id)? {
                Some(game_group) => game_group,
                None => return Ok(None),
            },
        };
        let Some(referee) = store
            .game_push_group(&game_group)?
            .map(|row| row.referee)
            .filter(|referee| !referee.is_empty())
        else {
            return Ok(None);
        };
        let class = store.pinned_class(&referee)?;
        Ok(
            protocol::service_accounts::may_be_referee(class, &referee, &account.server_id)
                .then(|| UserId::parse(&referee))
                .flatten(),
        )
    }

    /// Joins the game `game_id` in `chat`: confirms a named invitation, or claims
    /// an open seat first-come (la-pipopipette: Joining and activation).
    pub fn join_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        self.send_game_action(chat, game_id, crate::games::content::GameAction::Join)?;
        // game-exit: a game hidden before is back once its user takes a seat.
        self.shared.store.drop_game_exit(chat.0, &game_id)?;
        Ok(())
    }

    /// Begins the game `game_id` in `chat` early (la-pipopipette: Joining and
    /// activation). Only the starter may, and only once at least two players have
    /// joined; it closes the remaining invites and open seats. Validated locally
    /// first so a disallowed begin is refused rather than sent and dropped.
    pub fn begin_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        let me = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let game = self
            .shared
            .store
            .game(chat.0, &game_id)?
            .ok_or(ClientError::InvalidGame("no such game"))?;
        if !game.can_begin(&me) {
            return Err(ClientError::InvalidGame("cannot begin the game yet"));
        }
        self.send_game_action(chat, game_id, crate::games::content::GameAction::Begin)
    }

    /// Reports that the on-turn player's move clock has expired for game
    /// `game_id` in `chat` (la-pipopipette: Optional per-move clock). Sent by a
    /// player once the deadline has passed by server accept times; every client
    /// re-validates it, so a premature report is harmless.
    pub fn claim_timeout(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        self.send_game_action(chat, game_id, crate::games::content::GameAction::Timeout)
    }

    /// Resigns the game `game_id` in `chat` (la-pipopipette: Resigning). Before a
    /// game is active this cancels it if the starter resigns. The game leaves this
    /// device's screen at once ([`Client::exit_game`]).
    pub fn resign_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        self.exit_game(chat, game_id)
    }

    pub(crate) fn send_game_action(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        action: crate::games::content::GameAction,
    ) -> Result<(), ClientError> {
        let event = crate::games::content::DecodedGameEvent {
            game_id,
            kind: crate::games::GameKind::Pipopipette,
            action,
        };
        self.queue_game(chat, &event)?;
        Ok(())
    }

    /// Plays one edge in the game `game_id` in `chat` (la-pipopipette: Making a
    /// move and capturing boxes). Enforces turn and legality on this device and
    /// refuses a knowingly illegal move, or a move while this user's previous
    /// one in the game is still sending (la-pipopipette: One move in flight per
    /// game); the sent move carries the full board
    /// snapshot after it so a late or re-added device can rebuild from it alone.
    pub fn play_move(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        edge: crate::games::Edge,
    ) -> Result<(), ClientError> {
        use crate::games::content::{DecodedGameEvent, GameAction};
        use crate::games::engine::{Event, EventKind};
        let me = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let mut game = self
            .shared
            .store
            .game(chat.0, &game_id)?
            .ok_or(ClientError::InvalidGame("no such game"))?;
        if !game.is_active() || game.is_finished() {
            return Err(ClientError::InvalidGame("game is not in progress"));
        }
        if game.player_on_turn().as_ref() != Some(&me) {
            return Err(ClientError::InvalidGame("not your turn"));
        }
        if self.shared.store.own_game_move_sending(chat.0, &game_id)? {
            return Err(ClientError::InvalidGame("your last move is still sending"));
        }
        let move_number = game.next_move_number();
        let applied = game.apply(&Event {
            actor: me,
            kind: EventKind::Move { move_number, edge },
            accepted_at_ms: crate::clock::unix_millis(self.now()),
        });
        if !applied {
            return Err(ClientError::InvalidGame("illegal move"));
        }
        let event = DecodedGameEvent {
            game_id,
            kind: crate::games::GameKind::Pipopipette,
            action: GameAction::Move {
                move_number,
                edge,
                snapshot: Some(game.view()),
            },
        };
        self.queue_game(chat, &event)?;
        Ok(())
    }

    /// The current state of game `game_id` in `chat`, or `None` when no such game
    /// is known (la-pipopipette). A viewer who is not a player gets a read-only
    /// view (`you_are_player` false), so the UI offers no move control.
    pub fn game_state(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
    ) -> Result<Option<crate::games::GameView>, ClientError> {
        let me = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        let store = &self.shared.store;
        let Some(game) = store.game(chat.0, &game_id)? else {
            return Ok(None);
        };
        let sending = store.own_game_move_sending(chat.0, &game_id)?;
        Ok(Some(
            crate::games::GameView::from_game(game_id, &game, &me)
                .with_move_sending(sending)
                .with_cleared(
                    store.game_exit(chat.0, &game_id)?.map(|row| row.cleared),
                    &me,
                ),
        ))
    }

    /// The game ids in `chat`, oldest first, so the chat view can list every
    /// game card (la-pipopipette: a finished game stays in history as a card).
    pub fn games_in_chat(&self, chat: ChatId) -> Result<Vec<[u8; 16]>, ClientError> {
        Ok(self.shared.store.games_in_chat(chat.0)?)
    }

    /// Whether `chat` is a game group (game-referee): the stored chat row's
    /// `game` flag. The main group and DMs are never game groups, and an unknown
    /// chat is not one either.
    pub fn is_game_chat(&self, chat: ChatId) -> Result<bool, ClientError> {
        if chat.is_main() {
            return Ok(false);
        }
        Ok(self
            .shared
            .store
            .dm_by_chat(chat.0)?
            .is_some_and(|row| row.game))
    }

    // --- Game push (game-push; change `referee-game-push`) ---

    /// game-push: Each user chooses every move or my turn. This device's copy of
    /// the user's setting (`MyTurn` until the user picks).
    pub fn game_push_setting(&self) -> Result<GamePushSetting, ClientError> {
        let state = self.shared.store.game_push_state()?;
        Ok(match pb::GamePushSetting::try_from(state.setting) {
            Ok(pb::GamePushSetting::EveryMove) => GamePushSetting::EveryMove,
            _ => GamePushSetting::MyTurn,
        })
    }

    /// game-push: Each user chooses every move or my turn. Records the setting
    /// with the time it was chosen and re-registers in every refereed game
    /// group. Never sent to the chat server.
    pub fn set_game_push_setting(&self, setting: GamePushSetting) -> Result<(), ClientError> {
        let value = match setting {
            GamePushSetting::MyTurn => pb::GamePushSetting::MyTurn,
            GamePushSetting::EveryMove => pb::GamePushSetting::EveryMove,
        } as i32;
        self.shared
            .store
            .set_game_push_setting(value, ms(self.now()))?;
        self.wake_game_push();
        Ok(())
    }

    /// game-push: A group admin names the referee. Admin only, in a game group:
    /// sends `GroupSettings{referee_user_id}` (an empty `referee` clears it).
    /// The app adds the referee to the group first.
    pub fn set_group_referee(
        &self,
        chat: ChatId,
        referee: Option<&UserId>,
    ) -> Result<MessageId, ClientError> {
        let row = self.named_group(chat)?;
        if !row.game {
            return Err(ClientError::NoSuchChat);
        }
        if !self.is_group_admin(chat)? {
            return Err(ClientError::NotAdmin);
        }
        if row.closed_at.is_some() {
            return Err(ClientError::ChatClosed);
        }
        let referee = referee.map(UserId::to_string).unwrap_or_default();
        let content =
            crate::messaging::encode_group_referee(&referee, self.now()).map_err(too_long)?;
        self.shared
            .store
            .set_group_referee(&row.group_id, &referee)?;
        let id = self.queue_content(chat.0, &content)?;
        self.wake_game_push();
        Ok(id)
    }

    /// game-push: the referee a game group's admin named, if any.
    pub fn group_referee(&self, chat: ChatId) -> Result<Option<UserId>, ClientError> {
        let row = self.named_group(chat)?;
        Ok(self
            .shared
            .store
            .game_push_group(&row.group_id)?
            .and_then(|row| UserId::parse(&row.referee)))
    }

    /// game-push: The referee announces its push key. On the referee's own core:
    /// sends `RefereeHello` into the game group `chat`, only if this user is the
    /// group's referee, and records its key id for
    /// [`Client::referee_hello_sent`]. Returns whether it was queued.
    pub fn send_referee_hello(
        &self,
        chat: ChatId,
        public_key: &[u8],
        key_id: &[u8],
    ) -> Result<bool, ClientError> {
        let row = self.named_group(chat)?;
        let own = self.user_id()?.ok_or(ClientError::NotRegistered)?;
        if !row.game || row.closed_at.is_some() || self.group_referee(chat)? != Some(own) {
            return Ok(false);
        }
        let content = crate::messaging::encode_referee_hello(public_key, key_id, self.now())
            .map_err(too_long)?;
        self.queue_content(chat.0, &content)?;
        self.shared
            .store
            .set_vyrds_key_posted(&row.group_id, public_key, key_id)?;
        Ok(true)
    }

    /// game-push: The referee announces its push key. On the referee's own core:
    /// the key id of the last hello it sent into the game group `chat` since it
    /// was last added there; `None` when it sent none since.
    pub fn referee_hello_sent(&self, chat: ChatId) -> Result<Option<Vec<u8>>, ClientError> {
        let row = self.named_group(chat)?;
        Ok(self
            .shared
            .store
            .vyrds_key_posted(&row.group_id)?
            .map(|post| post.referee_key_id))
    }

    /// game-push: Only the referee can read a registration. On the referee's
    /// core: the oldest `limit` sealed registrations sent to it, with their MLS
    /// sender, for its daemon to open; [`Client::take_referee_inbox`] removes
    /// them once handled.
    pub fn referee_inbox(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::store::RefereeInboxItem>, ClientError> {
        Ok(self.shared.store.referee_inbox(limit)?)
    }

    /// Removes the referee inbox rows up to and including `id`.
    pub fn take_referee_inbox(&self, id: i64) -> Result<(), ClientError> {
        Ok(self.shared.store.take_referee_inbox(id)?)
    }

    /// game-push: The referee pushes only what each player chose. The events of
    /// a game after `after_seq`, each with the game just before and after it.
    pub fn game_transitions(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        after_seq: u64,
    ) -> Result<Vec<crate::store::GameTransition>, ClientError> {
        Ok(self
            .shared
            .store
            .game_transitions(chat.0, &game_id, after_seq)?)
    }

    /// game-push: Each device holds its own game push key. Logout's game push
    /// step: sends `unregister` to every group this device registered with,
    /// waits briefly for it to go out, then deletes the game push keys.
    async fn unregister_game_push(&self) {
        let Ok(account) = self.account() else {
            return;
        };
        let store = Arc::clone(&self.shared.store);
        let facts = |group_id: &[u8]| {
            let group = store
                .transaction(|| -> Result<_, ClientError> {
                    Ok(crate::mls::group::load(store.mls(), group_id)?)
                })
                .ok()
                .flatten()?;
            Some(crate::game_push::sync::GroupFacts {
                is_game: crate::mls::group::is_game(group.extensions()),
            })
        };
        match crate::game_push::sync::sync_registrations(
            &self.shared,
            &account,
            &facts,
            true,
            self.now(),
        ) {
            Ok(0) => {}
            Ok(_) => {
                if let Some(running) = self.running.lock().as_ref() {
                    let _ = running.commands.try_send(Command::Outbox);
                }
                let deadline = tokio::time::Instant::now() + GAME_PUSH_UNREGISTER_WAIT;
                while self.shared.session.lock().is_some()
                    && self.has_unsent().unwrap_or(false)
                    && tokio::time::Instant::now() < deadline
                {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
            Err(error) => tracing::warn!(%error, "game push unregister failed"),
        }
        if let Err(error) = crate::game_push::sync::forget_keys(&self.shared) {
            tracing::warn!(%error, "deleting game push keys failed");
        }
    }

    /// Asks the engine to re-check this device's game push registrations.
    fn wake_game_push(&self) {
        self.shared
            .game_push_dirty
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(running) = self.running.lock().as_ref() {
            let _ = running.commands.try_send(Command::Outbox);
        }
    }

    /// Stores an own message in chat `chat` as sending and wakes the engine.
    /// Tells the running engine that the outbox holds something new.
    pub(crate) fn wake_outbox(&self) {
        if let Some(running) = self.running.lock().as_ref() {
            // A full queue means the engine is busy and flushes anyway.
            let _ = running.commands.try_send(Command::Outbox);
        }
    }

    pub(crate) fn queue_content(
        &self,
        chat: i64,
        content: &[u8],
    ) -> Result<MessageId, ClientError> {
        self.queue_content_with(chat, content, false)
    }

    /// [`Client::queue_content`]; with `blob_pending` the message is marked as
    /// waiting for its blob in the same transaction that stores it, so the
    /// outbox never sees it without the mark.
    fn queue_content_with(
        &self,
        chat: i64,
        content: &[u8],
        blob_pending: bool,
    ) -> Result<MessageId, ClientError> {
        let account = self.account()?;
        // no-games: An opted-out device stays silent in a game group, and sends
        // no game event but a resign anywhere.
        let settings = self.game_settings()?;
        if !settings.plays(GameSwitch::Pipopipette) {
            let game_event = match crate::messaging::decode(content).body {
                crate::messaging::Decoded::GameEvent(event) => Some(event),
                _ => None,
            };
            let in_game_group = self.is_game_chat(ChatId(chat))?;
            if !crate::games::opt_out::may_send(
                settings.games_off,
                in_game_group,
                game_event.as_ref(),
            ) {
                return Err(ClientError::GamesOff);
            }
        }
        let mut msg_id = [0u8; 16];
        getrandom::fill(&mut msg_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        let user = UserId::new(account.username, account.server_id).to_string();
        let store = &self.shared.store;
        let mut join = None;
        let id = store.transaction(|| -> Result<MessageId, StoreError> {
            let id = store.insert_outgoing_in(
                chat,
                &OutgoingMessage {
                    msg_id,
                    sender_user: &user,
                    sender_device: account.device_id,
                    content,
                    created_at: self.now(),
                },
            )?;
            if blob_pending {
                store.set_blob_pending(id, true)?;
            }
            // channels: Posting joins you.
            if !crate::messaging::is_silent_content(content) {
                join = self.join_by_taking_part(chat)?;
            }
            // activity-pet: each message the user sends feeds the bucket.
            if !crate::messaging::is_silent_content(content) {
                let now_ms = ms(self.now());
                let bucket = store.pet_bucket(now_ms)?;
                store.set_pet_bucket(&bucket.fed(now_ms))?;
            }
            Ok(id)
        })?;
        self.announce_join(join);
        if let Some(running) = self.running.lock().as_ref() {
            // A full queue means the engine is busy and flushes anyway.
            let _ = running.commands.try_send(Command::Outbox);
        }
        Ok(id)
    }

    /// channels: Posting joins you; Playing joins the channel. Marks the channel
    /// `chat` joined here and returns its id when the user had not joined it;
    /// `None` for any other chat. [`Client::announce_join`] tells the server.
    fn join_by_taking_part(&self, chat: i64) -> Result<Option<[u8; 16]>, StoreError> {
        let store = &self.shared.store;
        match store.channel_by_chat(chat)? {
            Some(channel) if !channel.joined => {
                store.set_channel_joined(&channel.channel_id, true, self.now())?;
                Ok(Some(channel.channel_id))
            }
            _ => Ok(None),
        }
    }

    /// Tells the server and the app about a channel joined by
    /// [`Client::join_by_taking_part`].
    fn announce_join(&self, join: Option<[u8; 16]>) {
        let Some(channel_id) = join else {
            return;
        };
        if let Some(running) = self.running.lock().as_ref() {
            let _ = running
                .commands
                .try_send(Command::Job(Job::SetChannelSubscription {
                    channel_id,
                    subscribed: true,
                    reply: None,
                }));
        }
        self.shared.events.emit(Event::ChatsChanged);
    }

    /// Whether any own message is still sending: stored here, not yet accepted
    /// or failed by the server (client-runtime: Unsent messages query). The app
    /// asks it when it goes to the background, to finish sending first.
    pub fn has_unsent(&self) -> Result<bool, ClientError> {
        Ok(!self.shared.store.outgoing_in_flight()?.is_empty())
    }

    /// The newest `limit` chat messages, sent and received, oldest first:
    /// by `server_seq`, then own messages still sending or failed.
    pub fn history(&self, limit: usize) -> Result<Vec<Message>, ClientError> {
        self.history_in(ChatId::MAIN, limit)
    }

    /// One chat message by id.
    pub fn message(&self, id: MessageId) -> Result<Option<Message>, ClientError> {
        let own = self.own_user()?;
        let store = &self.shared.store;
        let Some(stored) = store.message(id)? else {
            return Ok(None);
        };
        let Some(mut message) = crate::messaging::to_message(store, &stored, &own) else {
            return Ok(None);
        };
        let reactions = store.reactions_in(stored.chat)?;
        if let Some(rows) = reactions.get(&(stored.sender_device, stored.msg_id))
            && can_be_reacted_to(&message.body)
        {
            message.reactions =
                self.shown_reactions(rows, &own, &self.blocked_set()?, &mut HashMap::new())?;
        }
        Ok(Some(message))
    }

    /// This device's user, or one that matches no sender before it is
    /// registered (then there are no messages anyway).
    pub(crate) fn own_user(&self) -> Result<UserId, ClientError> {
        Ok(self.user_id()?.unwrap_or_else(|| UserId::new("", "")))
    }

    /// `user`'s profile, as their devices last set it.
    pub fn profile(&self, user: &UserId) -> Result<Profile, ClientError> {
        let store = &self.shared.store;
        let row = store
            .snapshot_read(|| store.profile(&user.to_string()))?
            .unwrap_or_default();
        let shared = row.pet_share == Some(true);
        let pet = row.pet.map(|pet| {
            let band = if !shared {
                None
            } else if pet.is_alive() {
                row.pet_coarse
            } else {
                Some(PetBand::Dead)
            };
            MemberPet {
                species: pet.species,
                name: pet.name,
                band,
            }
        });
        Ok(Profile {
            display_name: row.display_name,
            about: row.about,
            pet,
        })
    }

    /// How to show `user` (message-content: User-owned profiles): the display
    /// name with the username alongside, "Ali (alice)", or the username
    /// alone when no display name is set.
    pub fn display_name(&self, user: &UserId) -> Result<String, ClientError> {
        Ok(match self.profile(user)?.display_name {
            Some(name) if !name.is_empty() => format!("{name} ({})", user.username),
            _ => user.username.clone(),
        })
    }

    // --- Group state ---

    /// The group's member devices, as this device sees them, paused ones
    /// included ([`Client::away_members`] says who is away).
    pub fn members(&self) -> Result<Vec<Member>, ClientError> {
        let store = &self.shared.store;
        let Some(row) = store.group()? else {
            return Ok(Vec::new());
        };
        let group = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::mls::group::load(store.mls(), &row.group_id)?)
        })?;
        let Some(group) = group else {
            return Ok(Vec::new());
        };
        let mut members = self.listed_members(&group)?;
        members.sort();
        Ok(members)
    }

    /// The owner-admin's user: as `Devices.GetSelf` last named it, else the
    /// lobby's one admin (its `0xF0A1` set before any co-admin); `None` before
    /// this device is in the group. The owner signs attestations and receives
    /// reports (admin-roles: The owner-admin seat).
    pub fn admin_user(&self) -> Result<Option<UserId>, ClientError> {
        if let Some(owner) = self
            .shared
            .store
            .owner_user_id()?
            .as_deref()
            .and_then(UserId::parse)
        {
            return Ok(Some(owner));
        }
        let admins = self.group_admins(ChatId::MAIN)?;
        Ok(match admins.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        })
    }

    /// admin-roles: Group admin set lives in the group context. The admins of
    /// the group behind `chat`, sorted; empty for a DM or a group this device
    /// does not hold.
    pub fn group_admins(&self, chat: ChatId) -> Result<Vec<UserId>, ClientError> {
        let group_id = match self.group_id_of(chat) {
            Ok(group_id) => group_id,
            Err(ClientError::NoGroup | ClientError::NoSuchChat) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let store = &self.shared.store;
        let group = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::mls::group::load(store.mls(), &group_id)?)
        })?;
        Ok(group
            .and_then(|g| crate::mls::group::admin_set(g.extensions()))
            .unwrap_or_default()
            .iter()
            .filter_map(|id| UserId::parse(id))
            .collect())
    }

    /// Whether this device's user is an admin of the group behind `chat`. The
    /// owner counts as the lobby's admin before the lobby exists.
    pub fn is_group_admin(&self, chat: ChatId) -> Result<bool, ClientError> {
        let account = self.account()?;
        if chat.is_main() && self.shared.store.group()?.is_none() {
            return Ok(account.is_admin);
        }
        let own = UserId::new(account.username, account.server_id);
        Ok(self.group_admins(chat)?.contains(&own))
    }

    /// admin-roles: Server-admins. Whether this device's user is a
    /// server-admin (the owner always is), as `Devices.GetSelf` last said.
    pub fn is_server_admin(&self) -> Result<bool, ClientError> {
        Ok(self.account()?.is_admin || self.shared.store.flag(crate::engine::SERVER_ADMIN_FLAG)?)
    }

    /// admin-roles: Group admins change their group's admin set. Commits
    /// `admins` as the admin set of the lobby or named group `chat`; only one
    /// of its admins may. [`ClientError::MemberAppTooOld`] when the set has
    /// more than one admin and a member's app is older than version 6;
    /// [`ClientError::LastAdmin`] for an empty set.
    pub async fn set_group_admins(
        &self,
        chat: ChatId,
        admins: &[UserId],
    ) -> Result<(), ClientError> {
        let group_id = match chat.is_main() {
            true => self.group_id_of(chat)?,
            false => self.named_group(chat)?.group_id,
        };
        let admins = admins.to_vec();
        self.job(move |reply| Job::SetGroupAdmins {
            group_id,
            admins,
            reply,
        })
        .await
    }

    /// admin-roles: Server-admins. The owner makes `user` a server-admin
    /// (`Admin.PromoteServerAdmin`); no group changes.
    pub async fn promote_server_admin(&self, user: &UserId) -> Result<(), ClientError> {
        let session = self.session()?;
        session
            .conn()
            .admin()
            .promote_server_admin(session.request(pb::PromoteServerAdminRequest {
                user_id: Some(user.to_pb()),
            })?)
            .await
            .map_err(NetError::from)?;
        self.change_inviters(user, true).await
    }

    /// The owner takes `user`'s server-admin role (`Admin.DemoteServerAdmin`);
    /// the owner's own seat is permanent.
    pub async fn demote_server_admin(&self, user: &UserId) -> Result<(), ClientError> {
        self.change_inviters(user, false).await?;
        let session = self.session()?;
        session
            .conn()
            .admin()
            .demote_server_admin(session.request(pb::DemoteServerAdminRequest {
                user_id: Some(user.to_pb()),
            })?)
            .await
            .map_err(NetError::from)?;
        Ok(())
    }

    /// The owner and the promoted server-admins (`Admin.ListAdmins`, for
    /// server-admins).
    pub async fn list_server_admins(&self) -> Result<ServerAdmins, ClientError> {
        let session = self.session()?;
        let response = session
            .conn()
            .admin()
            .list_admins(session.request(pb::ListAdminsRequest {})?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        let owner = response
            .owner
            .as_ref()
            .map(UserId::from_pb)
            .ok_or_else(|| NetError::Protocol("ListAdmins without the owner".into()))?;
        Ok(ServerAdmins {
            owner,
            server_admins: response.server_admins.iter().map(UserId::from_pb).collect(),
        })
    }

    /// The group's epoch on this device, once it is in the group.
    pub fn epoch(&self) -> Result<Option<u64>, ClientError> {
        let store = &self.shared.store;
        let Some(row) = store.group()? else {
            return Ok(None);
        };
        let group = store.transaction(|| -> Result<_, ClientError> {
            Ok(crate::mls::group::load(store.mls(), &row.group_id)?)
        })?;
        Ok(group.map(|g| g.epoch().as_u64()))
    }
}

/// Whether a message with this body takes reactions (pet-reactions: React with a
/// pet pose).
fn can_be_reacted_to(body: &MessageBody) -> bool {
    matches!(
        body,
        MessageBody::Text(_)
            | MessageBody::Image(_)
            | MessageBody::Audio(_)
            | MessageBody::Video(_)
    )
}

/// Whether `message` should be hidden because its sender is blocked
/// (moderation: A blocked user is hidden). Own messages are never hidden.
fn is_blocked_in(blocked: &std::collections::HashSet<String>, message: &Message) -> bool {
    !message.own_user && blocked.contains(&message.sender.to_string())
}

/// The text a report quotes for a stored message (moderation: Report a DM
/// message): the text of a text message or an image's or video's caption, else
/// empty. The caller caps it with the reply-quote rules.
fn quotable_text(content: &[u8]) -> String {
    match crate::messaging::decode(content).body {
        crate::messaging::Decoded::Text(text) => text.text,
        crate::messaging::Decoded::Image(image) => image.caption.unwrap_or_default(),
        crate::messaging::Decoded::Video(video) => video.caption.unwrap_or_default(),
        _ => String::new(),
    }
}

pub(crate) fn too_long(error: ContentError) -> ClientError {
    match error {
        ContentError::TooLong => ClientError::TooLong,
        ContentError::InvalidMention => ClientError::InvalidMention,
    }
}

pub(crate) fn invite_info(invite: &pb::Invite) -> Result<InviteInfo, ClientError> {
    Ok(InviteInfo {
        code: invite.code.clone(),
        user: invite
            .user_id
            .as_ref()
            .map(UserId::from_pb)
            .ok_or_else(|| NetError::Protocol("an invite without user_id".into()))?,
        expires_at: invite
            .expires_at
            .as_ref()
            .map(from_timestamp)
            .ok_or_else(|| NetError::Protocol("an invite without expires_at".into()))?,
        payload: Vec::new(),
    })
}

/// The `(blob_size, media_size)` of a blob holding `media_len` bytes under `cap`
/// (message-padding: Blobs are padded to size buckets; Blob padding waits for
/// every member's app, which the server's enforced minimum app version now
/// stands for): its bucket and the media length, or the unpadded blob and 0
/// when no bucket fits under `cap`. Fixed in the stored `Content`, so a retried
/// upload is identical.
fn blob_sizes(media_len: usize, cap: u64) -> (u64, u64) {
    let unpadded = protocol::video::blob_size(media_len);
    match protocol::message_padding::blob_bucket(unpadded, cap) {
        Some(bucket) => (bucket, media_len as u64),
        None => (unpadded, 0),
    }
}
