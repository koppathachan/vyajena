//! The engine: one task that owns the connection to the server, the `Connect`
//! stream and the MLS group, and does everything that touches them in order
//! (client-core design D4, D5, D6).
//!
//! ```text
//! loop {
//!     connect if needed (pinned TLS, challenge auth, Connect + Hello; backoff)
//!     select (frames first) {
//!         ServerFrame   -> envelopes in server_seq order, send results, notices
//!         Command       -> queue a job (admin actions, revoke, ...)
//!         tick          -> heartbeat, liveness, token renewal, rotation and
//!                          last-resort checks, linked devices
//!         quiet stream  -> run the next job (one own commit at a time)
//!     }
//! }
//! ```
//!
//! **Own commits.** One at a time (OpenMLS keeps one pending commit). The
//! envelope is stored before it is sent and resent identically after a
//! reconnect or crash (message-delivery: Idempotent sends). While it waits
//! for its result, every incoming envelope waits too: a commit from someone
//! else means ours will be `STALE_EPOCH`, and what comes after our commit is
//! in the next epoch. The server delivers every entry below the commit's
//! `server_seq` before `Accepted` (message-delivery: Ordered delivery and
//! catch-up), so on `Accepted` the held envelopes below it are read in the
//! old epoch, then the commit is merged, then the rest follow. On
//! `STALE_EPOCH` the job goes back to the front of the queue and runs again
//! once the device has caught up to the epoch the server named.
//!
//! **Incoming.** Strictly in `server_seq` order; each is processed and
//! recorded (with `processed_seq`) in one store transaction and acked after
//! it commits (client-runtime: Local message store). Commits and Welcomes are
//! checked with [`crate::mls::verify`] first.

pub(crate) mod admission;
mod games_off;
mod guard;
mod hidden_game_groups;
mod history;
mod jobs;
mod outbox;
mod pause;
mod read_state;
mod readd;
mod rejoin;
mod run;
pub mod step;
mod uploads;
mod vyrds;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    ExternalSender, MlsGroup, MlsMessageBodyIn, MlsMessageIn, ProcessedMessageContent,
    ProtocolMessage, Sender, SenderExtensionIndex,
};
use openmls_traits::OpenMlsProvider as _;
use parking_lot::Mutex;
use prost::Message as _;
use protocol::wire_transport::{SUPPORTED_PROTOCOL_VERSIONS, negotiate_protocol_version};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;

use ed25519_dalek::SigningKey;

use crate::client::ClientError;
use crate::clock::Clock;
use crate::events::{ConnectionState, DeviceId, Event, EventSender, Member, MessageId, UserId};
use crate::identity::DeviceKeys;
use crate::keystore::{KeyName, KeyStore};
use crate::membership::pause as paused_list;
use crate::mls::verify::{self, LeafProblem};
use crate::mls::welcome::{OpenError, OpenedWelcome};
use crate::mls::{MlsError, group as mls_group};
use crate::net::{Backoff, Conn, NetError, Session};
use crate::pb;
use crate::pb::client_frame::Frame as Out;
use crate::pb::envelope::Kind;
use crate::pb::server_frame::Frame as In;
use crate::store::{AccountRow, OutgoingCommitRow, PinOutcome, Store, StoreError};
use protocol::service_accounts::AccountClass;

pub(crate) use guard::EngineGuard;
pub(crate) use hidden_game_groups::ParentFacts;
use hidden_game_groups::record_game_removals;
pub(crate) use jobs::Job;

use admission::WelcomeSigner;
use step::{EnvelopeKind, Input, OwnCommit, Sequenced};

/// How often the engine looks at its timers. Deadlines are read from the
/// injectable clock (design D7), so tests move time without waiting.
pub(crate) const TICK: Duration = Duration::from_millis(100);

/// How often a connected engine looks for own game events whose setup timed
/// out (hidden-game-groups: Games in a chat are played in its hidden game
/// group).
const GAME_SETUP_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// How often a connected server admin's device lists the quiet devices anew
/// (device-pause: Quiet devices list).
const QUIET_LIST_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Jobs run only once the stream has been quiet this long, so a burst of
/// catch-up is processed first.
pub(crate) const JOB_QUIET: Duration = Duration::from_millis(100);

/// The longest a TCP + TLS + HTTP/2 connect may take.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Commands the [`crate::Client`] sends the engine. (Stopping aborts the
/// task.)
pub(crate) enum Command {
    /// Queue a job.
    Job(Job),
    /// An own message was stored: send it when possible.
    Outbox,
    /// The upload of a queued image's blob ended.
    Uploaded {
        id: MessageId,
        outcome: step::UploadEnd,
    },
    /// The network is back: skip the current backoff wait if disconnected
    /// (client-runtime: Connection lifecycle, `reconnect_now`).
    ReconnectNow,
    /// app-ui: Out-of-sync re-sync affordance. The user asked to re-sync: ask
    /// again to be re-added to every wedged group.
    Resync,
    /// group-membership: Approved devices return without a person. The user
    /// agreed that a device may be back in a group; the store says which.
    ReaddsAgreed,
    /// manual-presence: Setting your status. The user set their own manual flag;
    /// persist it and send it to the server (now if connected, else on the next
    /// connect).
    SetPresence(crate::events::Presence),
    /// read-state-sync: Read state converges across a user's devices. The
    /// user read chat `0` on this device: push its mark to this user's other
    /// connected devices once the push delay has passed.
    ReadAdvanced(i64),
    /// read-state-sync: Device names stay between a user's own devices. The user
    /// named a device: tell this user's other connected devices.
    DeviceRenamed,
    /// admin-recovery: Admin re-key forces peer re-trust. The user decided about a
    /// held lobby: have the server deliver it again.
    LobbyDecided,
}

/// What every part of the client shares.
pub(crate) struct Shared {
    pub(crate) store: Arc<Store>,
    pub(crate) key_store: Arc<dyn KeyStore>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) events: EventSender,
    /// The engine's current session, for the client's unary calls.
    pub(crate) session: Mutex<Option<Session>>,
    /// Whether the server last connected to lists protocol version 2, so knows
    /// DMs (wire-transport: Protocol version negotiation, change `dms`).
    pub(crate) server_knows_dms: std::sync::atomic::AtomicBool,
    /// Whether it lists protocol version 3, so knows named groups (change
    /// `lobby-multi-group`).
    pub(crate) server_knows_named_groups: std::sync::atomic::AtomicBool,
    /// Whether the server speaks protocol version 5 (channels).
    pub(crate) server_knows_channels: std::sync::atomic::AtomicBool,
    /// Whether it lists protocol version 4, so knows manual presence (change
    /// `manual-presence`): the core sends `SetPresence` only then.
    pub(crate) server_knows_presence: std::sync::atomic::AtomicBool,
    /// The maximum blob ciphertext size the server last advertised in
    /// `ServerInfo.Limits.max_video_blob_bytes` (video-messages: Config-driven
    /// limit). Refreshed on every connect; 0 until the first one, when the core
    /// falls back to [`protocol::video::DEFAULT_MAX_VIDEO_BYTES`]. The core
    /// refuses a video whose encrypted blob would exceed it.
    pub(crate) max_video_blob_bytes: std::sync::atomic::AtomicU64,
    /// The largest box-grid side the server last advertised in
    /// `ServerInfo.Limits.max_game_box_rows` / `_cols` (la-pipopipette:
    /// Config-driven limit). Refreshed on every connect; 0 until the first one,
    /// when a game start falls back to [`protocol::games::MAX_BOX_SIDE`].
    pub(crate) max_game_box_rows: std::sync::atomic::AtomicU32,
    /// The advertised maximum box-grid side on the horizontal axis; see
    /// [`Shared::max_game_box_rows`].
    pub(crate) max_game_box_cols: std::sync::atomic::AtomicU32,
    /// The decrypted images this device keeps (client-runtime: Image download
    /// and cache).
    pub(crate) media: crate::media::MediaCache,
    /// game-push: where this device keeps its game push keys.
    pub(crate) game_push_keys: Arc<dyn push_open::GamePushKeys>,
    /// game-push: the app id this device registers as.
    pub(crate) push_app_id: String,
    /// The app version every request states (wire-transport: Minimum app
    /// version is enforced).
    pub(crate) app_version: Option<String>,
    /// What this device is called until its user names it
    /// ([`crate::device_names::guess`]).
    pub(crate) guessed_name: &'static str,
    /// game-push: set when this device's registrations may be due; the engine
    /// re-checks them after the frame or command (true at start).
    pub(crate) game_push_dirty: std::sync::atomic::AtomicBool,
}

/// A reply to a job.
pub(crate) type Reply = oneshot::Sender<Result<(), ClientError>>;

/// One open `Connect` stream on an authenticated connection (its timers are
/// in the step's [`step::LinkClock`]).
struct Link {
    session: Session,
    tx: mpsc::Sender<pb::ClientFrame>,
    rx: tonic::Streaming<pb::ServerFrame>,
}

impl Sequenced for pb::Envelope {
    fn group_id(&self) -> &[u8] {
        &self.group_id
    }

    fn server_seq(&self) -> u64 {
        self.server_seq
    }

    fn kind(&self) -> EnvelopeKind {
        match Kind::try_from(self.kind).unwrap_or(Kind::Unspecified) {
            Kind::Commit => EnvelopeKind::Commit,
            Kind::Proposal => EnvelopeKind::Proposal,
            Kind::Application => EnvelopeKind::Application,
            Kind::Welcome => EnvelopeKind::Welcome,
            Kind::Unspecified => EnvelopeKind::Other,
        }
    }
}

/// Why the engine loop stopped processing a frame or job.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Mls(#[from] MlsError),
    #[error(transparent)]
    Net(#[from] NetError),
    #[error(transparent)]
    Media(#[from] crate::media::MediaError),
    /// The link broke while sending.
    #[error("the connection broke")]
    LinkLost,
    /// key-directory: A failed key lookup decides nothing. The server did not
    /// answer an identity key lookup.
    #[error("cannot look up identity keys: {0}")]
    Lookup(NetError),
}

impl From<EngineError> for ClientError {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Store(e) => ClientError::Store(e),
            EngineError::Mls(e) => ClientError::Mls(e),
            EngineError::Net(e) | EngineError::Lookup(e) => ClientError::Net(e),
            EngineError::Media(e) => ClientError::Media(e),
            EngineError::LinkLost => ClientError::Offline,
        }
    }
}

pub(crate) struct Engine {
    shared: Arc<Shared>,
    keys: DeviceKeys,
    /// This device's user identity key, present only on the user's first
    /// device (invite-verified-identity: the admin signs attestations with it).
    /// `None` on a linked device, which cannot mint.
    identity: Option<SigningKey>,
    account: AccountRow,
    server: ExternalSender,
    commands: mpsc::Receiver<Command>,
    /// Lets a task the engine started (an image upload) report back.
    command_tx: mpsc::Sender<Command>,
    /// The engine's bookkeeping and decisions (test-pyramid D4).
    step: step::State<Job, pb::Envelope>,
    /// Every group this device has MLS state for, by group id: the lobby,
    /// the DMs, named groups and channels (change `dms`).
    groups: BTreeMap<Vec<u8>, MlsGroup>,
    /// The lobby's group id, once this device has the lobby.
    main: Option<Vec<u8>>,
    link: Option<Link>,
    /// The session token to resume with on the next reconnect, kept across a
    /// dropped link (wire-transport: Session resume; client-runtime:
    /// Connection lifecycle). Set when a token is obtained or renewed, cleared
    /// only when the device is removed.
    resume: Option<crate::net::ResumeToken>,
    /// The token last written to the key store, so an unchanged one is not
    /// written again (client-runtime: Resume across restart).
    saved_resume: Option<crate::net::ResumeToken>,
    backoff: Backoff,
    /// key-directory: A failed key lookup decides nothing; client-runtime: No
    /// envelope is skipped. A lookup or an envelope failed since the server last
    /// answered a heartbeat: a new link then does not reset `backoff`.
    hold_backoff: bool,
    /// Groups whose copy in memory was dropped after a failed write because the
    /// store could not be read either. Nothing of them is processed or sent until
    /// [`Engine::load_missing`] has them back.
    unloaded: BTreeSet<Vec<u8>>,
    next_attempt: Instant,
    /// A pin mismatch or a revoked device stops connecting until the client
    /// starts again.
    halted: bool,
    jobs: VecDeque<Job>,
    /// device-history-sync: history requests this device has sent and is still
    /// awaiting an answer to, keyed by `request_id`. Holds the per-request
    /// ephemeral HPKE private key (in memory only, never persisted — forward
    /// secrecy, design B1) and tracks which chunks have been applied so
    /// re-delivery is idempotent. Re-sent on each connect; dropped when the
    /// answer is complete.
    history_requests:
        BTreeMap<[u8; protocol::device_history_sync::REQUEST_ID_LEN], history::PendingHistory>,
    /// read-state-sync: this connection's read-state key, the keys of this
    /// user's other devices learned this connection, and the reads waiting to
    /// be pushed (in memory only).
    read_state: read_state::ReadState,
    /// no-games: the `(game group id, user)` Removes this admin device has
    /// queued for members who turned games off, with when, so each is queued
    /// once at a time and again if it did not land.
    games_off_removing: BTreeMap<(Vec<u8>, String), SystemTime>,
    /// What was kept of a confirmed lobby is being processed
    /// ([`Engine::process_released`]).
    releasing: bool,
    /// hidden-game-groups: The system keeps the game group in sync. The sync
    /// actions this device queued per hidden game group, with when, so each is
    /// queued once at a time and again if it did not land.
    game_sync_pending: BTreeMap<(Vec<u8>, protocol::hidden_game_groups::SyncAction), SystemTime>,
    /// Re-adds in a DM that wait for the server's Remove of the old leaf
    /// (group-membership: Re-add into a DM or named group).
    readds_waiting: Vec<Job>,
    /// Adds to the channels group of people the lobby does not know yet
    /// (invite-proof: The channels group follows the lobby).
    adds_waiting: Vec<Job>,
    /// hidden-game-groups: when this device last asked a chat's admins for its
    /// hidden game group, by the chat's group id.
    game_group_requested: BTreeMap<Vec<u8>, SystemTime>,
    /// When the current connection came up (wall clock), `None` while
    /// disconnected: an own game event's setup wait counts from it
    /// (hidden-game-groups: Games in a chat are played in its hidden game
    /// group).
    connected_at: Option<SystemTime>,
    /// When stale game setups were last looked for.
    game_setup_checked: Instant,
    /// When the quiet devices were last listed.
    quiet_listed: Instant,
}

/// Forgets the own commit in flight: its record, and the group an external one
/// staged.
fn discard_own(store: &Store) -> Result<(), EngineError> {
    store
        .mls()
        .storage()
        .discard_staged()
        .map_err(|e| MlsError::new("clearing a staged return", e))?;
    Ok(store.clear_outgoing_commit()?)
}

fn random_msg_id() -> Result<[u8; 16], MlsError> {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|e| MlsError::new("randomness", e))?;
    Ok(id)
}

/// `<username>@<server_id>` as a [`UserId`].
fn parse_user_id(text: &str) -> Option<UserId> {
    let (username, server_id) = text.split_once('@')?;
    Some(UserId::new(username, server_id))
}

/// qa-fixes D5, inside the merge's transaction: devices a pause or a server's
/// Remove took out are recorded; an added device recorded so (or removed and
/// added in the same commit) came back. Returns both kinds, for the UI to stay
/// quiet about.
fn automatic_changes(
    store: &Store,
    review: &verify::CommitReview,
    now: SystemTime,
) -> Result<Vec<Member>, StoreError> {
    let mut automatic = Vec::new();
    for (user, device) in &review.removed {
        if review.server_removed.contains(device) || review.paused.contains(device) {
            store.mark_inactive(device, now)?;
            automatic.push(Member {
                user: user.clone(),
                device: *device,
            });
        }
    }
    for (user, device) in &review.added {
        let was_inactive = store.take_inactive(device)?;
        let replaced = review.removed.iter().any(|(_, removed)| removed == device);
        if was_inactive || replaced {
            automatic.push(Member {
                user: user.clone(),
                device: *device,
            });
        }
    }
    Ok(automatic)
}

/// The [`Store::flag`] set once this core uploaded KeyPackages that list every
/// extension it supports, the pause extension `0xF0AA` included (an older core's
/// "hidden_game_group_key_packages" flag does not count, so it uploads a fresh
/// set on its first run with pause, as it did for hidden game groups).
pub(crate) const DM_KEY_PACKAGES_FLAG: &str = "invite_proof_key_packages";

/// admin-roles: Server-admins. Set while `Devices.GetSelf` last said this user
/// is a server-admin (the owner always is).
pub(crate) const SERVER_ADMIN_FLAG: &str = "server_admin";

/// Set while the server takes the channels group as a game group's parent, as
/// `Devices.GetSelf` last said (channels: Games in a channel).
pub(crate) const CHANNEL_GAMES_FLAG: &str = "channel_games";

fn pending_forever<T>() -> std::future::Pending<T> {
    std::future::pending()
}

impl Engine {
    /// Prepares the engine for a registered device: loads the group and any
    /// own commit left in flight by a crash.
    pub(crate) fn new(
        shared: Arc<Shared>,
        keys: DeviceKeys,
        identity: Option<SigningKey>,
        account: AccountRow,
        commands: mpsc::Receiver<Command>,
        command_tx: mpsc::Sender<Command>,
        resume: Option<crate::net::ResumeToken>,
    ) -> Result<Self, EngineError> {
        let server = mls_group::server_external_sender(
            &account.pi_sender_key,
            &account.pi_sender_credential,
        )?;
        let mut groups = BTreeMap::new();
        let main = match shared.store.group()? {
            Some(row) => mls_group::load(shared.store.mls(), &row.group_id)?.map(|group| {
                groups.insert(row.group_id.clone(), group);
                row.group_id
            }),
            None => None,
        };
        for dm in shared.store.dms()? {
            if dm.joined
                && dm.closed_at.is_none()
                && let Some(group) = mls_group::load(shared.store.mls(), &dm.group_id)?
            {
                groups.insert(dm.group_id, group);
            }
        }
        let mut engine = Self {
            shared,
            keys,
            identity,
            account,
            server,
            commands,
            command_tx,
            step: step::State::new(Instant::now()),
            groups,
            main,
            link: None,
            saved_resume: resume.clone(),
            resume,
            backoff: Backoff::new(),
            hold_backoff: false,
            unloaded: BTreeSet::new(),
            next_attempt: Instant::now(),
            halted: false,
            jobs: VecDeque::new(),
            history_requests: BTreeMap::new(),
            read_state: read_state::ReadState::default(),
            games_off_removing: BTreeMap::new(),
            releasing: false,
            game_sync_pending: BTreeMap::new(),
            readds_waiting: Vec::new(),
            adds_waiting: Vec::new(),
            game_group_requested: BTreeMap::new(),
            connected_at: None,
            game_setup_checked: Instant::now(),
            quiet_listed: Instant::now(),
        };
        if let Some(row) = engine.shared.store.outgoing_commit()? {
            let (group_id, epoch) = pb::Envelope::decode(row.envelope.as_slice())
                .map(|e| (e.group_id, e.epoch))
                .unwrap_or_default();
            let returning = matches!(
                step::recover_job(&row.purpose, engine.main.as_deref()),
                Some(step::JobSpec::Rejoin { .. })
            );
            let staged = if returning {
                engine.has_staged_rejoin(&group_id)?
            } else {
                engine
                    .group_ref(&group_id)
                    .is_some_and(|g| g.pending_commit().is_some())
            };
            let stored = step::StoredCommit {
                purpose: &row.purpose,
                staged,
            };
            match step::resume(stored, engine.main.as_deref()) {
                step::Resume::Resume(spec) => {
                    let job = Job::from(spec);
                    tracing::info!(job = job.label(), "resending the own commit left in flight");
                    let external = returning.then(|| step::rejoin::External {
                        epoch,
                        is_main: engine.is_main(&group_id),
                    });
                    let mut own =
                        OwnCommit::new(row.msg_id, row.envelope, row.purpose, group_id, job);
                    own.external = external;
                    engine.step.own_commit = Some(own);
                }
                step::Resume::ClearStaged => {
                    tracing::warn!(
                        "the own commit left in flight has an unreadable record; clearing it"
                    );
                    engine.clear_pending_in(&group_id)?;
                }
                step::Resume::ClearRow => discard_own(&engine.shared.store)?,
            }
        }
        // direct-messages: Old apps never join a DM; admin-roles: Admin sets
        // reach only version 6 apps. A core of a new version uploads a fresh
        // set of KeyPackages that list its markers the first time it runs.
        if engine.shared.store.last_resort_uploaded_at()?.is_none()
            || !engine.shared.store.flag(DM_KEY_PACKAGES_FLAG)?
        {
            engine.push_job(Job::UploadKeyPackages { remaining: Some(0) });
        }
        // group-membership: Re-add after an unusable Welcome. A device with
        // no group asks once per start; the server tells a stuck one from one
        // still waiting for its first add. Not the admin's: before the group
        // exists the admin's first device creates it, and a linked admin
        // device asks when it refuses its Welcome.
        // Nor one that holds a lobby back: it has its Welcome.
        let holds_lobby = engine
            .shared
            .store
            .held_lobbies()?
            .iter()
            .any(|held| held.is_lobby && !held.refused);
        if !engine.account.is_admin && engine.shared.store.group()?.is_none() && !holds_lobby {
            engine.push_job(Job::RequestReadd {
                refused_seq: 0,
                reason: "no group at start".into(),
                wedged: false,
                group_id: Vec::new(),
            });
        }
        // Re-add into a DM or named group this device is a member of on the server
        // but holds no usable local group for — an unusable or lost Welcome (change
        // `dm-welcome-recovery`). A DM the core still holds (only waiting for the
        // peer) stays in `engine.groups`, so it is not asked for; the server tells a
        // real stuck device from one still waiting for its first add.
        for dm in engine.shared.store.dms()? {
            if dm.closed_at.is_none() && !engine.groups.contains_key(&dm.group_id) {
                engine.push_job(Job::RequestReadd {
                    refused_seq: 0,
                    reason: "no local group for a conversation at start".into(),
                    wedged: false,
                    group_id: dm.group_id,
                });
            }
        }
        Ok(engine)
    }

    fn now(&self) -> SystemTime {
        self.shared.clock.now()
    }

    fn store(&self) -> &Store {
        &self.shared.store
    }

    /// client-runtime: Deleted media is wiped from the cache. Erases the
    /// decrypted plaintext of `blob_id` (its cache file and index entry) so a
    /// deleted image can no longer be re-shown; a no-op when nothing is cached.
    /// Called for a honoured media delete in any chat, DMs included.
    fn wipe_cached_media(&self, store: &Store, blob_id: &[u8]) -> Result<(), EngineError> {
        let Ok(id) = crate::media::BlobId::try_from(blob_id) else {
            return Ok(());
        };
        self.shared.media.remove(store, &id)?;
        Ok(())
    }

    // --- Groups (change `dms`: one map holds the lobby and every other group) ---

    /// The group with id `group_id`: the lobby, a named group or a DM.
    fn group_ref(&self, group_id: &[u8]) -> Option<&MlsGroup> {
        self.groups.get(group_id)
    }

    /// The group with id `group_id`, mutably.
    fn group_mut(&mut self, group_id: &[u8]) -> Option<&mut MlsGroup> {
        self.groups.get_mut(group_id)
    }

    /// Whether `group_id` is the lobby's.
    fn is_main(&self, group_id: &[u8]) -> bool {
        self.main.as_deref() == Some(group_id)
    }

    /// The lobby, once this device has it.
    fn main_group(&self) -> Option<&MlsGroup> {
        self.main.as_ref().and_then(|id| self.groups.get(id))
    }

    /// admin-roles: Group admin set lives in the group context. Whether this
    /// user is in the admin set of the group `group_id` this device holds.
    /// In a linked hidden game group, whether this user may manage it by its
    /// chat's rule (hidden-game-groups: Hidden game group commit authority
    /// follows its parent).
    pub(crate) fn admin_in(&self, group_id: &[u8]) -> bool {
        if let Some(manages) = self.manages_hidden(group_id) {
            return manages;
        }
        self.groups
            .get(group_id)
            .is_some_and(|g| mls_group::is_admin_of(g.extensions(), &self.user().to_string()))
    }

    /// Whether this user is a lobby admin: in the lobby's admin set, or the
    /// owner before the lobby exists (the owner's first device creates it).
    pub(crate) fn lobby_admin(&self) -> bool {
        match self.main_group() {
            Some(group) => mls_group::is_admin_of(group.extensions(), &self.user().to_string()),
            None => self.account.is_admin,
        }
    }

    /// The DM, named group or channels group with id `group_id`; `None` for
    /// the lobby.
    fn side_group(&self, group_id: &[u8]) -> Option<&MlsGroup> {
        if self.is_main(group_id) {
            return None;
        }
        self.groups.get(group_id)
    }

    /// Every group but the lobby, by id.
    fn side_groups(&self) -> impl Iterator<Item = (&Vec<u8>, &MlsGroup)> {
        self.groups
            .iter()
            .filter(|(group_id, _)| !self.is_main(group_id))
    }

    /// Takes the group with id `group_id` out, to work on it while calling
    /// other engine methods; put it back with [`Engine::put_group`].
    fn take_group(&mut self, group_id: &[u8]) -> Option<MlsGroup> {
        self.groups.remove(group_id)
    }

    /// Puts a group back: a DM or named group by its id, a system group as the
    /// lobby.
    fn put_group(&mut self, group: MlsGroup) {
        if mls_group::kind_of(group.extensions()) != protocol::group_membership::GroupKind::System {
            self.groups
                .insert(group.group_id().as_slice().to_vec(), group);
        } else {
            self.set_main(group);
        }
    }

    /// self-rejoin: A device returns without help. What the UI is told of the
    /// people in `group` who are not in the older copy this device still holds.
    /// Somebody paused in either copy counts as a member there. Nothing for a
    /// group this device joins for the first time.
    fn people_joined_meanwhile(&self, group: &MlsGroup) -> Result<Vec<Event>, EngineError> {
        use protocol::group_membership::GroupKind;

        let group_id = group.group_id().as_slice();
        let Some(old) = self.groups.get(group_id) else {
            return Ok(Vec::new());
        };
        let chat = match mls_group::kind_of(group.extensions()) {
            GroupKind::System => None,
            GroupKind::Named => self.chat_of(group_id)?,
            GroupKind::Game if self.store().game_group_parent(group_id)?.is_none() => {
                self.chat_of(group_id)?
            }
            GroupKind::Game | GroupKind::Dm | GroupKind::Channels => return Ok(Vec::new()),
        };
        let known = paused_list::member_users(old);
        let own = self.user();
        let mut newcomers = Vec::new();
        for (user, device) in paused_list::member_devices(group) {
            if user != own
                && !known.contains(&user)
                && !self.store().pinned_class(&user.to_string())?.is_service()
            {
                newcomers.push(Member { user, device });
            }
        }
        Ok(step::rejoin::people_joined(
            chat.is_none(),
            chat,
            &newcomers,
        ))
    }

    /// Makes `group` the lobby, replacing any earlier one.
    fn set_main(&mut self, group: MlsGroup) {
        let group_id = group.group_id().as_slice().to_vec();
        if let Some(old) = self.main.take()
            && old != group_id
        {
            self.groups.remove(&old);
        }
        self.groups.insert(group_id.clone(), group);
        self.main = Some(group_id);
    }

    /// The main group's id, once it has one.
    fn main_id(&self) -> Option<Vec<u8>> {
        self.main.clone()
    }

    /// Reloads `group_id` from the store after a failed transaction. If the store
    /// cannot be read either, the group leaves memory until it can.
    fn reload_group_in(&mut self, group_id: &[u8]) {
        if let Err(error) = self.load_group_in(group_id) {
            tracing::warn!(%error, "cannot reload a group after a failed write");
            self.groups.remove(group_id);
            self.unloaded.insert(group_id.to_vec());
        }
    }

    /// Loads the groups [`Engine::reload_group_in`] could not. One that the
    /// store has but that cannot be read stalls.
    fn load_missing(&mut self) -> Result<(), EngineError> {
        while let Some(group_id) = self.unloaded.first().cloned() {
            self.store().mls().clear_fault();
            if let Err(error) = self.load_group_in(&group_id) {
                if self.failure(&error).store_unavailable {
                    return Err(error);
                }
                tracing::error!(%error, "a group cannot be read; stalling it");
                self.store().set_stalled_in(
                    &group_id,
                    &format!("its stored state is unreadable: {error}"),
                )?;
            }
            self.unloaded.remove(&group_id);
        }
        Ok(())
    }

    /// How `error` counts as a failure to apply something.
    fn failure(&self, error: &EngineError) -> step::Failure {
        let store_unavailable = match error {
            EngineError::Store(error) => error.is_unavailable(),
            EngineError::Mls(_) => self
                .store()
                .mls()
                .fault()
                .is_some_and(|fault| fault.is_unavailable()),
            _ => false,
        };
        step::Failure {
            reason: error.to_string(),
            store_unavailable,
        }
    }

    fn load_group_in(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
        if self.store().is_main(group_id)? || self.is_main(group_id) {
            return self.reload_group();
        }
        match mls_group::load(self.store().mls(), group_id)? {
            Some(group) => {
                self.groups.insert(group_id.to_vec(), group);
            }
            None => {
                self.groups.remove(group_id);
            }
        }
        Ok(())
    }

    fn emit(&self, event: Event) {
        self.shared.events.emit(event);
    }

    fn user(&self) -> UserId {
        UserId::new(
            self.account.username.clone(),
            self.account.server_id.clone(),
        )
    }

    fn device_ref(&self) -> pb::DeviceRef {
        crate::membership::device_ref(&self.user(), &self.account.device_id)
    }

    fn session(&self) -> Result<Session, EngineError> {
        self.link
            .as_ref()
            .map(|l| l.session.clone())
            .ok_or(EngineError::LinkLost)
    }

    /// admin-roles: Server-admins; the owner-admin seat. Learns from
    /// `Devices.GetSelf` whether this user is a server-admin and who the owner
    /// is. Best effort: a failure keeps what the store knew.
    pub(crate) async fn refresh_roles(&mut self) {
        let Ok(session) = self.session() else {
            return;
        };
        let request = match session.request(pb::GetSelfRequest {}) {
            Ok(request) => request,
            Err(error) => {
                tracing::warn!(%error, "cannot ask for this user's roles");
                return;
            }
        };
        let me = match session.conn().devices().get_self(request).await {
            Ok(response) => response.into_inner(),
            Err(error) => {
                tracing::warn!(%error, "cannot read this user's roles");
                return;
            }
        };
        let store = self.store();
        let result = if me.is_server_admin || me.is_admin {
            store.set_flag(SERVER_ADMIN_FLAG, self.now())
        } else {
            store.clear_flag(SERVER_ADMIN_FLAG)
        }
        .and_then(|()| match me.owner.as_ref() {
            Some(owner) => admission::learn_owner(store, &UserId::from_pb(owner)),
            None => Ok(()),
        })
        .and_then(|()| {
            // service-accounts: The server offers one referee to its clients.
            let referee = me.referee.as_ref().map(|r| UserId::from_pb(r).to_string());
            store.set_offered_referee(referee.as_deref())
        })
        // vyrds-games: Vyrds is offered only when the referee plays it.
        .and_then(|()| store.set_offered_game_kinds(&me.referee_game_kinds))
        .and_then(|()| {
            if me.channel_games {
                store.set_flag(CHANNEL_GAMES_FLAG, self.now())
            } else {
                store.clear_flag(CHANNEL_GAMES_FLAG)
            }
        });
        if let Err(error) = result {
            tracing::warn!(%error, "cannot store this user's roles");
        }
    }

    /// Queues `job` unless an equal one is queued already.
    pub(crate) fn push_job(&mut self, job: Job) {
        if job.is_idempotent() && self.jobs.iter().any(|queued| queued.same_as(&job)) {
            return;
        }
        self.jobs.push_back(job);
    }

    /// game-push: asks for this device's registrations to be re-checked.
    pub(crate) fn mark_game_push_dirty(&self) {
        self.shared
            .game_push_dirty
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// game-push: Devices register sealed to the referee. Queues the
    /// registrations that are due, when something may have changed.
    fn sync_game_push(&mut self) {
        if !self
            .shared
            .game_push_dirty
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        // no-games: An opted-out device stays silent in a game group. While
        // this user has games off, no registration goes out; turning games
        // back on marks the state dirty again.
        match self.own_games_off_at() {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "reading the games-off switch failed");
                return;
            }
        }
        let groups = &self.groups;
        let facts = |group_id: &[u8]| {
            groups
                .get(group_id)
                .map(|group| crate::game_push::sync::GroupFacts {
                    is_game: mls_group::is_game(group.extensions()),
                })
        };
        if let Err(error) = crate::game_push::sync::sync_registrations(
            &self.shared,
            &self.account,
            &facts,
            false,
            self.now(),
        ) {
            tracing::warn!(%error, "checking game push registrations failed");
        }
    }

    /// Runs until stopped.
    pub(crate) async fn run(mut self) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            if self.link.is_none() && !self.halted && Instant::now() >= self.next_attempt {
                self.connect().await;
            }
            let can_run_job = self.can_run_job();
            let job_at = tokio::time::Instant::from_std(self.step.quiet_since + JOB_QUIET);
            let reconnect_at = tokio::time::Instant::from_std(self.next_attempt);
            let waiting_to_connect = self.link.is_none() && !self.halted;
            tokio::select! {
                biased;
                frame = async {
                    match self.link.as_mut() {
                        Some(link) => link.rx.message().await,
                        None => pending_forever().await,
                    }
                } => match frame {
                    Ok(Some(frame)) => {
                        self.step.received(Instant::now());
                        if let Err(error) = self.on_frame(frame).await {
                            self.on_error(error);
                        }
                        self.sync_game_push();
                        if let Err(error) = self.flush_outbox().await {
                            self.on_error(error);
                        }
                    }
                    Ok(None) => self.drop_link("the server closed the stream"),
                    Err(status) if status.code() == tonic::Code::PermissionDenied => {
                        self.removed();
                    }
                    Err(status) => {
                        let error = NetError::Rpc(status);
                        if let Some(min) = error.update_required() {
                            self.update_required(min.to_owned());
                        } else {
                            let why = format!("stream ended: {error}");
                            self.drop_link(&why);
                        }
                    }
                },
                command = self.commands.recv() => match command {
                    Some(Command::Job(job)) => self.push_job(job),
                    Some(Command::Outbox) => {
                        self.sync_game_push();
                        if let Err(error) = self.flush_outbox().await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::Uploaded { id, outcome }) => {
                        if let Err(error) = self.on_uploaded(id, outcome).await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::ReconnectNow) => {
                        if let Err(error) = self.reconnect_now().await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::Resync) => {
                        if let Err(error) = self.resync().await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::ReaddsAgreed) => {
                        if let Err(error) = self.queue_agreed_readds() {
                            self.on_error(error);
                        }
                    }
                    Some(Command::LobbyDecided) => self.reconnect_after_decision(),
                    Some(Command::SetPresence(status)) => {
                        if let Err(error) = self.on_set_presence(status).await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::ReadAdvanced(chat)) => self.read_state.read(chat, Instant::now()),
                    Some(Command::DeviceRenamed) => {
                        if let Err(error) = self.push_device_names().await {
                            self.on_error(error);
                        }
                    }
                    None => break,
                },
                _ = tick.tick() => {
                    if let Err(error) = self.on_tick().await {
                        self.on_error(error);
                    }
                }
                () = tokio::time::sleep_until(job_at), if can_run_job => {
                    if let Err(error) = self.run_next_job().await {
                        self.on_error(error);
                    }
                    // game-push: a job (a mute, say) may make registrations due.
                    if self.shared.game_push_dirty.load(std::sync::atomic::Ordering::Relaxed) {
                        self.sync_game_push();
                        if let Err(error) = self.flush_outbox().await {
                            self.on_error(error);
                        }
                    }
                }
                () = tokio::time::sleep_until(reconnect_at), if waiting_to_connect => {}
            }
        }
        if self.link.take().is_some() {
            self.touch_connect();
        }
        self.step.step(Input::LinkLost);
        *self.shared.session.lock() = None;
        self.emit(Event::Connection(ConnectionState::Disconnected));
    }

    fn on_error(&mut self, error: EngineError) {
        // wire-transport: Minimum app version is enforced. A request the
        // running engine sends can be refused like the connect.
        if let EngineError::Net(ref net) | EngineError::Lookup(ref net) = error
            && let Some(min) = net.update_required()
        {
            self.update_required(min.to_owned());
            return;
        }
        match error {
            EngineError::LinkLost => self.drop_link("the connection broke"),
            EngineError::Net(NetError::Connect(why)) => self.drop_link(&why),
            EngineError::Lookup(ref net) => {
                tracing::warn!(error = %net, "cannot look up identity keys; will retry");
                self.hold_backoff = true;
                self.drop_link("an identity key lookup failed");
            }
            // The database file is momentarily unreadable (the OS locked it — iOS
            // Data Protection while the device is locked). It is not a real
            // failure: the connection is opened without memory mapping so this
            // surfaces as a recoverable I/O error instead of a SIGBUS, and the next
            // tick retries once the device is unlocked (change `lock-safe-db-reads`).
            EngineError::Store(ref e) if e.is_transient_io() => tracing::debug!(
                error = %error,
                "skipped a step while the database was temporarily unreadable; will retry"
            ),
            other => tracing::error!(error = %other, "engine step failed"),
        }
    }

    // --- Connection lifecycle (client-runtime: Connection lifecycle) ---

    async fn connect(&mut self) {
        self.emit(Event::Connection(ConnectionState::Connecting));
        if let Err(error) = self.load_missing() {
            tracing::warn!(%error, "a group cannot be read yet; connecting later");
            self.next_attempt = Instant::now() + self.backoff.next_delay();
            return;
        }
        let attempt = tokio::time::timeout(CONNECT_TIMEOUT, self.open_link()).await;
        match attempt {
            Ok(Ok(link)) => {
                if !self.hold_backoff {
                    self.backoff.reset();
                }
                *self.shared.session.lock() = Some(link.session.clone());
                // Keep the token to resume the next reconnect with (wire-transport:
                // Session resume).
                self.resume = Some(link.session.to_resume());
                let renew_at = link.session.renew_at();
                self.link = Some(link);
                let resend = self.step.step(Input::LinkUp {
                    now: Instant::now(),
                    renew_at,
                });
                tracing::info!("connected");
                self.connected_at = Some(self.now());
                self.touch_connect();
                self.emit(Event::Connection(ConnectionState::Connected));
                self.save_resume().await;
                if let Err(error) = self.run_effects(resend).await {
                    self.on_error(error);
                }
                if let Err(error) = self.process_released().await {
                    self.on_error(error);
                }
                self.refresh_waiting_people().await;
                if let Err(error) = self.queue_agreed_readds() {
                    self.on_error(error);
                }
                // hidden-game-groups: The system keeps the game group in sync,
                // on every connect.
                if let Err(error) = self.games_off_pass() {
                    self.on_error(error);
                }
                if let Err(error) = self.flush_outbox().await {
                    self.on_error(error);
                }
                if self.pet_absence().is_some()
                    && let Err(error) = self.send(Out::Heartbeat(pb::Heartbeat {})).await
                {
                    self.on_error(error);
                }
                self.refresh_roles().await;
                self.record_removals();
                self.settle_badges().await;
                self.refresh_quiet_devices().await;
                // manual-presence: send a presence change the user made while
                // offline, now that the stream is up.
                if let Err(error) = self.send_pending_presence().await {
                    self.on_error(error);
                }
                // device-history-sync: A joining device requests history for
                // groups it lacks. Re-ask for any backfill still outstanding now
                // that a source device may be online (design B3).
                if let Err(error) = self.resend_history_requests().await {
                    self.on_error(error);
                }
                // read-state-sync: A device catches up when it next overlaps
                // with an own device. Ask this user's other connected devices
                // for their read state; their answers come in as frames, so
                // connecting never waits on them.
                if let Err(error) = self.request_read_state().await {
                    self.on_error(error);
                }
            }
            Ok(Err(NetError::ServerIdentity)) => {
                self.halted = true;
                self.emit(Event::ServerIdentityError);
                self.emit(Event::Connection(ConnectionState::Disconnected));
            }
            Ok(Err(NetError::Rpc(status))) if status.code() == tonic::Code::PermissionDenied => {
                self.removed();
            }
            Ok(Err(error)) if error.update_required().is_some() => {
                self.update_required(error.update_required().unwrap_or_default().to_owned());
            }
            Ok(Err(error)) => {
                tracing::info!(%error, "connect failed");
                self.next_attempt = Instant::now() + self.backoff.next_delay();
            }
            Err(_) => {
                tracing::info!("connect timed out");
                self.next_attempt = Instant::now() + self.backoff.next_delay();
            }
        }
    }

    /// wire-transport: Minimum app version is enforced. The server refused this
    /// app as older than `min_app_version`: nothing it sends is served until it
    /// updates, so emit [`Event::UpdateRequired`] once and stop connecting until
    /// the client starts again.
    fn update_required(&mut self, min_app_version: String) {
        if self.halted {
            return;
        }
        tracing::info!(
            min_app_version,
            "the server requires a newer app; not reconnecting"
        );
        self.halted = true;
        self.link = None;
        *self.shared.session.lock() = None;
        self.emit(Event::UpdateRequired { min_app_version });
        self.emit(Event::Connection(ConnectionState::Disconnected));
    }

    /// The server said this device is revoked (`PERMISSION_DENIED` from
    /// `Authenticate` or the stream): emit [`Event::Removed`] once and stop
    /// connecting until the client starts again. Local history stays.
    fn removed(&mut self) {
        if self.halted {
            return;
        }
        tracing::info!("this device was revoked; not reconnecting");
        self.halted = true;
        self.link = None;
        *self.shared.session.lock() = None;
        self.resume = None;
        self.forget_saved_resume();
        self.step.step(Input::Revoked);
        self.emit(Event::Removed);
        self.emit(Event::Connection(ConnectionState::Disconnected));
    }

    /// Writes the current resume token to the key store unless it is already
    /// there (client-runtime: Resume across restart). The key store can block,
    /// so it runs off the engine task; a failure only costs the next start the
    /// full handshake.
    async fn save_resume(&mut self) {
        let Some(resume) = self.resume.clone() else {
            return;
        };
        if self
            .saved_resume
            .as_ref()
            .is_some_and(|saved| saved.same_token(&resume))
        {
            return;
        }
        let store = Arc::clone(&self.shared.key_store);
        let value = resume.encode();
        let written =
            tokio::task::spawn_blocking(move || store.set(KeyName::SessionToken, &value)).await;
        match written {
            Ok(Ok(())) => self.saved_resume = Some(resume),
            Ok(Err(error)) => tracing::warn!(%error, "could not save the resume token"),
            Err(error) => tracing::warn!(%error, "could not save the resume token"),
        }
    }

    /// Deletes the saved resume token from the key store, in the background:
    /// nothing connects after this.
    fn forget_saved_resume(&mut self) {
        self.saved_resume = None;
        let store = Arc::clone(&self.shared.key_store);
        tokio::task::spawn_blocking(move || {
            if let Err(error) = store.delete(KeyName::SessionToken) {
                tracing::warn!(%error, "could not delete the resume token");
            }
        });
    }

    /// Skips the current backoff wait if disconnected; probes the link if
    /// connected; nothing if halted.
    async fn reconnect_now(&mut self) -> Result<(), EngineError> {
        if self.link.is_some() {
            let effects = self.step.step(Input::Probe {
                now: Instant::now(),
            });
            self.run_effects(effects).await?;
        } else if !self.halted {
            tracing::debug!("reconnecting now");
            self.next_attempt = Instant::now();
        }
        Ok(())
    }

    /// Pinned TLS, then the `Connect` stream. On reconnect this reuses a
    /// still-valid session token to open the stream directly, skipping
    /// `GetChallenge`/`Authenticate`; otherwise, and when the server rejects the
    /// token, it runs the full challenge/auth handshake (wire-transport:
    /// Session resume; client-runtime: Connection lifecycle).
    async fn open_link(&mut self) -> Result<Link, NetError> {
        let trust = crate::net::account_trust(&self.account);
        let conn = Conn::open(
            &self.account.relay_address,
            &trust,
            self.shared.app_version.as_deref(),
        )
        .await?;
        // wire-transport: TLS key rotation, Rotation authority. The handshake
        // completed: store a followed key, a learned authority or sequence.
        let learned_authority = conn.trust().authority != trust.authority;
        if *conn.trust() != trust {
            let after = conn.trust().clone();
            if let Err(error) =
                self.shared
                    .store
                    .set_tls_trust(&after.pin, after.authority.as_ref(), after.seq)
            {
                tracing::warn!(%error, "could not store the server's TLS trust");
            } else {
                self.account.tls_pin = after.pin;
                self.account.tls_rotation_authority = after.authority;
                self.account.tls_rotation_seq = after.seq;
            }
        }
        // wire-transport: Protocol version negotiation. Version 2 with a server
        // that knows DMs, version 1 with an older one.
        let info = conn.server_info().await?;
        let protocol_version = negotiate_protocol_version(&info.supported_protocol_versions)
            .ok_or_else(|| {
                NetError::Protocol(format!(
                    "the server speaks none of the protocol versions {SUPPORTED_PROTOCOL_VERSIONS:?}"
                ))
            })?;
        self.shared.server_knows_named_groups.store(
            protocol::wire_transport::server_knows_named_groups(&info.supported_protocol_versions),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.shared.server_knows_dms.store(
            protocol::wire_transport::server_knows_dms(&info.supported_protocol_versions),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.shared.server_knows_channels.store(
            protocol::wire_transport::server_knows_channels(&info.supported_protocol_versions),
            std::sync::atomic::Ordering::Relaxed,
        );
        // manual-presence: the server accepts `SetPresence` and sends
        // `PresenceUpdate` only from protocol version 4.
        self.shared.server_knows_presence.store(
            protocol::wire_transport::server_knows_presence(&info.supported_protocol_versions),
            std::sync::atomic::Ordering::Relaxed,
        );
        // video-messages: Config-driven limit. Remember the advertised blob cap
        // so a video send can refuse an over-limit clip without a round trip. An
        // older server leaves `limits` or the field unset (0); the core then uses
        // the protocol default.
        self.shared.max_video_blob_bytes.store(
            info.limits.as_ref().map_or(0, |l| l.max_video_blob_bytes),
            std::sync::atomic::Ordering::Relaxed,
        );
        // la-pipopipette: Config-driven limit. Remember the advertised board max so
        // a game start can bound its board without a round trip. An older server
        // leaves it unset (0); the core then uses the hard ceiling.
        self.shared.max_game_box_rows.store(
            info.limits.as_ref().map_or(0, |l| l.max_game_box_rows),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.shared.max_game_box_cols.store(
            info.limits.as_ref().map_or(0, |l| l.max_game_box_cols),
            std::sync::atomic::Ordering::Relaxed,
        );
        // wire-transport: Session resume. A token kept from the last connection
        // and not yet due for renewal opens the stream with no round trips for
        // the challenge and `Authenticate`. The server rejecting it on the stream
        // (`UNAUTHENTICATED`: evicted, clock skew, or revoked) falls through to
        // the full handshake, which is also where a revoked device meets
        // `PERMISSION_DENIED` (design D2).
        // A newly held authority is reported at once (wire-transport: Rotation
        // readiness report): the full handshake carries it, a resume does not.
        let resume = self
            .resume
            .clone()
            .filter(|r| !learned_authority && r.usable(self.now()));
        if let Some(resume) = resume.as_ref() {
            match Self::open_stream(conn.resume(resume), protocol_version).await {
                Ok(link) => return Ok(link),
                Err(NetError::Rpc(status)) if status.code() == tonic::Code::Unauthenticated => {
                    tracing::debug!("the resume token was rejected; full handshake");
                }
                Err(other) => return Err(other),
            }
        }
        let session = conn
            .authenticate(self.keys.auth(), self.device_ref(), self.now())
            .await?;
        Self::open_stream(session, protocol_version).await
    }

    /// Opens the `Connect` stream on `session`'s connection, with `Hello` as
    /// the first frame.
    async fn open_stream(session: Session, protocol_version: u32) -> Result<Link, NetError> {
        let (tx, frames) = mpsc::channel(64);
        tx.send(pb::ClientFrame {
            frame: Some(Out::Hello(pb::Hello { protocol_version })),
        })
        .await
        .map_err(|_| NetError::Connect("stream closed".into()))?;
        let request = session.request(ReceiverStream::new(frames))?;
        let rx = session
            .conn()
            .messaging()
            .connect(request)
            .await?
            .into_inner();
        Ok(Link { session, tx, rx })
    }

    /// activity-pet: the user's idle age counts from this device's last connect;
    /// bumped on connect, while connected and when a link ends. An absence long
    /// enough to kill the pet stays recorded until [`Self::settle_absence`].
    fn touch_connect(&self) {
        if self.pet_absence().is_some() {
            return;
        }
        if let Err(error) = self.store().touch_pet_connect(crate::pet::ms(self.now())) {
            tracing::debug!(%error, "could not record the connect time");
        }
    }

    /// When the user was last active, if that is long enough ago to kill the pet.
    fn pet_absence(&self) -> Option<i64> {
        let now_ms = crate::pet::ms(self.now());
        let last = self.store().pet_last_connect().ok().flatten()?;
        crate::pet::idle_death_due(last, now_ms).then_some(last)
    }

    /// activity-pet: The pet can die and be chosen again. The server answers a
    /// heartbeat only after it sent everything it held for this device, so by
    /// now the messages of the user's other devices moved the last activity: an
    /// absence that is still long enough was one from every device.
    fn settle_absence(&self) -> Result<(), EngineError> {
        if !self.step.idle() {
            return Ok(());
        }
        let now_ms = crate::pet::ms(self.now());
        if let Some(since) = self.pet_absence() {
            crate::pet::record_inactivity_death(
                self.store(),
                &self.user().to_string(),
                since,
                now_ms,
            )?;
        }
        Ok(self.store().touch_pet_connect(now_ms)?)
    }

    fn drop_link(&mut self, why: &str) {
        if self.link.take().is_none() {
            return;
        }
        self.connected_at = None;
        self.touch_connect();
        tracing::info!(why, "disconnected; reconnecting");
        *self.shared.session.lock() = None;
        self.jobs.iter_mut().for_each(Job::give_up_offline);
        self.step.step(Input::LinkLost);
        if let Some(own) = self.step.own_commit.as_mut() {
            own.job.give_up_offline();
        }
        self.next_attempt = Instant::now() + self.backoff.next_delay();
        self.emit(Event::Connection(ConnectionState::Connecting));
    }

    async fn send(&mut self, frame: Out) -> Result<(), EngineError> {
        let link = self.link.as_mut().ok_or(EngineError::LinkLost)?;
        let envelope = matches!(frame, Out::Envelope(_));
        link.tx
            .send(pb::ClientFrame { frame: Some(frame) })
            .await
            .map_err(|_| EngineError::LinkLost)?;
        if envelope {
            self.step.sent_envelope(Instant::now());
        } else {
            self.step.sent(Instant::now());
        }
        Ok(())
    }

    // device-history-sync: the source and joiner handlers (sealing, opening,
    // merging) and request emission live in `engine::history`.

    async fn ack(&mut self, group_id: &[u8], server_seq: u64) -> Result<(), EngineError> {
        self.send(Out::Ack(pb::Ack {
            group_id: group_id.to_vec(),
            server_seq,
        }))
        .await
    }

    /// manual-presence: Setting your status. The [`crate::Client`] already stored
    /// the user's choice (dirty) before sending this command; the engine tells
    /// the UI and sends `SetPresence` on the stream if connected to a server that
    /// knows presence, clearing the dirty bit. A toggle made while offline stays
    /// dirty and is sent on the next connect ([`Engine::send_pending_presence`]).
    async fn on_set_presence(
        &mut self,
        _status: crate::events::Presence,
    ) -> Result<(), EngineError> {
        self.emit(Event::PresenceChanged { user: None });
        self.send_pending_presence().await
    }

    /// Sends this user's own pending (dirty) presence flag to the server and
    /// clears the dirty bit. Nothing if there is no pending flag, the link is
    /// down, or the server does not know presence (older than version 4).
    async fn send_pending_presence(&mut self) -> Result<(), EngineError> {
        if self.link.is_none()
            || !self
                .shared
                .server_knows_presence
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Ok(());
        }
        let Some(status) = self.store().pending_self_presence()? else {
            return Ok(());
        };
        self.send(Out::SetPresence(pb::SetPresence {
            status: status.wire_value(),
        }))
        .await?;
        self.store().clear_self_presence_dirty()?;
        Ok(())
    }

    /// Heartbeats, liveness, token renewal and the timed checks: the step
    /// decides, this runs its effects.
    async fn on_tick(&mut self) -> Result<(), EngineError> {
        let effects = self.step.step(Input::Tick {
            now: Instant::now(),
        });
        self.run_effects(effects).await?;
        if self.step.idle() && self.games_off_retry_due() {
            self.remove_opted_out()?;
        }
        if self.step.idle() && self.game_sync_retry_due() {
            self.game_sync_pass()?;
        }
        if self.link.is_some()
            && self.step.idle()
            && self.quiet_listed.elapsed() >= QUIET_LIST_INTERVAL
        {
            self.refresh_quiet_devices().await;
        }
        if self.link.is_some()
            && self.step.idle()
            && self.game_setup_checked.elapsed() >= GAME_SETUP_CHECK_INTERVAL
        {
            self.game_setup_checked = Instant::now();
            // A start that waited START_WAIT for users who cannot be added goes
            // now.
            if self.fail_stale_game_setups()? {
                self.flush_outbox().await?;
            }
        }
        self.push_read_state_if_due().await
    }

    /// Renews the session token on the open link. `false` when the link is
    /// gone or the renewal failed (the rest of the tick is skipped).
    async fn renew_token(&mut self) -> bool {
        let Some(link) = self.link.as_ref() else {
            return false;
        };
        let conn = link.session.conn().clone();
        match conn
            .authenticate(self.keys.auth(), self.device_ref(), self.now())
            .await
        {
            Ok(session) => {
                *self.shared.session.lock() = Some(session.clone());
                // Resume the next reconnect with the renewed token.
                self.resume = Some(session.to_resume());
                self.save_resume().await;
                let renew_at = session.renew_at();
                if let Some(link) = self.link.as_mut() {
                    link.session = session;
                }
                self.step.step(Input::Renewed { renew_at });
                tracing::debug!("renewed the session token");
                true
            }
            Err(NetError::Rpc(status)) if status.code() == tonic::Code::PermissionDenied => {
                self.removed();
                false
            }
            Err(error) if error.update_required().is_some() => {
                self.update_required(error.update_required().unwrap_or_default().to_owned());
                false
            }
            Err(error) => {
                tracing::warn!(%error, "token renewal failed");
                self.drop_link("token renewal failed");
                false
            }
        }
    }

    /// Own-leaf rotation, last-resort refresh (decision #4, design D6), linked
    /// devices waiting to be added and wedged groups: reads what the step
    /// needs and runs what it decides.
    async fn timed_checks(&mut self) -> Result<(), EngineError> {
        let wall = self.now();
        let upkeep = if self.step.upkeep_due(wall) {
            self.games_off_pass()?;
            Some(self.upkeep()?)
        } else {
            None
        };
        let local_epochs = self
            .step
            .server_epochs
            .keys()
            .filter_map(|group_id| {
                let epoch = self.group_ref(group_id)?.epoch().as_u64();
                Some((group_id.clone(), epoch))
            })
            .collect();
        let stalled = if self.step.idle() {
            self.stored_stalled()?
        } else {
            Vec::new()
        };
        let effects = self.step.step(Input::Timers(step::Timers {
            now: Instant::now(),
            wall,
            main_id: self.main_id(),
            upkeep,
            local_epochs,
            stalled,
        }));
        self.run_effects(effects).await
    }

    /// The facts of the rotation and last-resort checks.
    fn upkeep(&self) -> Result<step::Upkeep, EngineError> {
        let lobby_pads = self.main_group().is_none_or(mls_group::own_leaf_is_current);
        let lobby = self.store().group()?.map(|row| step::LobbyUpkeep {
            stalled: row.stalled.is_some(),
            own_leaf_updated_at: row.own_leaf_updated_at,
            leaf_pads: lobby_pads,
        });
        let last_resort_uploaded_at = self.store().last_resort_uploaded_at()?;
        let is_admin = self.lobby_admin();
        let lobby_has_server_removes = is_admin
            && self.main_group().is_some_and(|g| {
                crate::membership::has_pending_server_removes(
                    g,
                    mls_group::pi_sender_index(g.extensions(), &self.server),
                )
            });
        let mut dms = Vec::new();
        for dm in self.store().dms()? {
            if !dm.joined || dm.closed_at.is_some() || dm.state.stalled.is_some() {
                continue;
            }
            let has_server_removes = self.side_group(&dm.group_id).is_some_and(|g| {
                crate::membership::has_pending_server_removes(
                    g,
                    mls_group::pi_sender_index(g.extensions(), &self.server),
                )
            });
            let leaf_pads = self
                .side_group(&dm.group_id)
                .is_none_or(mls_group::own_leaf_is_current);
            dms.push(step::DmUpkeep {
                group_id: dm.group_id,
                own_leaf_updated_at: dm.state.own_leaf_updated_at,
                leaf_pads,
                has_server_removes,
            });
        }
        Ok(step::Upkeep {
            jitter: crate::keys::rotation_jitter(),
            lobby,
            last_resort_uploaded_at,
            is_admin,
            lobby_has_server_removes,
            dms,
        })
    }

    /// The stored groups this device waits to be back in, with why: those it was
    /// paused in, and those it stopped following (the lobby and the joined, open
    /// DMs and named groups).
    fn stored_stalled(&self) -> Result<Vec<(Vec<u8>, String)>, EngineError> {
        let mut stalled = self.paused_groups()?;
        if let Some(row) = self.store().group()?
            && let Some(why) = row.stalled
        {
            stalled.push((row.group_id, why));
        }
        for dm in self.store().dms()? {
            if let Some(why) = dm.state.stalled
                && dm.joined
                && dm.closed_at.is_none()
            {
                stalled.push((dm.group_id, why));
            }
        }
        Ok(stalled)
    }

    /// Reads a wedged group's chat and the own messages held in it, for the
    /// step to surface (once each) and ask to be re-added (once per link).
    async fn surface_wedged(
        &mut self,
        group_id: Vec<u8>,
        reason: String,
    ) -> Result<(), EngineError> {
        self.store().wait_to_return(&group_id)?;
        let is_main = self.store().is_main(&group_id)?;
        let chat = if is_main {
            crate::store::MAIN_CHAT
        } else {
            self.store().chat_of(&group_id)?
        };
        let held = self
            .store()
            .outgoing_in_flight()?
            .into_iter()
            .filter(|m| m.chat == chat)
            .map(|m| (m.id, m.msg_id))
            .collect();
        let effects = self.step.step(Input::Surface(step::Surface {
            group_id,
            reason,
            is_main,
            chat,
            held,
        }));
        self.run_effects(effects).await
    }

    /// app-ui: Out-of-sync re-sync affordance. Asks again to be re-added to
    /// every wedged group; with none, to the lobby, as before.
    async fn resync(&mut self) -> Result<(), EngineError> {
        let stalled = self.stored_stalled()?;
        let effects = self.step.step(Input::Resync { stalled });
        self.run_effects(effects).await
    }

    fn can_run_job(&self) -> bool {
        self.unloaded.is_empty()
            && self.step.can_run_job(
                !self.jobs.is_empty(),
                |group_id| self.group_ref(group_id).map(|g| g.epoch().as_u64()),
                |group_id| {
                    self.store()
                        .group_for(group_id)
                        .ok()
                        .flatten()
                        .is_some_and(|row| row.stalled.is_none())
                },
            )
    }

    // --- Frames ---

    async fn on_frame(&mut self, frame: pb::ServerFrame) -> Result<(), EngineError> {
        match frame.frame {
            Some(In::Envelope(envelope)) => self.on_envelope(envelope).await,
            Some(In::SendResult(result)) => self.on_send_result(result).await,
            Some(In::DmClosed(notice)) => {
                self.on_closed(notice.group_id, notice.closed_at, "DM")
                    .await
            }
            Some(In::GroupClosed(notice)) => {
                self.on_closed(notice.group_id, notice.closed_at, "group")
                    .await
            }
            Some(In::ConversationRemoved(notice)) => {
                // message-deletion: Removed-conversation sync. A set, no ack.
                Ok(self.apply_removed(&notice.group_id)?)
            }
            Some(In::MutePrefs(prefs)) => {
                // notification-prefs: Mute preference sync. One snapshot, no
                // ack: the device adopts it wholesale as its complete mute set.
                if self
                    .store()
                    .set_mute_snapshot(&prefs.muted_group_ids, prefs.muted_all)?
                {
                    // game-push: a mute change re-registers the game groups.
                    self.mark_game_push_dirty();
                    self.emit(Event::MutePrefsChanged);
                }
                // channels: Join and leave a channel. The subscription set
                // rides along and is adopted wholesale too.
                let subscribed: Vec<[u8; 16]> = prefs
                    .subscribed_channel_ids
                    .iter()
                    .filter_map(|id| <[u8; 16]>::try_from(id.as_slice()).ok())
                    .collect();
                if self
                    .store()
                    .set_subscription_snapshot(&subscribed, self.now())?
                {
                    self.emit(Event::ChatsChanged);
                }
                Ok(())
            }
            Some(In::HistoryRequest(req)) => self.on_history_request(req).await,
            Some(In::HistoryBundle(bundle)) => self.on_history_bundle(bundle).await,
            Some(In::ReadStateRequest(req)) => self.on_read_state_request(req).await,
            Some(In::ReadStateUpdate(update)) => self.on_read_state_update(update).await,
            Some(In::MembershipUpkeep(upkeep)) => {
                self.on_membership_upkeep(&upkeep);
                Ok(())
            }
            Some(In::GapNotice(notice)) => {
                if let Some(at) = notice.newest_expired_at.as_ref() {
                    let chat = crate::events::ChatId(self.store().chat_of(&notice.group_id)?);
                    self.emit(Event::Gap {
                        newest_expired_at: crate::identity::certificate::from_timestamp(at),
                        chat,
                    });
                }
                Ok(())
            }
            Some(In::LowKeyPackages(low)) => {
                // key-directory: Replenishment signal.
                self.push_job(Job::UploadKeyPackages {
                    remaining: Some(low.remaining),
                });
                Ok(())
            }
            Some(In::RemovedNotice(notice)) if notice.missed_since.is_none() => {
                let effects = self.step.step(Input::PausedUnseen {
                    group_id: notice.group_id,
                });
                self.run_effects(effects).await
            }
            Some(In::RemovedNotice(notice)) => {
                let in_dm = self.store().dm_by_group(&notice.group_id)?.is_some();
                let has_group = in_dm || self.store().group()?.is_some();
                let effects = self.step.step(Input::RemovedNotice(step::RemovedNotice {
                    in_dm,
                    has_group,
                    missed_since: notice
                        .missed_since
                        .as_ref()
                        .map(crate::identity::certificate::from_timestamp),
                    wall: self.now(),
                }));
                self.run_effects(effects).await
            }
            Some(In::RejoinNotice(notice)) => self.on_rejoin_notice(notice).await,
            Some(In::RemovePrompt(prompt)) => {
                match self.device_notice(prompt.group_id, prompt.device) {
                    Some(notice) => {
                        let effects = self.step.step(Input::RemovePrompt(notice));
                        self.run_effects(effects).await
                    }
                    None => Ok(()),
                }
            }
            Some(In::JoinNotice(notice)) => self.on_join_notice(notice).await,
            Some(In::PresenceUpdate(update)) => {
                // manual-presence: Latest value wins. Keep the latest flag per
                // user and tell the UI once when it changes; ignore unknown
                // values and a frame with no user.
                let (Some(user), Some(status)) = (
                    update.user,
                    protocol::presence::Presence::from_wire(update.status),
                ) else {
                    return Ok(());
                };
                let user = UserId::from_pb(&user);
                let updated_at_ms = update.updated_at.as_ref().map_or(0, |ts| {
                    ts.seconds
                        .saturating_mul(1000)
                        .saturating_add(i64::from(ts.nanos) / 1_000_000)
                });
                // own-device-presence: an update about this user themselves (from
                // another of their devices, or the connect snapshot) drives the
                // own-presence flag, not the peer table; the UI learns of it as a
                // PresenceChanged with no user, like a local toggle.
                if user == self.user() {
                    if self.store().apply_self_presence(status, updated_at_ms)? {
                        self.emit(Event::PresenceChanged { user: None });
                    }
                } else if self.store().apply_peer_presence(
                    &user.to_string(),
                    status,
                    updated_at_ms,
                )? {
                    self.emit(Event::PresenceChanged { user: Some(user) });
                }
                Ok(())
            }
            Some(In::Heartbeat(_)) => {
                self.step.step(Input::BacklogRead);
                self.hold_backoff = false;
                self.settle_absence()
            }
            None => Ok(()),
        }
    }

    /// A rejoin notice or remove prompt as data: `None` if it names no
    /// readable device.
    fn device_notice(
        &self,
        group_id: Vec<u8>,
        device: Option<pb::DeviceRef>,
    ) -> Option<step::DeviceNotice> {
        let device = device?;
        let user = device.user_id.as_ref().map(UserId::from_pb)?;
        let device_id = DeviceId::try_from(device.device_id.as_slice()).ok()?;
        let is_dm = self.store().dm_by_group(&group_id).ok().flatten().is_some();
        let chat = self.chat_of(&group_id).ok().flatten();
        let is_admin = self.admin_in(&group_id);
        Some(step::DeviceNotice {
            group_id,
            user,
            device: device_id,
            own_device: self.account.device_id,
            own_user: self.user(),
            is_dm,
            is_admin,
            chat,
        })
    }

    /// The [`ChatId`] of a group this device holds, or `None` if it holds no
    /// chat for it.
    fn chat_of(&self, group_id: &[u8]) -> Result<Option<crate::events::ChatId>, EngineError> {
        if self.store().is_main(group_id)? {
            return Ok(Some(crate::events::ChatId::MAIN));
        }
        Ok(self
            .store()
            .chat_of(group_id)
            .ok()
            .map(crate::events::ChatId))
    }

    /// group-membership: Liveness never ends a membership. Whether the server's
    /// pending Removes in `group` (external sender `server`) target this device's
    /// own leaf: the one server Remove a device refuses to commit.
    pub(super) fn server_removes(
        &self,
        group: &MlsGroup,
        server: Option<u32>,
    ) -> step::ServerRemoves {
        let pending = crate::membership::has_pending_server_removes(group, server);
        let removed: Vec<u32> = crate::membership::server_removed_leaves(group, server)
            .into_iter()
            .map(|leaf| leaf.u32())
            .collect();
        step::server_removes(pending, &removed, group.own_leaf_index().u32())
    }

    /// group-membership: Automatic add of new users; direct-messages: DM
    /// members kept complete.
    async fn on_join_notice(&mut self, notice: pb::JoinNotice) -> Result<(), EngineError> {
        let side = self.side_group(&notice.group_id).is_some();
        let elsewhere = !side
            && !notice.group_id.is_empty()
            && self.main.is_some()
            && !self.is_main(&notice.group_id);
        let may_add = side || self.may_let_in(&notice.claim);
        if elsewhere || !may_add {
            return Ok(());
        }
        let Some(device) = notice.device.as_ref() else {
            return Ok(());
        };
        let Some(user) = device.user_id.as_ref().map(UserId::from_pb) else {
            return Ok(());
        };
        let Ok(device_id) = DeviceId::try_from(device.device_id.as_slice()) else {
            return Ok(());
        };
        let in_lobby = !side
            && self
                .main_group()
                .is_some_and(|g| crate::mls::verify::leaf_of(g, &device_id).is_some());
        if !side && !in_lobby {
            self.note_newcomer(&device_id, &user, &notice)?;
        }
        let effects = self.step.step(Input::JoinNotice(step::JoinNotice {
            group_id: notice.group_id,
            user,
            device: device_id,
            side,
            may_add,
            own_device: self.account.device_id,
            in_lobby,
        }));
        self.run_effects(effects).await
    }

    /// direct-messages: DM closed on user removal. The peer was removed: the
    /// chat keeps its history, read-only; own messages still sending there
    /// fail. Acknowledged with `server_seq` 0 so the server stops telling.
    /// `what` says whether it was a "DM" or a named "group" (multi-group:
    /// Closing a named group).
    async fn on_closed(
        &mut self,
        group_id: Vec<u8>,
        closed_at: Option<prost_types::Timestamp>,
        what: &str,
    ) -> Result<(), EngineError> {
        let closed_by_this_user = what != "DM" && self.admin_in(&group_id);
        let notice = pb::DmClosed {
            group_id,
            closed_at,
        };
        if let Some(dm) = self.store().dm_by_group(&notice.group_id)?
            && dm.closed_at.is_none()
        {
            let at = notice
                .closed_at
                .as_ref()
                .map(crate::identity::certificate::from_timestamp)
                .unwrap_or_else(|| self.now());
            self.store().close_dm(&notice.group_id, at)?;
            self.settle_readds_in(&notice.group_id)?;
            if self.side_group(&notice.group_id).is_some()
                && let Some(mut group) = self.groups.remove(&notice.group_id)
            {
                let _ = group.delete(self.store().mls().storage());
            }
            for message in self.store().outgoing_in_flight()? {
                if message.chat == dm.chat {
                    let reason = format!("the {what} was closed");
                    self.store().mark_failed(message.id, &reason)?;
                    self.emit(Event::SendStatus {
                        id: message.id,
                        status: crate::events::SendStatus::Failed { reason },
                    });
                }
            }
            tracing::info!(what, "a chat was closed");
            // local-notifications: Admin-event notifications. The admin closed it
            // (or removed the peer), so only other users are told.
            if !self.account.is_admin && !closed_by_this_user {
                self.store().add_admin_event(
                    crate::notification::AdminEventKind::Closed,
                    &notice.group_id,
                    self.now(),
                )?;
            }
            self.emit(Event::ChatsChanged);
        }
        self.ack(&notice.group_id, 0).await
    }

    /// One envelope from the stream, in order. If it cannot be processed (a
    /// store error, a failed merge), nothing after it is processed or acked: the
    /// link drops and the server delivers it again; the step decides when the
    /// group stalls instead (client-runtime: No envelope is skipped). A failed key
    /// lookup never counts towards that.
    async fn on_envelope(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        // admin-recovery: Admin re-key forces peer re-trust.
        let welcome = Sequenced::kind(&envelope) == EnvelopeKind::Welcome;
        match self.held_back(&envelope, welcome).await {
            Ok(true) => Ok(()),
            Ok(false) => self.apply_envelope(envelope).await,
            Err(error) => Err(self.not_processed(error)),
        }
    }

    /// client-runtime: No envelope is skipped. An envelope was neither stored nor
    /// recorded as refused: whatever the error, the link drops, so that nothing
    /// after it is acknowledged, and the next waits grow.
    fn not_processed(&mut self, error: EngineError) -> EngineError {
        match error {
            EngineError::LinkLost | EngineError::Lookup(_) => error,
            error => {
                tracing::warn!(%error, "an envelope is not processed; reconnecting");
                self.hold_backoff = true;
                EngineError::LinkLost
            }
        }
    }

    async fn apply_envelope(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let group_id = envelope.group_id.clone();
        let server_seq = envelope.server_seq;
        let welcome = Sequenced::kind(&envelope) == EnvelopeKind::Welcome;
        // game-push: a commit or Welcome may open the gate (every leaf lists
        // 0xF0A8), so registrations are re-checked after it.
        if welcome || Sequenced::kind(&envelope) == EnvelopeKind::Commit {
            self.mark_game_push_dirty();
        }
        self.store().mls().clear_fault();
        let outcome = match self.on_envelope_inner(envelope).await {
            Ok(()) => Ok(()),
            Err(error @ (EngineError::LinkLost | EngineError::Lookup(_))) => return Err(error),
            Err(error) => {
                self.hold_backoff = true;
                Err(self.failure(&error))
            }
        };
        let effects = self.step.step(Input::Applied {
            group_id,
            server_seq,
            welcome,
            outcome,
        });
        match self.run_effects(effects).await {
            Ok(()) => Ok(()),
            Err(error) => Err(self.not_processed(error)),
        }
    }

    async fn on_envelope_inner(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let group = self
            .store()
            .group_for(&envelope.group_id)?
            .map(|row| step::GroupRow {
                processed_seq: row.processed_seq,
                stalled: row.stalled.is_some(),
            });
        let effects = self.step.step(Input::Envelope { envelope, group });
        self.run_effects(effects).await
    }

    /// A commit, proposal or application message the step routed here.
    async fn process(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        self.load_missing()?;
        match Sequenced::kind(&envelope) {
            EnvelopeKind::Commit => self.on_commit(envelope).await,
            EnvelopeKind::Proposal => self.on_proposal(envelope).await,
            EnvelopeKind::Application => self.on_application(envelope).await,
            EnvelopeKind::Welcome | EnvelopeKind::Other => self.skip(&envelope).await,
        }
    }

    /// Records an envelope as processed and acknowledges it.
    async fn skip(&mut self, envelope: &pb::Envelope) -> Result<(), EngineError> {
        self.store()
            .set_processed_seq_in(&envelope.group_id, envelope.server_seq)?;
        self.ack(&envelope.group_id, envelope.server_seq).await
    }

    /// Envelopes held while an own commit waited, in order.
    async fn process_deferred(&mut self) -> Result<(), EngineError> {
        if self.step.draining {
            return Ok(());
        }
        self.step.draining = true;
        let mut result = Ok(());
        while self
            .step
            .own_commit
            .as_ref()
            .is_none_or(|own| own.accepted.is_some())
        {
            let Some(envelope) = self.step.deferred.pop_front() else {
                break;
            };
            result = Box::pin(self.on_envelope(envelope)).await;
            if result.is_err() {
                break;
            }
        }
        self.step.draining = false;
        result
    }

    fn reload_group(&mut self) -> Result<(), EngineError> {
        if let Some(old) = self.main.take() {
            self.groups.remove(&old);
        }
        if let Some(row) = self.store().group()?
            && let Some(group) = mls_group::load(self.store().mls(), &row.group_id)?
        {
            self.groups.insert(row.group_id.clone(), group);
            self.main = Some(row.group_id);
        }
        Ok(())
    }

    fn parse(bytes: &[u8]) -> Option<ProtocolMessage> {
        MlsMessageIn::tls_deserialize_exact(bytes)
            .ok()?
            .try_into_protocol_message()
            .ok()
    }

    /// This device stops following the group: it refused something the server
    /// sequenced.
    async fn stall(&mut self, envelope: &pb::Envelope, why: String) -> Result<(), EngineError> {
        let stored = why.clone();
        self.stall_as(envelope, why, &stored).await
    }

    /// [`Engine::stall`] on a commit a rule forbids. The server let it in, so the
    /// group's state holds it: this device does not return into that state by
    /// itself, only when a member adds it back.
    async fn refuse_commit(
        &mut self,
        envelope: &pb::Envelope,
        why: String,
    ) -> Result<(), EngineError> {
        let stored = step::rejoin::refusal(&why);
        self.stall_as(envelope, why, &stored).await
    }

    async fn stall_as(
        &mut self,
        envelope: &pb::Envelope,
        why: String,
        stored: &str,
    ) -> Result<(), EngineError> {
        tracing::warn!(server_seq = envelope.server_seq, why = %why, "refused a commit");
        self.store().transaction(|| {
            self.store().set_stalled_in(&envelope.group_id, stored)?;
            self.store()
                .set_processed_seq_in(&envelope.group_id, envelope.server_seq)
        })?;
        self.emit(Event::CommitRefused { reason: why });
        self.ack(&envelope.group_id, envelope.server_seq).await
    }

    /// A commit from another member: check it, then merge it.
    async fn on_commit(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let Some(mut group) = self.take_group(&envelope.group_id) else {
            return self
                .stall(&envelope, "a commit arrived but no group is loaded".into())
                .await;
        };
        let result = self.on_commit_in(&mut group, &envelope).await;
        if self.group_ref(&envelope.group_id).is_none() {
            self.put_group(group);
        }
        if let Err(EngineError::Store(_) | EngineError::Mls(_)) = &result {
            self.reload_group_in(&envelope.group_id);
        }
        result?;
        if self.is_main(&envelope.group_id) {
            self.requeue_waiting_adds();
            self.record_removals();
            self.settle_badges().await;
        }
        self.drop_old_device_names()
    }

    async fn on_commit_in(
        &mut self,
        group: &mut MlsGroup,
        envelope: &pb::Envelope,
    ) -> Result<(), EngineError> {
        let Some(message) = Self::parse(&envelope.ciphertext) else {
            return self.stall(envelope, "a commit does not parse".into()).await;
        };
        if group.pending_commit().is_some() {
            group
                .clear_pending_commit(self.store().mls().storage())
                .map_err(|e| MlsError::new("clearing a pending commit", e))?;
        }
        let processed = match group.process_message(self.store().mls(), message) {
            Ok(processed) => processed,
            Err(error) => {
                if let Some(fault) = self.store().mls().fault() {
                    return Err(fault.into());
                }
                return self
                    .stall(
                        envelope,
                        format!("a commit could not be processed: {error}"),
                    )
                    .await;
            }
        };
        let committer = match *processed.sender() {
            Sender::Member(committer) => Some(committer),
            Sender::NewMemberCommit => None,
            _ => {
                return self
                    .stall(envelope, "a commit from a non-member".into())
                    .await;
            }
        };
        let authenticated_data = processed.aad().to_vec();
        let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
            return self
                .stall(envelope, "a COMMIT envelope without a commit".into())
                .await;
        };
        // self-rejoin: Who may rejoin. An external commit brings its own device.
        let returning = match committer {
            Some(_) => None,
            None => crate::mls::rejoin::returning_device(&staged),
        };
        // invite-proof: Every device checks the proof itself. Whom it lets in has
        // the key the claim names, whatever the server says.
        let carried = crate::mls::invited::carried_by(
            group,
            &staged,
            &authenticated_data,
            &self.account.server_id,
        );
        let invited = carried.as_ref().and_then(|carried| {
            let user = UserId::parse(carried.invited.user())?;
            Some((user, carried.invited.identity_public_key().to_vec()))
        });
        let needed = verify::users_in_commit(&staged)
            .into_keys()
            .chain(returning.iter().map(|(user, _)| user.clone()))
            .filter(|user| invited.as_ref().is_none_or(|(invited, _)| invited != user));
        let mut pinned = self.resolve_users(needed).await?;
        let server_index = mls_group::home_sender_index(group.extensions(), &self.server);
        // key-directory: Clients verify the identity chain. An admin commit
        // that adds a device certified by a user's new identity key (a reset
        // user) is accepted once the server confirms the new key; the key is
        // re-pinned and the UI warned. From anyone else it is refused.
        let mut repinned: Vec<(UserId, Vec<u8>)> = Vec::new();
        let mut first_seen: Option<(UserId, Vec<u8>)> = None;
        if let Some((user, key)) = invited {
            match self.store().pinned_identity_key(&user.to_string())? {
                Some(known) if known.key == key => {}
                Some(_) => repinned.push((user.clone(), key.clone())),
                None => first_seen = Some((user.clone(), key.clone())),
            }
            pinned.insert(user, key);
        }
        let member_users: Vec<UserId> = verify::members(group)
            .into_iter()
            .map(|(_, claim)| claim.claimed.user)
            .collect();
        let mut classes = self.classes_of(pinned.keys().chain(&member_users));
        // Whom a valid proof lets in is a person, whatever class the server told
        // this device alone: every member must reach the same answer.
        if let Some(user) = carried
            .as_ref()
            .and_then(|c| UserId::parse(c.invited.user()))
        {
            classes.insert(user, AccountClass::User);
        }
        let class = |user: &UserId| classes.get(user).copied().unwrap_or(AccountClass::User);
        let parent = self.parent_facts(&envelope.group_id);
        let is_parent_member =
            |user: &str| parent.as_ref().is_some_and(|p| p.members.contains(user));
        let games_off_users: BTreeSet<String> = parent
            .as_ref()
            .map(|p| {
                p.members
                    .iter()
                    .filter(|user| UserId::parse(user).is_some_and(|u| self.user_games_off(&u)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let games_off = |user: &str| games_off_users.contains(user);
        let hidden = parent.as_ref().map(|p| verify::HiddenParent {
            parent: p.rule_for_check(),
            parent_admins: &p.admins,
            is_parent_member: &is_parent_member,
            referee: p.referee.as_deref(),
            games_off: &games_off,
        });
        let rule = match (&hidden, &carried) {
            (Some(hidden), _) => verify::CommitRule::Hidden(hidden),
            (None, Some(carried)) => verify::CommitRule::Invited(&carried.invited),
            (None, None) => verify::CommitRule::Group,
        };
        let review = loop {
            let key_of = |user: &UserId| pinned.get(user).cloned();
            let review = match committer {
                Some(committer) => verify::review_commit(
                    group,
                    &staged,
                    committer,
                    server_index,
                    &key_of,
                    &class,
                    rule,
                ),
                None => crate::mls::rejoin::review_external_commit(group, &staged, &key_of, &class),
            };
            let problem = match review {
                Ok(review) => break review,
                Err(problem) => problem,
            };
            let user = committer
                .and_then(|committer| verify::key_lookup_allowed(group, committer, &problem))
                .filter(|user| !repinned.iter().any(|(done, _)| done == user));
            let new_key = match user {
                Some(user) => self
                    .changed_identity_key(&user)
                    .await?
                    .map(|key| (user, key)),
                None => None,
            };
            let Some((user, key)) = new_key else {
                self.note_key_change(&problem).await;
                return self.refuse_commit(envelope, problem.to_string()).await;
            };
            tracing::info!(user = %user, "an admin commit uses a new identity key; checking it");
            pinned.insert(user.clone(), key.clone());
            repinned.push((user, key));
        };
        let seq = envelope.server_seq;
        let now = self.now();
        let by = match committer {
            Some(committer) => verify::member_claim(group, committer)
                .ok()
                .map(|claim| claim.claimed.user),
            None => returning.map(|(user, _)| user),
        };
        let admins_before = mls_group::admin_set(group.extensions());
        let game_chat = self.chat_of_game_group(group)?;
        let is_lobby =
            mls_group::kind_of(group.extensions()) == protocol::group_membership::GroupKind::System;
        let inviters_before = crate::mls::invited::inviter_list(group.extensions());
        let merged = self.store().transaction(|| -> Result<_, EngineError> {
            for (user, key) in &repinned {
                self.take_key(user, key, now)?;
            }
            if let Some((user, key)) = &first_seen {
                self.store().pin_identity_key(&user.to_string(), key, now)?;
            }
            group
                .merge_staged_commit(self.store().mls(), *staged)
                .map_err(|e| MlsError::new("merging a commit", e))?;
            self.store().set_processed_seq_in(&envelope.group_id, seq)?;
            let events = if is_lobby {
                admission::note_lobby_merge(
                    self.store(),
                    &self.account,
                    (inviters_before.as_ref(), group),
                    &review,
                    carried.as_ref(),
                    false,
                    now,
                )?
            } else {
                Vec::new()
            };
            let left_games = match game_chat {
                Some(chat)
                    if record_game_removals(
                        self.store(),
                        chat,
                        group,
                        &review.evicted_users(),
                        seq,
                    )? =>
                {
                    Some(chat)
                }
                _ => None,
            };
            Ok((
                automatic_changes(self.store(), &review, now)?,
                events,
                left_games,
            ))
        });
        let (automatic, events, left_games) = match merged {
            Ok(merged) => merged,
            Err(error) => return Err(error),
        };
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        events.into_iter().for_each(|event| self.emit(event));
        tracing::info!(
            server_seq = seq,
            epoch = group.epoch().as_u64(),
            added = review.added.len(),
            removed = review.removed.len(),
            paused = review.paused.len(),
            external = committer.is_none(),
            "merged a commit"
        );
        let kind = mls_group::kind_of(group.extensions());
        // admin-roles: a changed admin set changes what the app offers.
        if mls_group::admin_set(group.extensions()) != admins_before {
            self.emit(Event::ChatsChanged);
        }
        if let Some(chat) = left_games {
            self.game_removals_recorded(chat)?;
        }
        if review.self_removed && review.paused.is_empty() {
            self.settle_readds_in(&envelope.group_id)?;
        } else {
            self.settle_readds(group)?;
        }
        let mut merged = self.merged(
            &envelope.group_id,
            kind != protocol::group_membership::GroupKind::System,
            mls_group::kind_named_like(kind),
            review,
            by,
            automatic,
        );
        // The group is out of `self.groups` while it is processed.
        merged.is_admin = match self.manages_hidden(&envelope.group_id) {
            Some(manages) => manages,
            None => mls_group::is_admin_of(group.extensions(), &self.user().to_string()),
        };
        let effects = self.step.step(Input::CommitMerged(merged));
        self.run_effects(effects).await?;
        self.ack(&envelope.group_id, seq).await?;
        // hidden-game-groups: The system keeps the game group in sync, after
        // any commit in a chat or its game group.
        self.after_membership_change()
    }

    /// A proposal (the server's inactivity Removes): store it so the next commit
    /// includes it.
    async fn on_proposal(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let server = self.server.clone();
        let is_admin = self.admin_in(&envelope.group_id);
        let is_dm = self.side_group(&envelope.group_id).is_some_and(|g| {
            mls_group::kind_of(g.extensions()) == protocol::group_membership::GroupKind::Dm
        });
        let Some(group) = self.groups.get_mut(&envelope.group_id) else {
            return self.ack(&envelope.group_id, seq).await;
        };
        let store = Arc::clone(&self.shared.store);
        let outcome = store.transaction(|| -> Result<bool, EngineError> {
            let mut from_server = false;
            if let Some(message) = Self::parse(&envelope.ciphertext) {
                match group.process_message(store.mls(), message) {
                    Ok(processed) => {
                        let server_index = mls_group::pi_sender_index(group.extensions(), &server);
                        from_server = matches!(processed.sender(), Sender::External(index)
                            if server_index.is_some_and(|p| *index == SenderExtensionIndex::new(p)));
                        if let ProcessedMessageContent::ProposalMessage(proposal) =
                            processed.into_content()
                        {
                            group
                                .store_pending_proposal(store.mls().storage(), *proposal)
                                .map_err(|e| MlsError::new("storing a proposal", e))?;
                        }
                    }
                    // A proposal for an epoch this device has left (its own
                    // commit moved on) has nothing left to do.
                    Err(error) => {
                        if let Some(fault) = store.mls().fault() {
                            return Err(fault.into());
                        }
                        tracing::debug!(%error, "skipped a proposal");
                    }
                }
            }
            store.set_processed_seq_in(&envelope.group_id, seq)?;
            Ok(from_server)
        });
        self.resume_readds(&envelope.group_id);
        let from_server = match outcome {
            Ok(from_server) => from_server,
            Err(error) => {
                self.reload_group_in(&envelope.group_id);
                return Err(error);
            }
        };
        let effects = self.step.step(Input::ProposalStored {
            group_id: envelope.group_id,
            server_seq: seq,
            from_server,
            is_dm,
            is_admin,
        });
        self.run_effects(effects).await
    }

    /// An application message: decrypt and store it before the ack, then
    /// tell the UI (client-runtime: Local message store; Events in order).
    async fn on_application(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let store = Arc::clone(&self.shared.store);
        let now = self.shared.clock.now();
        let own_user = UserId::new(
            self.account.username.clone(),
            self.account.server_id.clone(),
        );
        let Some(group) = self.groups.get_mut(&envelope.group_id) else {
            return self.ack(&envelope.group_id, seq).await;
        };
        // group-membership: Orphaned device self-recovery. Delivery is in order
        // and the server sequences a message only in the group's current epoch,
        // so a message at another epoch means this device missed a commit (or
        // forked): it cannot follow this group until re-added.
        let local_epoch = group.epoch().as_u64();
        let wrong_epoch = envelope.epoch != local_epoch;
        let admins = mls_group::admin_set(group.extensions());
        let hidden = self.hidden_context(&envelope.group_id);
        let Some(group) = self.groups.get_mut(&envelope.group_id) else {
            return self.ack(&envelope.group_id, seq).await;
        };
        // client-runtime: Deleted media is wiped from the cache. A group/lobby
        // media delete sets this to the blob to erase; the wipe runs after the
        // transaction commits (the media cache takes the store's writer lock,
        // which the transaction already holds).
        let mut wipe_media: Option<Vec<u8>> = None;
        let result = store.transaction(|| -> Result<_, EngineError> {
            let received = crate::messaging::receive_application(
                &store,
                group,
                &envelope,
                &crate::messaging::Receiving {
                    admins: admins.as_deref(),
                    own_user: &own_user,
                    now,
                    hidden: &hidden,
                },
                &mut wipe_media,
            )?;
            store.set_processed_seq_in(&envelope.group_id, seq)?;
            Ok(received)
        });
        let received = match result {
            Ok(received) => received,
            Err(error) => {
                self.reload_group_in(&envelope.group_id);
                return Err(error);
            }
        };
        if let Some(blob_id) = wipe_media {
            self.wipe_cached_media(&store, &blob_id)?;
        }
        if wrong_epoch {
            self.step.mark_wedged(
                &envelope.group_id,
                format!(
                    "a message at epoch {} while this device is at {local_epoch}",
                    envelope.epoch
                ),
            );
        }
        let mut sync_facts = false;
        match &received {
            crate::messaging::Received::GameGroupRequest { group_id } => {
                self.on_game_group_request(group_id)?;
            }
            crate::messaging::Received::GameGroupLinked { .. } => sync_facts = true,
            crate::messaging::Received::VyrdsAnswer {
                group_id,
                answer,
                message,
                seq,
            } => {
                self.on_vyrds_answer(group_id, answer, *message, *seq)?;
            }
            _ => {}
        }
        let games_off_facts = sync_facts
            || match &received {
                crate::messaging::Received::Profile { .. }
                | crate::messaging::Received::GamePushChanged
                | crate::messaging::Received::VyrdsAnswer { .. }
                | crate::messaging::Received::GameUpdated { .. } => true,
                crate::messaging::Received::Message(message) => {
                    matches!(message.body, crate::events::MessageBody::Game { .. })
                }
                _ => false,
            };
        self.emit_received(received);
        if games_off_facts {
            self.games_off_pass()?;
        }
        self.ack(&envelope.group_id, seq).await
    }

    /// A Welcome: check every leaf, then join (replacing an old group after
    /// a re-add).
    async fn on_welcome(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let welcome = match MlsMessageIn::tls_deserialize_exact(envelope.ciphertext.as_slice())
            .map(MlsMessageIn::extract)
        {
            Ok(MlsMessageBodyIn::Welcome(welcome)) => welcome,
            _ => {
                tracing::warn!(server_seq = seq, "a WELCOME envelope without a Welcome");
                return self.ack(&envelope.group_id, seq).await;
            }
        };
        let opened = match OpenedWelcome::open(self.store(), welcome) {
            Ok(opened) => opened,
            Err(OpenError::Store(error)) => return Err(error.into()),
            Err(OpenError::Unusable(why)) => return self.unusable_welcome(&envelope, &why).await,
        };
        let staged = opened.staged();
        // invite-proof: The joiner checks who lets it in.
        if staged.group_context().group_id().as_slice() != envelope.group_id
            || !self.may_replace(staged)?
        {
            tracing::warn!(
                server_seq = seq,
                "refused a Welcome in place of another group"
            );
            opened.use_up(self.store().mls())?;
            if self.side_group(&envelope.group_id).is_some() {
                return self
                    .unusable_welcome(&envelope, "nobody known signed it")
                    .await;
            }
            return self.ack(&envelope.group_id, seq).await;
        }
        let extensions = staged.group_context().extensions();
        if mls_group::kind_of(extensions) == protocol::group_membership::GroupKind::System {
            match self.lobby_welcome_signer(staged).await? {
                WelcomeSigner::Trusted => {}
                WelcomeSigner::Changed(user, key) => {
                    return self.hold_lobby(&envelope, user, &key, true).await;
                }
                WelcomeSigner::Unknown => {
                    opened.use_up(self.store().mls())?;
                    return self.refuse_lobby(&envelope).await;
                }
            }
            if let Some((user, key)) = self.changed_owner(staged).await? {
                return self.hold_lobby(&envelope, user, &key, true).await;
            }
        } else if (mls_group::kind_of(extensions) == protocol::group_membership::GroupKind::Dm
            || !self.signer_vouches_for_keys(staged)?)
            && let Some((user, key)) = self.changed_owner(staged).await?
        {
            return self.hold_lobby(&envelope, user, &key, false).await;
        }
        // change `dms`: a DM's Welcome names its two users instead of an
        // admin.
        let group_kind = mls_group::kind_of(staged.group_context().extensions());
        let is_dm = group_kind == protocol::group_membership::GroupKind::Dm;
        let is_named = mls_group::kind_named_like(group_kind);
        let dm_peer: Option<UserId>;
        let needed = verify::users_in_welcome(staged.members());
        let mut pinned = self.resolve_users(needed.into_keys()).await?;
        // key-directory: Clients verify the identity chain. A leaf that does
        // not verify against its user's pinned key (a user reset while this
        // device was away) is checked again with the key the server has now,
        // whoever signed the Welcome; the server vouches for every key a device
        // first sees in a Welcome anyway (owner 2026-11-11, task 6.4).
        // Whom the signer cannot vouch for keeps their pinned key.
        let takes_new_keys = self.signer_vouches_for_keys(staged)?;
        let mut repinned: Vec<(UserId, Vec<u8>)> = Vec::new();
        let classes = self.classes_of(pinned.keys());
        let class = |user: &UserId| classes.get(user).copied().unwrap_or(AccountClass::User);
        loop {
            let checked = if is_dm {
                verify::check_dm_welcome(
                    staged.members(),
                    staged.group_context().extensions(),
                    &self.user(),
                    &|user| pinned.get(user).cloned(),
                    &class,
                )
                .map(Some)
            } else {
                verify::check_welcome(
                    staged.members(),
                    staged.group_context().extensions(),
                    &|user| pinned.get(user).cloned(),
                    &class,
                )
                .map(|()| None)
            };
            let problem = match checked {
                Ok(peer) => {
                    dm_peer = peer;
                    break;
                }
                Err(problem) => problem,
            };
            let user = verify::welcome_key_lookup(&problem)
                .filter(|_| takes_new_keys)
                .filter(|user| !repinned.iter().any(|(done, _)| done == user));
            let new_key = match user {
                Some(user) if is_named => self
                    .changed_identity_key(&user)
                    .await?
                    .map(|key| (user, key)),
                Some(user) => self.key_to_take(&user).await?.map(|key| (user, key)),
                None => None,
            };
            let Some((user, key)) = new_key else {
                self.note_key_change(&problem).await;
                opened.use_up(self.store().mls())?;
                tracing::warn!(server_seq = seq, %problem, "refused a Welcome");
                let effects = self.step.step(Input::WelcomeUnusable {
                    group_id: envelope.group_id,
                    server_seq: seq,
                    reason: problem.to_string(),
                    kind: Some(group_kind),
                });
                return self.run_effects(effects).await;
            };
            tracing::info!(user = %user, "a Welcome uses a new identity key; checking it");
            pinned.insert(user.clone(), key.clone());
            repinned.push((user, key));
        }
        self.store().end_held_lobby(&envelope.group_id)?;
        if let Some(peer) = dm_peer {
            return self.join_dm(&envelope, opened, peer, repinned).await;
        }
        if is_named {
            return self.join_named(&envelope, opened, repinned).await;
        }
        let rejoined = self.store().group()?.is_some();
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let joined = store.transaction(|| -> Result<MlsGroup, EngineError> {
            for (user, key) in &repinned {
                store.repin_identity_key(&user.to_string(), key, now)?;
            }
            let group = opened.join(store.mls())?;
            store.set_group(group.group_id().as_slice(), now, seq)?;
            store.set_processed_seq(seq)?;
            store.end_waiting_return(group.group_id().as_slice())?;
            admission::note_joined_lobby(&store, &group, now)?;
            Ok(group)
        });
        match joined {
            Ok(group) => {
                tracing::info!(
                    server_seq = seq,
                    epoch = group.epoch().as_u64(),
                    "joined the group"
                );
                let newcomers = self.people_joined_meanwhile(&group)?;
                self.set_main(group);
                self.requeue_waiting_adds();
                newcomers.into_iter().for_each(|event| self.emit(event));
            }
            Err(error) => {
                self.reload_group_in(&envelope.group_id);
                return Err(error);
            }
        }
        // Re-synced: the wedge is cleared (group-membership: Orphaned device
        // self-recovery); the held messages flush in the new epoch.
        let effects = self.step.step(Input::Joined(step::Joined {
            group_id: envelope.group_id,
            server_seq: seq,
            kind: step::JoinedKind::Lobby { rejoined },
            repinned: repinned.into_iter().map(|(user, _)| user).collect(),
        }));
        self.run_effects(effects).await
    }

    async fn unusable_welcome(
        &mut self,
        envelope: &pb::Envelope,
        why: &str,
    ) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        tracing::warn!(server_seq = seq, %why, "cannot use a Welcome");
        let effects = self.step.step(Input::WelcomeUnusable {
            group_id: envelope.group_id.clone(),
            server_seq: seq,
            reason: format!("a Welcome could not be used: {why}"),
            kind: None,
        });
        self.run_effects(effects).await
    }

    /// Joins a DM from its checked Welcome (direct-messages: Several groups
    /// in the core): only this DM's state changes, the main group's stays.
    async fn join_dm(
        &mut self,
        envelope: &pb::Envelope,
        opened: OpenedWelcome,
        peer: UserId,
        repinned: Vec<(UserId, Vec<u8>)>,
    ) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let joined = store.transaction(|| -> Result<MlsGroup, EngineError> {
            for (user, key) in &repinned {
                store.repin_identity_key(&user.to_string(), key, now)?;
            }
            let group = opened.join(store.mls())?;
            store.set_dm_joined(group.group_id().as_slice(), &peer.to_string(), now, seq)?;
            store.end_waiting_return(group.group_id().as_slice())?;
            Ok(group)
        });
        let group = match joined {
            Ok(group) => group,
            Err(error) => {
                self.reload_group_in(&envelope.group_id);
                return Err(error);
            }
        };
        tracing::info!(
            server_seq = seq,
            epoch = group.epoch().as_u64(),
            "joined a DM"
        );
        self.groups
            .insert(group.group_id().as_slice().to_vec(), group);
        let effects = self.step.step(Input::Joined(step::Joined {
            group_id: envelope.group_id.clone(),
            server_seq: seq,
            kind: step::JoinedKind::Dm,
            repinned: repinned.into_iter().map(|(user, _)| user).collect(),
        }));
        self.run_effects(effects).await
    }

    /// Joins a named group from its checked Welcome (multi-group: Named group
    /// membership): only this group's state changes, the lobby's stays.
    async fn join_named(
        &mut self,
        envelope: &pb::Envelope,
        opened: OpenedWelcome,
        repinned: Vec<(UserId, Vec<u8>)>,
    ) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let joined = store.transaction(|| -> Result<MlsGroup, EngineError> {
            for (user, key) in &repinned {
                self.take_key(user, key, now)?;
            }
            let group = opened.join(store.mls())?;
            // A game group is a named group carrying the game marker 0xF0A4
            // (game-referee D5); record the game flag so the referee recognises it.
            // The channels group carries 0xF0A5 (channels: The channels group).
            if mls_group::is_channels(group.extensions()) {
                store.set_channels_group_joined(group.group_id().as_slice(), now, seq)?;
            } else if mls_group::is_game(group.extensions()) {
                store.set_game_joined(group.group_id().as_slice(), now, seq)?;
                store.vyrds_returned(group.group_id().as_slice())?;
            } else {
                store.set_named_joined(group.group_id().as_slice(), now, seq)?;
            }
            store.end_waiting_return(group.group_id().as_slice())?;
            Ok(group)
        });
        let group = match joined {
            Ok(group) => group,
            Err(error) => {
                self.reload_group_in(&envelope.group_id);
                return Err(error);
            }
        };
        tracing::info!(
            server_seq = seq,
            epoch = group.epoch().as_u64(),
            "joined a named group"
        );
        let channels = mls_group::is_channels(group.extensions());
        let newcomers = self.people_joined_meanwhile(&group)?;
        self.groups
            .insert(group.group_id().as_slice().to_vec(), group);
        newcomers.into_iter().for_each(|event| self.emit(event));
        let effects = self.step.step(Input::Joined(step::Joined {
            group_id: envelope.group_id.clone(),
            server_seq: seq,
            kind: step::JoinedKind::Named { channels },
            repinned: repinned.into_iter().map(|(user, _)| user).collect(),
        }));
        self.run_effects(effects).await
    }

    /// multi-group: an admin device re-sends the named group's name and
    /// channel directory so devices just added learn them (message-content:
    /// Group settings travel encrypted).
    fn resend_named_state(&self, group_id: &[u8]) {
        if let Err(error) = self.resend_named_name(group_id) {
            tracing::error!(%error, "cannot queue the re-send of a group's name");
        }
        if let Err(error) = self.resend_channel_directory(group_id) {
            tracing::error!(%error, "cannot queue the re-send of the channel directory");
        }
        // hidden-game-groups: devices just added to a hidden game group learn
        // its chat and its referee.
        if let Err(error) = self.queue_hidden_settings(group_id) {
            tracing::error!(%error, "cannot queue a game group's settings");
        }
    }

    /// A merged commit's review as data for the step.
    fn merged(
        &self,
        group_id: &[u8],
        side: bool,
        named_like: bool,
        review: verify::CommitReview,
        by: Option<UserId>,
        automatic: Vec<Member>,
    ) -> step::Merged {
        let stayed = review.stayed();
        step::Merged {
            group_id: group_id.to_vec(),
            side,
            named_like,
            added: review.added,
            removed: review.removed,
            by,
            automatic,
            stayed,
            own_user: self.user(),
            own_device: self.account.device_id,
            is_admin: self.admin_in(group_id),
        }
    }

    // --- Identity keys (key-directory: Clients verify the identity chain) ---

    /// The pinned identity key of each user, pinning on first sight with a
    /// key looked up with `Keys.GetIdentityKeys` (key-directory: Identity key
    /// lookup; design D5 clarification "Learning identity keys"). A user the
    /// server knows no key for is left out; a lookup it did not answer fails.
    async fn resolve_users(
        &self,
        users: impl IntoIterator<Item = UserId>,
    ) -> Result<BTreeMap<UserId, Vec<u8>>, EngineError> {
        let mut keys = BTreeMap::new();
        let mut unknown = Vec::new();
        for user in users {
            match self.store().pinned_identity_key(&user.to_string())? {
                Some(pinned) => {
                    keys.insert(user, pinned.key);
                }
                None => unknown.push(user),
            }
        }
        if unknown.is_empty() {
            return Ok(keys);
        }
        let looked_up = match self.session() {
            Ok(session) => crate::keys::identity_keys(&session, &unknown).await,
            Err(error) => return Err(error),
        };
        match looked_up {
            Ok(found) => {
                for (user, (key, class)) in found {
                    if self
                        .store()
                        .pin_identity(&user.to_string(), &key, class, self.now())?
                        == PinOutcome::Pinned
                    {
                        keys.insert(user, key);
                    }
                }
            }
            Err(error) => return Err(EngineError::Lookup(error)),
        }
        Ok(keys)
    }

    /// The identity key the server has now for `user`, if it differs from the
    /// pinned one. A served account class that differs from the pinned one is
    /// never taken this way (service-accounts: a class flip is a changed
    /// identity, which only the user accepts).
    async fn changed_identity_key(&self, user: &UserId) -> Result<Option<Vec<u8>>, EngineError> {
        let session = self.session()?;
        let found = crate::keys::identity_keys(&session, std::slice::from_ref(user))
            .await
            .map_err(EngineError::Lookup)?;
        let Some((key, class)) = found.get(user).cloned() else {
            return Ok(None);
        };
        let Some(pinned) = self.store().pinned_identity_key(&user.to_string())? else {
            return Ok(None);
        };
        if protocol::service_accounts::class_conflict(pinned.class, class) {
            if let PinOutcome::Changed =
                self.store()
                    .pin_identity(&user.to_string(), &key, class, self.now())?
            {
                self.identity_key_changed(user.clone());
            }
            return Ok(None);
        }
        Ok((pinned.key != key).then_some(key))
    }

    /// [`Engine::changed_identity_key`], if this device may take it over without
    /// asking. Never the owner's: whose lobby this device follows rests on it, so
    /// it changes only after the user compared the safety number (admin-recovery:
    /// Admin re-key forces peer re-trust).
    async fn key_to_take(&self, user: &UserId) -> Result<Option<Vec<u8>>, EngineError> {
        if self.only_user_changes_key(user) {
            return Ok(None);
        }
        self.changed_identity_key(user).await
    }

    fn only_user_changes_key(&self, user: &UserId) -> bool {
        self.checks_lobby_signers().unwrap_or(true)
            && self
                .owner_user()
                .map_or(true, |owner| owner.as_ref() == Some(user))
    }

    /// Records the new key `user` has in a group this device follows. The owner's
    /// only waits for the comparison: the group goes on, the pinned key stays.
    fn take_key(&self, user: &UserId, key: &[u8], now: SystemTime) -> Result<(), StoreError> {
        let name = user.to_string();
        if self.only_user_changes_key(user) {
            self.store().pin_identity_key(&name, key, now)?;
        } else {
            self.store().repin_identity_key(&name, key, now)?;
        }
        Ok(())
    }

    /// After a certificate failed against a pinned key in something this
    /// device refuses, checks whether the user's key changed and, if so,
    /// keeps the new key as pending and warns the UI.
    async fn note_key_change(&self, problem: &LeafProblem) {
        let LeafProblem::Unverified(user) = problem else {
            return;
        };
        let Some(user) = parse_user_id(user) else {
            return;
        };
        let key = match self.changed_identity_key(&user).await {
            Ok(Some(key)) => key,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(user = %user, %error, "cannot tell whether a key changed");
                return;
            }
        };
        let class = self
            .store()
            .pinned_class(&user.to_string())
            .unwrap_or(protocol::service_accounts::AccountClass::User);
        if let Ok(PinOutcome::Changed) =
            self.store()
                .pin_identity(&user.to_string(), &key, class, self.now())
        {
            self.identity_key_changed(user);
        }
    }

    /// Pins the identity key and account class a fetch returned for `user`. A
    /// key or class that differs from the pinned one warns the UI and refuses
    /// (key-directory: Clients verify the identity chain; service-accounts:
    /// Clients learn the account class with the identity key).
    fn check_pin(
        &self,
        user: &UserId,
        key: &[u8],
        class: protocol::service_accounts::AccountClass,
    ) -> Result<(), ClientError> {
        match self
            .store()
            .pin_identity(&user.to_string(), key, class, self.now())?
        {
            PinOutcome::Pinned | PinOutcome::Matches => Ok(()),
            PinOutcome::Changed => {
                self.identity_key_changed(user.clone());
                Err(ClientError::IdentityKeyChanged(user.clone()))
            }
        }
    }

    // --- Own commits ---

    /// Records and sends an own commit staged in `group` for `job`.
    async fn send_commit(
        &mut self,
        job: Job,
        staged: crate::membership::StagedOwnCommit,
        recipients: Vec<pb::DeviceRef>,
    ) -> Result<(), EngineError> {
        let group_id = match job.group_id() {
            Some(group_id) => group_id.to_vec(),
            None => match self.main_id() {
                Some(group_id) => group_id,
                None => {
                    job.fail(ClientError::NoGroup);
                    return Ok(());
                }
            },
        };
        if self.group_ref(&group_id).is_none() {
            job.fail(ClientError::NoGroup);
            return Ok(());
        }
        let msg_id = random_msg_id()?;
        let epoch = staged.epoch;
        let encoded =
            match crate::membership::commit_envelope(msg_id, &group_id, staged, recipients) {
                Ok(encoded) => encoded,
                Err(error) => {
                    self.clear_pending_in(&group_id)?;
                    job.fail(error);
                    return Ok(());
                }
            };
        // Only commit-staging jobs reach here (via `Prepared::Commit`), so the
        // job always has a recoverable record; the assert documents the invariant.
        debug_assert!(
            job.commit_spec().is_some(),
            "a job that reached send_commit has no commit record: {}",
            job.label()
        );
        let row = OutgoingCommitRow {
            msg_id,
            envelope: encoded,
            purpose: job.stored_purpose(),
        };
        self.store().set_outgoing_commit(&row)?;
        tracing::info!(epoch, job = job.label(), "sending a commit");
        self.step.own_commit = Some(OwnCommit::new(
            row.msg_id,
            row.envelope,
            row.purpose,
            group_id,
            job,
        ));
        self.resend_inflight().await
    }

    /// Sends the own commit in flight on the current link, if not yet sent
    /// (or merges it if it was accepted).
    async fn resend_inflight(&mut self) -> Result<(), EngineError> {
        let effects = self.step.resend_own().into_iter().collect();
        self.run_effects(effects).await
    }

    /// Sends the stored envelope of the own commit in flight.
    async fn send_own(&mut self) -> Result<(), EngineError> {
        let Some(own) = self.step.own_commit.as_ref() else {
            return Ok(());
        };
        let envelope = pb::Envelope::decode(own.envelope.as_slice())
            .map_err(|e| StoreError::Inconsistent(format!("stored commit envelope: {e}")))?;
        self.send(Out::Envelope(envelope)).await?;
        if let Some(own) = self.step.own_commit.as_mut() {
            own.sent = true;
        }
        Ok(())
    }

    fn clear_pending_in(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
        let store = Arc::clone(&self.shared.store);
        if let Some(group) = self.group_mut(group_id) {
            store.transaction(|| -> Result<(), EngineError> {
                group
                    .clear_pending_commit(store.mls().storage())
                    .map_err(|e| MlsError::new("clearing a pending commit", e))?;
                discard_own(&store)
            })?;
        } else {
            store.transaction(|| discard_own(&store))?;
        }
        Ok(())
    }

    async fn on_send_result(&mut self, result: pb::SendResult) -> Result<(), EngineError> {
        if self.on_app_result(&result)? {
            return Ok(());
        }
        let Ok(msg_id) = <[u8; 16]>::try_from(result.msg_id.as_slice()) else {
            return Ok(());
        };
        let outcome = match result.result {
            Some(pb::send_result::Result::Accepted(accepted)) => step::OwnOutcome::Accepted {
                server_seq: accepted.server_seq,
            },
            Some(pb::send_result::Result::Rejected(rejected)) => {
                let reason = pb::RejectionReason::try_from(rejected.reason)
                    .unwrap_or(pb::RejectionReason::Unspecified);
                step::OwnOutcome::Rejected(if reason == pb::RejectionReason::StaleEpoch {
                    // message-delivery: Strict epoch rule. Catch up, then
                    // build the commit again.
                    step::Rejection::StaleEpoch {
                        current_epoch: rejected.current_epoch,
                    }
                } else {
                    step::Rejection::Other(reason.as_str_name().to_owned())
                })
            }
            None => step::OwnOutcome::Empty,
        };
        let effects = self.step.step(Input::OwnResult { msg_id, outcome });
        self.run_effects(effects).await
    }

    /// The own accepted commit could not be merged: it stays, and the step says
    /// whether it is tried again.
    async fn own_merge_failed(
        &mut self,
        own: step::OwnCommit<Job>,
        error: &EngineError,
    ) -> Result<(), EngineError> {
        let failure = self.failure(error);
        self.hold_backoff = true;
        self.reload_group_in(&own.group_id);
        self.step.own_commit = Some(own);
        let effects = self.step.step(Input::OwnMergeFailed { failure });
        self.run_effects(effects).await
    }

    /// The server accepted the own commit: merge it and finish its job.
    async fn merge_own(&mut self) -> Result<(), EngineError> {
        self.load_missing()?;
        self.store().mls().clear_fault();
        let Some(own) = self.step.own_commit.take() else {
            return Ok(());
        };
        if let (Some(external), Some(server_seq)) = (own.external, own.accepted) {
            return self.finish_rejoin(own, external, server_seq).await;
        }
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let server = self.server.clone();
        let account = self.account.clone();
        let group_id = own.group_id.clone();
        let side = self.side_group(&group_id).is_some();
        let named_like = self
            .side_group(&group_id)
            .is_some_and(|g| mls_group::is_named_like(g.extensions()));
        let admins_before = self
            .group_ref(&group_id)
            .and_then(|g| mls_group::admin_set(g.extensions()));
        let game_chat = self
            .group_ref(&group_id)
            .map_or(Ok(None), |group| self.chat_of_game_group(group));
        let inviters_before = self
            .group_ref(&group_id)
            .and_then(|g| crate::mls::invited::inviter_list(g.extensions()));
        let merged = match self.group_mut(&group_id) {
            Some(group) => store.transaction(|| -> Result<_, EngineError> {
                let game_chat = game_chat?;
                let server_index = mls_group::pi_sender_index(group.extensions(), &server);
                let review = group
                    .pending_commit()
                    .map(|staged| verify::own_commit_changes(group, staged, server_index))
                    .unwrap_or_default();
                let had_path = group
                    .pending_commit()
                    .is_some_and(|c| c.update_path_leaf_node().is_some());
                group
                    .merge_pending_commit(store.mls())
                    .map_err(|e| MlsError::new("merging the own commit", e))?;
                store.clear_outgoing_commit()?;
                if had_path {
                    store.set_own_leaf_updated_in(&group_id, now)?;
                }
                let left_games = match (game_chat, own.accepted) {
                    (Some(chat), Some(seq))
                        if record_game_removals(
                            &store,
                            chat,
                            group,
                            &review.evicted_users(),
                            seq,
                        )? =>
                    {
                        Some(chat)
                    }
                    _ => None,
                };
                let automatic = automatic_changes(&store, &review, now)?;
                let events = if side {
                    Vec::new()
                } else {
                    admission::note_lobby_merge(
                        &store,
                        &account,
                        (inviters_before.as_ref(), group),
                        &review,
                        None,
                        true,
                        now,
                    )?
                };
                Ok((review, automatic, events, left_games))
            }),
            None => Ok((
                verify::CommitReview::default(),
                Vec::new(),
                Vec::new(),
                None,
            )),
        };
        let (review, automatic, events, left_games) = match merged {
            Ok(merged) => merged,
            Err(error) => {
                return self.own_merge_failed(own, &error).await;
            }
        };
        events.into_iter().for_each(|event| self.emit(event));
        if !side {
            self.requeue_waiting_adds();
            self.record_removals();
        }
        if let Some(group) = self.group_ref(&group_id) {
            tracing::info!(epoch = group.epoch().as_u64(), "own commit merged");
            if mls_group::admin_set(group.extensions()) != admins_before {
                self.emit(Event::ChatsChanged);
            }
        }
        let removed = review.evicted_users();
        let merged = self.merged(
            &group_id,
            side,
            named_like,
            review,
            Some(self.user()),
            automatic,
        );
        self.games_off_removed(&group_id, &removed);
        if let Some(chat) = left_games {
            self.game_removals_recorded(chat)?;
        }
        if let Some(group) = self.group_ref(&group_id) {
            self.settle_readds(group)?;
        }
        self.drop_old_device_names()?;
        let effects = self.step.step(Input::CommitMerged(merged));
        self.run_effects(effects).await?;
        self.finish(own.job).await;
        self.after_membership_change()
    }

    /// hidden-game-groups: The system keeps the game group in sync. After a
    /// commit merged in any group: the games-off and sync passes, and the
    /// hidden game groups queued games wait for.
    fn after_membership_change(&mut self) -> Result<(), EngineError> {
        self.games_off_pass()
    }

    /// A user's identity key changed (a reset user): drop their stored
    /// profile, so they show as the username until the new identity sets one
    /// (message-content: User-owned profiles; qa-fixes D3), and warn the UI.
    fn identity_key_changed(&self, user: UserId) {
        let dropped = match self.store().delete_profile(&user.to_string()) {
            Ok(dropped) => dropped,
            Err(error) => {
                tracing::error!(%error, "cannot drop a changed user's profile");
                false
            }
        };
        self.emit(Event::IdentityKeyChanged { user: user.clone() });
        if dropped {
            self.emit(Event::ProfileChanged {
                user,
                display_name: None,
                about: None,
            });
        }
    }

    async fn run_next_job(&mut self) -> Result<(), EngineError> {
        let Some(job) = self.jobs.pop_front() else {
            return Ok(());
        };
        self.run_job(job).await
    }

    /// The group, unless this device has none or stalled.
    fn usable_group(&self) -> Result<(), ClientError> {
        let Some(row) = self.store().group()? else {
            return Err(ClientError::NoGroup);
        };
        if let Some(why) = row.stalled {
            return Err(ClientError::Stalled(why));
        }
        if self.main_group().is_none() {
            return Err(ClientError::NoGroup);
        }
        Ok(())
    }
}
