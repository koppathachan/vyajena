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

mod guard;
mod history;
mod jobs;
mod outbox;
mod uploads;

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    ExternalSender, MlsGroup, MlsMessageBodyIn, MlsMessageIn, ProcessedMessageContent,
    ProtocolMessage, Sender, SenderExtensionIndex, StagedWelcome,
};
use openmls_traits::OpenMlsProvider as _;
use parking_lot::Mutex;
use prost::Message as _;
use protocol::wire_transport::{
    HEARTBEAT_INTERVAL, STREAM_IDLE_TIMEOUT, SUPPORTED_PROTOCOL_VERSIONS,
    negotiate_protocol_version,
};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;

use ed25519_dalek::SigningKey;

use crate::client::ClientError;
use crate::clock::Clock;
use crate::events::{ConnectionState, DeviceId, Event, EventSender, Member, MessageId, UserId};
use crate::identity::DeviceKeys;
use crate::keystore::{KeyName, KeyStore};
use crate::mls::verify::{self, LeafProblem};
use crate::mls::{MlsError, group as mls_group};
use crate::net::{Backoff, Conn, NetError, Session};
use crate::pb;
use crate::pb::client_frame::Frame as Out;
use crate::pb::envelope::Kind;
use crate::pb::server_frame::Frame as In;
use crate::store::{AccountRow, OutgoingCommitRow, PinOutcome, Store, StoreError};

pub(crate) use guard::EngineGuard;
pub(crate) use jobs::Job;

/// How often the engine looks at its timers. Deadlines are read from the
/// injectable clock (design D7), so tests move time without waiting.
pub(crate) const TICK: Duration = Duration::from_millis(100);

/// How long a queued image waits before its upload is tried again after a
/// failure that may pass (media-blobs: Blob crypto and send order).
pub(crate) const UPLOAD_RETRY_DELAY: Duration = Duration::from_secs(3);

/// Jobs run only once the stream has been quiet this long, so a burst of
/// catch-up is processed first.
pub(crate) const JOB_QUIET: Duration = Duration::from_millis(100);

/// How often a device retries adding a device it linked that has not
/// uploaded KeyPackages yet.
pub(crate) const PENDING_LINK_POLL: Duration = Duration::from_secs(1);

/// group-membership: Orphaned device self-recovery. How long a device behind
/// the epoch the server named in `STALE_EPOCH` stays idle, with no frame
/// received, before the group counts as wedged (change `fix-device-send-wedge`).
pub(crate) const WEDGE_GRACE: Duration = Duration::from_secs(5);

/// client-runtime: No commit is skipped. How many times the core tries to apply
/// the same envelope (or merge its own accepted commit) before it stalls the
/// group and recovers it with a re-add.
pub(crate) const MAX_COMMIT_APPLY_FAILURES: u32 = 3;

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
        outcome: uploads::Outcome,
    },
    /// The network is back: skip the current backoff wait if disconnected
    /// (client-runtime: Connection lifecycle, `reconnect_now`).
    ReconnectNow,
    /// app-ui: Out-of-sync re-sync affordance. The user asked to re-sync: ask
    /// again to be re-added to every wedged group.
    Resync,
    /// group-membership: Manual re-add by explicit action. The user confirmed a
    /// re-add prompt: re-add `device` of its user to the group with id
    /// `group_id`, after verifying its certificate. Honoured only when a prompt
    /// for that device in that group is pending.
    ConfirmReadd {
        /// The group to re-add into (empty is never used; the lobby's real id).
        group_id: Vec<u8>,
        /// The device to re-add.
        device: crate::events::DeviceId,
    },
    /// manual-presence: Setting your status. The user set their own manual flag;
    /// persist it and send it to the server (now if connected, else on the next
    /// connect).
    SetPresence(crate::events::Presence),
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
}

/// A reply to a job.
pub(crate) type Reply = oneshot::Sender<Result<(), ClientError>>;

/// One open `Connect` stream on an authenticated connection.
struct Link {
    session: Session,
    tx: mpsc::Sender<pb::ClientFrame>,
    rx: tonic::Streaming<pb::ServerFrame>,
    last_sent: Instant,
    last_received: Instant,
}

/// The own commit in flight.
struct InFlight {
    row: OutgoingCommitRow,
    job: Job,
    /// The group the commit is for (change `dms`).
    group_id: Vec<u8>,
    /// Whether it went out on the current link.
    sent: bool,
    /// `Accepted` arrived with this `server_seq`; merged once the held
    /// envelopes below it are read.
    accepted: Option<u64>,
    /// How many times merging it after `Accepted` failed (client-runtime: No
    /// commit is skipped).
    merge_failures: u32,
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
}

impl From<EngineError> for ClientError {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Store(e) => ClientError::Store(e),
            EngineError::Mls(e) => ClientError::Mls(e),
            EngineError::Net(e) => ClientError::Net(e),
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
    /// The blob uploads of queued image messages, by message.
    uploads: BTreeMap<MessageId, uploads::Upload>,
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
    next_attempt: Instant,
    /// A pin mismatch or a revoked device stops connecting until the client
    /// starts again.
    halted: bool,
    jobs: VecDeque<Job>,
    inflight: Option<InFlight>,
    /// Incoming envelopes held while an own commit waits for its result.
    deferred: VecDeque<pb::Envelope>,
    /// The held envelopes are being processed (so one taken from the front
    /// is not held again behind the rest).
    draining: bool,
    /// Own application messages sent on the current link and waiting for
    /// their result, by msg_id.
    apps_in_flight: BTreeMap<[u8; 16], MessageId>,
    /// The epoch the server said each group is at (from `STALE_EPOCH`).
    server_epochs: BTreeMap<Vec<u8>, u64>,
    quiet_since: Instant,
    last_rotation_check: Option<SystemTime>,
    rotation_at: Option<SystemTime>,
    last_link_poll: Instant,
    /// Groups the core has already surfaced as out of sync (so it emits the
    /// event once, not every tick). Cleared on re-add.
    out_of_sync: std::collections::BTreeSet<Vec<u8>>,
    /// Own messages already reported out of sync, so a held message is marked
    /// once (and a message typed after the banner shows is marked too), without
    /// re-emitting every tick. Cleared on re-add.
    out_of_sync_msgs: std::collections::BTreeSet<MessageId>,
    /// Groups the core has already self-requested re-add for on this link while
    /// wedged, so it asks once per connect, not every tick. Cleared on a new
    /// link, so a restart re-asks (group-membership: Orphaned device
    /// self-recovery, "Restart does not dead-end a stale group").
    wedged_readd_asked: std::collections::BTreeSet<Vec<u8>>,
    /// Groups this device cannot follow until it is re-added, with why
    /// (group-membership: Orphaned device self-recovery, every group kind): an
    /// application message at another epoch, an encrypt failure, or behind the
    /// server's epoch while idle. Cleared when it joins the group again.
    wedged: BTreeMap<Vec<u8>, String>,
    /// Failed attempts to process an envelope, by group and `server_seq`
    /// (client-runtime: No commit is skipped).
    apply_failures: BTreeMap<(Vec<u8>, u64), u32>,
    /// device-history-sync: history requests this device has sent and is still
    /// awaiting an answer to, keyed by `request_id`. Holds the per-request
    /// ephemeral HPKE private key (in memory only, never persisted — forward
    /// secrecy, design B1) and tracks which chunks have been applied so
    /// re-delivery is idempotent. Re-sent on each connect; dropped when the
    /// answer is complete.
    history_requests:
        BTreeMap<[u8; protocol::device_history_sync::REQUEST_ID_LEN], history::PendingHistory>,
    /// group-membership: Manual re-add by explicit action. Re-add prompts this
    /// device raised to its user and is waiting for an explicit confirmation of,
    /// keyed by (group id, device) with the device's user. A `ConfirmReadd` is
    /// honoured only for a pending one, so the app cannot drive an arbitrary add.
    readd_prompts: BTreeMap<(Vec<u8>, DeviceId), UserId>,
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

/// qa-fixes D5, inside the merge's transaction: devices the server's inactivity
/// Removes took out are recorded; an added device recorded so (or removed and
/// added in the same commit) is a re-add. Returns both kinds, for the UI to
/// stay quiet about.
fn automatic_changes(
    store: &Store,
    review: &verify::CommitReview,
    now: SystemTime,
) -> Result<Vec<Member>, StoreError> {
    let mut automatic = Vec::new();
    for (user, device) in &review.removed {
        if review.server_removed.contains(device) {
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
/// extension it supports, the channels extension included (version 5; an older
/// core's "named_key_packages" flag does not count, so it uploads a fresh set on
/// its first version 5 run).
pub(crate) const DM_KEY_PACKAGES_FLAG: &str = "channels_key_packages";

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
            uploads: BTreeMap::new(),
            groups,
            main,
            link: None,
            saved_resume: resume.clone(),
            resume,
            backoff: Backoff::new(),
            next_attempt: Instant::now(),
            halted: false,
            jobs: VecDeque::new(),
            inflight: None,
            deferred: VecDeque::new(),
            draining: false,
            apps_in_flight: BTreeMap::new(),
            server_epochs: BTreeMap::new(),
            quiet_since: Instant::now(),
            last_rotation_check: None,
            rotation_at: None,
            last_link_poll: Instant::now(),
            out_of_sync: std::collections::BTreeSet::new(),
            out_of_sync_msgs: std::collections::BTreeSet::new(),
            wedged_readd_asked: std::collections::BTreeSet::new(),
            wedged: BTreeMap::new(),
            apply_failures: BTreeMap::new(),
            history_requests: BTreeMap::new(),
            readd_prompts: BTreeMap::new(),
        };
        if let Some(row) = engine.shared.store.outgoing_commit()? {
            let group_id = pb::Envelope::decode(row.envelope.as_slice())
                .map(|e| e.group_id)
                .unwrap_or_default();
            let pending = engine
                .group_ref(&group_id)
                .is_some_and(|g| g.pending_commit().is_some());
            if pending {
                match Job::recovered(&row.purpose, engine.main.as_deref()) {
                    Some(job) => {
                        tracing::info!(
                            job = job.label(),
                            "resending the own commit left in flight"
                        );
                        engine.inflight = Some(InFlight {
                            row,
                            job,
                            group_id,
                            sent: false,
                            accepted: None,
                            merge_failures: 0,
                        });
                    }
                    // An unrecognised record must never be reinterpreted as a
                    // different commit (the old codec resumed it as a rotation).
                    // Drop the staged commit and the row instead.
                    None => {
                        tracing::warn!(
                            "the own commit left in flight has an unreadable record; clearing it"
                        );
                        engine.clear_pending_in(&group_id)?;
                    }
                }
            } else {
                engine.shared.store.clear_outgoing_commit()?;
            }
        }
        // direct-messages: Old apps never join a DM. A version 2 core uploads
        // a fresh set of KeyPackages that list 0xF0A2 the first time it runs.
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
        if !engine.account.is_admin && engine.shared.store.group()?.is_none() {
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

    /// Reloads `group_id` from the store after a failed transaction.
    fn reload_group_in(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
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

    /// Queues `job` unless an equal one is queued already.
    pub(crate) fn push_job(&mut self, job: Job) {
        if job.is_idempotent() && self.jobs.iter().any(|queued| queued.same_as(&job)) {
            return;
        }
        self.jobs.push_back(job);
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
            let job_at = tokio::time::Instant::from_std(self.quiet_since + JOB_QUIET);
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
                        if let Some(link) = self.link.as_mut() {
                            link.last_received = Instant::now();
                        }
                        self.quiet_since = Instant::now();
                        if let Err(error) = self.on_frame(frame).await {
                            self.on_error(error);
                        }
                        if let Err(error) = self.flush_outbox().await {
                            self.on_error(error);
                        }
                    }
                    Ok(None) => self.drop_link("the server closed the stream"),
                    Err(status) if status.code() == tonic::Code::PermissionDenied => {
                        self.removed();
                    }
                    Err(status) => {
                        let why = format!("stream ended: {status}");
                        self.drop_link(&why);
                    }
                },
                command = self.commands.recv() => match command {
                    Some(Command::Job(job)) => self.push_job(job),
                    Some(Command::Outbox) => {
                        if let Err(error) = self.flush_outbox().await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::Uploaded { id, outcome }) => {
                        if let Err(error) = self.on_uploaded(id, outcome).await {
                            self.on_error(error);
                        }
                    }
                    Some(Command::ReconnectNow) => self.reconnect_now(),
                    Some(Command::Resync) => {
                        if let Err(error) = self.resync() {
                            self.on_error(error);
                        }
                    }
                    Some(Command::ConfirmReadd { group_id, device }) => {
                        self.confirm_readd(&group_id, &device);
                    }
                    Some(Command::SetPresence(status)) => {
                        if let Err(error) = self.on_set_presence(status).await {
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
                }
                () = tokio::time::sleep_until(reconnect_at), if waiting_to_connect => {}
            }
        }
        if self.link.take().is_some() {
            self.touch_connect();
        }
        *self.shared.session.lock() = None;
        self.emit(Event::Connection(ConnectionState::Disconnected));
    }

    fn on_error(&mut self, error: EngineError) {
        match error {
            EngineError::LinkLost => self.drop_link("the connection broke"),
            EngineError::Net(NetError::Connect(why)) => self.drop_link(&why),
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
        let attempt = tokio::time::timeout(CONNECT_TIMEOUT, self.open_link()).await;
        match attempt {
            Ok(Ok(link)) => {
                self.backoff.reset();
                *self.shared.session.lock() = Some(link.session.clone());
                // Keep the token to resume the next reconnect with (wire-transport:
                // Session resume).
                self.resume = Some(link.session.to_resume());
                self.link = Some(link);
                self.quiet_since = Instant::now();
                self.last_rotation_check = None;
                tracing::info!("connected");
                self.touch_connect();
                self.emit(Event::Connection(ConnectionState::Connected));
                self.save_resume().await;
                self.retry_uploads_now();
                if let Err(error) = self.resend_inflight().await {
                    self.on_error(error);
                }
                if let Err(error) = self.flush_outbox().await {
                    self.on_error(error);
                }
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
            }
            Ok(Err(NetError::ServerIdentity)) => {
                self.halted = true;
                self.emit(Event::ServerIdentityError);
                self.emit(Event::Connection(ConnectionState::Disconnected));
            }
            Ok(Err(NetError::Rpc(status))) if status.code() == tonic::Code::PermissionDenied => {
                self.removed();
            }
            Ok(Err(error)) => {
                tracing::debug!(%error, "connect failed");
                self.next_attempt = Instant::now() + self.backoff.next_delay();
            }
            Err(_) => {
                tracing::debug!("connect timed out");
                self.next_attempt = Instant::now() + self.backoff.next_delay();
            }
        }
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
        self.deferred.clear();
        self.apps_in_flight.clear();
        if let Some(inflight) = self.inflight.as_mut() {
            inflight.sent = false;
        }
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

    /// Skips the current backoff wait if disconnected; nothing if connected,
    /// connecting or halted.
    fn reconnect_now(&mut self) {
        if self.link.is_none() && !self.halted {
            tracing::debug!("reconnecting now");
            self.next_attempt = Instant::now();
        }
    }

    /// Pinned TLS, then the `Connect` stream. On reconnect this reuses a
    /// still-valid session token to open the stream directly, skipping
    /// `GetChallenge`/`Authenticate`; otherwise, and when the server rejects the
    /// token, it runs the full challenge/auth handshake (wire-transport:
    /// Session resume; client-runtime: Connection lifecycle).
    async fn open_link(&self) -> Result<Link, NetError> {
        let conn = Conn::open(&self.account.relay_address, self.account.tls_pin).await?;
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
        if let Some(resume) = self.resume.as_ref().filter(|r| r.usable(self.now())) {
            match Self::open_stream(conn.resume(resume), protocol_version).await {
                Ok(link) => return Ok(link),
                Err(NetError::Rpc(status)) if status.code() == tonic::Code::Unauthenticated => {
                    tracing::debug!("the resume token was rejected; full handshake");
                }
                Err(other) => return Err(other),
            }
        }
        let session = conn
            .authenticate(&self.keys, self.device_ref(), self.now())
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
        Ok(Link {
            session,
            tx,
            rx,
            last_sent: Instant::now(),
            last_received: Instant::now(),
        })
    }

    /// activity-pet: the device's idle age counts from its last connect, the
    /// same clock as the server's inactivity removal; bumped on connect and
    /// when a link ends.
    fn touch_connect(&self) {
        if let Err(error) = self.store().touch_pet_connect(crate::pet::ms(self.now())) {
            tracing::debug!(%error, "could not record the connect time");
        }
    }

    fn drop_link(&mut self, why: &str) {
        if self.link.take().is_none() {
            return;
        }
        self.touch_connect();
        tracing::info!(why, "disconnected; reconnecting");
        *self.shared.session.lock() = None;
        // Held envelopes were not acked (acks are cumulative and stop before
        // the first held one), so the server delivers them again; own messages
        // in flight are sent again with the same bytes.
        self.deferred.clear();
        self.apps_in_flight.clear();
        // Each new link re-detects the wedge and re-asks, so a restart does not
        // dead-end a stale group (group-membership: Orphaned device
        // self-recovery).
        self.wedged_readd_asked.clear();
        if let Some(inflight) = self.inflight.as_mut() {
            inflight.sent = false;
        }
        self.next_attempt = Instant::now() + self.backoff.next_delay();
        self.emit(Event::Connection(ConnectionState::Connecting));
    }

    async fn send(&mut self, frame: Out) -> Result<(), EngineError> {
        let link = self.link.as_mut().ok_or(EngineError::LinkLost)?;
        link.tx
            .send(pb::ClientFrame { frame: Some(frame) })
            .await
            .map_err(|_| EngineError::LinkLost)?;
        link.last_sent = Instant::now();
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

    /// Heartbeats, liveness, token renewal and the timed checks.
    async fn on_tick(&mut self) -> Result<(), EngineError> {
        // Held envelopes left by a step that failed.
        if !self.deferred.is_empty() && self.inflight.as_ref().is_none_or(|f| f.accepted.is_some())
        {
            self.process_deferred().await?;
        }
        // A queued image whose upload waited to retry.
        if self.link.is_some() && self.upload_due() {
            self.flush_outbox().await?;
        }
        let Some(link) = self.link.as_ref() else {
            return Ok(());
        };
        // wire-transport: Heartbeats.
        if link.last_sent.elapsed() >= HEARTBEAT_INTERVAL {
            self.send(Out::Heartbeat(pb::Heartbeat {})).await?;
        }
        let Some(link) = self.link.as_ref() else {
            return Ok(());
        };
        if link.last_received.elapsed() > STREAM_IDLE_TIMEOUT {
            self.drop_link("the server went quiet");
            return Ok(());
        }
        // Renew the session token before it expires, on the same connection.
        if link.session.needs_renewal(self.now()) {
            let conn = link.session.conn().clone();
            match conn
                .authenticate(&self.keys, self.device_ref(), self.now())
                .await
            {
                Ok(session) => {
                    *self.shared.session.lock() = Some(session.clone());
                    // Resume the next reconnect with the renewed token.
                    self.resume = Some(session.to_resume());
                    self.save_resume().await;
                    if let Some(link) = self.link.as_mut() {
                        link.session = session;
                    }
                    tracing::debug!("renewed the session token");
                }
                Err(NetError::Rpc(status)) if status.code() == tonic::Code::PermissionDenied => {
                    self.removed();
                    return Ok(());
                }
                Err(error) => {
                    tracing::warn!(%error, "token renewal failed");
                    self.drop_link("token renewal failed");
                    return Ok(());
                }
            }
        }
        // device-history-sync: retry any unanswered backfill request (bounded).
        self.retry_history_requests().await?;
        self.timed_checks()?;
        self.flush_outbox().await
    }

    /// Own-leaf rotation, last-resort refresh (decision #4, design D6) and
    /// linked devices waiting to be added.
    fn timed_checks(&mut self) -> Result<(), EngineError> {
        let now = self.now();
        let due_check = self.last_rotation_check.is_none_or(|last| {
            now.duration_since(last).unwrap_or_default()
                >= protocol::group_membership::ROTATION_CHECK_INTERVAL
        });
        if due_check && self.idle() {
            self.last_rotation_check = Some(now);
            if let Some(row) = self.store().group()?
                && row.stalled.is_none()
                && self.rotation_at.is_none()
                && crate::keys::rotation_due(row.own_leaf_updated_at, now)
            {
                let at = now + crate::keys::rotation_jitter();
                tracing::info!("own leaf is due for rotation");
                self.rotation_at = Some(at);
            }
            if crate::keys::last_resort_due(self.store().last_resort_uploaded_at()?, now) {
                self.push_job(Job::UploadKeyPackages { remaining: None });
            }
            if self.account.is_admin
                && self.main_group().is_some_and(|g| {
                    crate::membership::has_pending_server_removes(
                        g,
                        mls_group::pi_sender_index(g.extensions(), &self.server),
                    )
                })
                && let Some(group_id) = self.main_id()
            {
                self.push_job(Job::CommitServerRemoves { group_id });
            }
            // change `dms`: the same upkeep in each DM. Any member commits a
            // DM's pending server Removes; no admin is in a DM.
            for dm in self.store().dms()? {
                if !dm.joined || dm.closed_at.is_some() || dm.state.stalled.is_some() {
                    continue;
                }
                if crate::keys::rotation_due(dm.state.own_leaf_updated_at, now) {
                    self.push_job(Job::Rotate {
                        group_id: dm.group_id.clone(),
                    });
                }
                if self.side_group(&dm.group_id).is_some_and(|g| {
                    crate::membership::has_pending_server_removes(
                        g,
                        mls_group::pi_sender_index(g.extensions(), &self.server),
                    )
                }) {
                    self.push_job(Job::CommitServerRemoves {
                        group_id: dm.group_id,
                    });
                }
            }
        }
        if let Some(at) = self.rotation_at
            && now >= at
        {
            self.rotation_at = None;
            if let Some(group_id) = self.main_id() {
                self.push_job(Job::Rotate { group_id });
            }
        }
        if self.last_link_poll.elapsed() >= PENDING_LINK_POLL {
            self.last_link_poll = Instant::now();
            for device in self.store().pending_links()? {
                self.push_job(Job::AddLinked { device });
            }
        }
        self.check_wedged()?;
        Ok(())
    }

    /// group-membership: Orphaned device self-recovery, in every group kind
    /// (change `fix-device-send-wedge`). Once caught up (idle: link up, no own
    /// commit in flight, nothing held), each group this device cannot follow is
    /// surfaced and recovered: its chat and the own messages held in it are
    /// reported out of sync once, and the core asks to be re-added to that group
    /// once per connection (bounded by the server's daily limit), even though it
    /// still holds the group's state. Its other chats and jobs go on.
    fn check_wedged(&mut self) -> Result<(), EngineError> {
        if !self.idle() {
            return Ok(());
        }
        // Behind the epoch the server named, and nothing has arrived for a
        // while: the commit that would move it on is not coming.
        if self.quiet_since.elapsed() >= WEDGE_GRACE {
            let behind: Vec<(Vec<u8>, u64, u64)> = self
                .server_epochs
                .iter()
                .filter(|(group_id, _)| !self.wedged.contains_key(*group_id))
                .filter_map(|(group_id, hint)| {
                    let epoch = self.group_ref(group_id)?.epoch().as_u64();
                    (epoch < *hint).then(|| (group_id.clone(), epoch, *hint))
                })
                .collect();
            for (group_id, epoch, hint) in behind {
                self.mark_wedged(
                    &group_id,
                    format!("behind the group: at epoch {epoch}, the server is at {hint}"),
                );
            }
        }
        for (group_id, reason) in self.wedged_groups()? {
            self.surface_wedged(&group_id, &reason)?;
        }
        Ok(())
    }

    /// Every group this device holds but cannot follow, with why: the sticky
    /// wedges and groups stalled on a refused or unappliable commit. Inactivity
    /// no longer wedges a group (Liveness never shrinks a group): an
    /// undeliverable device keeps its leaf and follows the group once it is
    /// back.
    fn wedged_groups(&self) -> Result<Vec<(Vec<u8>, String)>, EngineError> {
        let mut groups: BTreeMap<Vec<u8>, String> = self.wedged.clone();
        if let Some(row) = self.store().group()?
            && let Some(why) = row.stalled
        {
            groups.entry(row.group_id).or_insert(why);
        }
        for dm in self.store().dms()? {
            if let Some(why) = dm.state.stalled
                && dm.joined
                && dm.closed_at.is_none()
            {
                groups.entry(dm.group_id).or_insert(why);
            }
        }
        Ok(groups.into_iter().collect())
    }

    /// Records that this device cannot follow `group_id` until re-added.
    pub(super) fn mark_wedged(&mut self, group_id: &[u8], reason: String) {
        if self.wedged.contains_key(group_id) {
            return;
        }
        tracing::warn!(reason = %reason, "this device cannot follow a group; it will ask to be re-added");
        self.wedged.insert(group_id.to_vec(), reason);
    }

    /// Reports wedged `group_id`'s chat and held messages out of sync (once
    /// each) and asks to be re-added to it (once per connection).
    fn surface_wedged(&mut self, group_id: &[u8], reason: &str) -> Result<(), EngineError> {
        let is_main = self.store().is_main(group_id)?;
        let chat = if is_main {
            crate::store::MAIN_CHAT
        } else {
            self.store().chat_of(group_id)?
        };
        if self.wedged_readd_asked.insert(group_id.to_vec()) {
            tracing::info!(reason, "wedged behind a group; asking to be re-added");
            self.push_job(Job::RequestReadd {
                refused_seq: 0,
                reason: reason.to_owned(),
                wedged: true,
                group_id: if is_main {
                    Vec::new()
                } else {
                    group_id.to_vec()
                },
            });
        }
        if self.out_of_sync.insert(group_id.to_vec()) {
            self.emit(Event::OutOfSync {
                chat: crate::events::ChatId(chat),
            });
        }
        // Each held message once, including one typed after the banner showed.
        let held: Vec<MessageId> = self
            .store()
            .outgoing_in_flight()?
            .into_iter()
            .filter(|m| m.chat == chat && !self.apps_in_flight.contains_key(&m.msg_id))
            .map(|m| m.id)
            .collect();
        for id in held {
            if self.out_of_sync_msgs.insert(id) {
                self.emit(Event::SendStatus {
                    id,
                    status: crate::events::SendStatus::OutOfSync,
                });
            }
        }
        Ok(())
    }

    /// app-ui: Out-of-sync re-sync affordance. Asks again to be re-added to
    /// every wedged group; with none, to the lobby, as before.
    fn resync(&mut self) -> Result<(), EngineError> {
        let groups = self.wedged_groups()?;
        if groups.is_empty() {
            self.push_job(Job::RequestReadd {
                refused_seq: 0,
                reason: "re-sync".into(),
                wedged: true,
                group_id: Vec::new(),
            });
            return Ok(());
        }
        for (group_id, _) in groups {
            self.wedged_readd_asked.remove(&group_id);
        }
        // The next idle tick asks for each of them.
        Ok(())
    }

    /// This device joined `group_id` again from a Welcome: whatever wedged it
    /// is over. Returns whether it was out of sync.
    fn rejoined(&mut self, group_id: &[u8]) -> bool {
        self.wedged.remove(group_id);
        self.server_epochs.remove(group_id);
        self.wedged_readd_asked.remove(group_id);
        self.apply_failures.retain(|(g, _), _| g != group_id);
        let was = self.out_of_sync.remove(group_id);
        if was {
            self.out_of_sync_msgs.clear();
        }
        was
    }

    /// Connected, nothing in flight, nothing deferred.
    fn idle(&self) -> bool {
        self.link.is_some() && self.inflight.is_none() && self.deferred.is_empty()
    }

    fn can_run_job(&self) -> bool {
        if !self.idle() || self.jobs.is_empty() {
            return false;
        }
        // After STALE_EPOCH, wait for the commits that moved each group on
        // (unless this device stopped following it). A group this device is
        // wedged behind never catches up, so it does not block the queue —
        // otherwise the wedged device's own re-add could never run
        // (group-membership: Orphaned device self-recovery).
        self.server_epochs.iter().all(|(group_id, hint)| {
            self.wedged.contains_key(group_id)
                || self
                    .group_ref(group_id)
                    .is_none_or(|g| g.epoch().as_u64() >= *hint)
                || self
                    .store()
                    .group_for(group_id)
                    .ok()
                    .flatten()
                    .is_none_or(|r| r.stalled.is_some())
        })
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
            Some(In::RemovedNotice(notice)) => {
                // group-membership: Inactive devices are kept out; Liveness
                // never shrinks a group (change `membership-liveness-split`).
                // Being marked undeliverable does NOT remove this device: its
                // leaf stays in the tree. The notice is a durable "you were
                // unreachable since X", not a removal — the device is still a
                // member and keeps following the group once it is back, so
                // nothing is stalled or wedged here. A genuine epoch-behind
                // wedge (a commit pruned while away) is caught by the sync
                // check (Orphaned device self-recovery), not by this notice.
                if self.store().dm_by_group(&notice.group_id)?.is_some() {
                    return Ok(());
                }
                // A device in no group (it asked to be re-added after an
                // unusable Welcome) was told of nothing it holds.
                if self.store().group()?.is_none() {
                    return Ok(());
                }
                // activity-pet: The pet can die and be chosen again. Being
                // unreachable for the inactivity window starves the pet.
                let now_ms = crate::pet::ms(self.now());
                let missed_ms = notice.missed_since.as_ref().map_or(now_ms, |at| {
                    crate::pet::ms(crate::identity::certificate::from_timestamp(at))
                });
                if let Err(error) = crate::pet::record_inactivity_death(
                    self.store(),
                    &self.user().to_string(),
                    missed_ms,
                    now_ms,
                ) {
                    tracing::warn!(%error, "could not record the pet's death");
                }
                if let Some(at) = notice.missed_since.as_ref() {
                    self.emit(Event::RemovedForInactivity {
                        missed_since: crate::identity::certificate::from_timestamp(at),
                    });
                }
                Ok(())
            }
            Some(In::RejoinNotice(notice)) => {
                self.on_rejoin_notice(notice);
                Ok(())
            }
            Some(In::RemovePrompt(prompt)) => {
                self.on_remove_prompt(prompt);
                Ok(())
            }
            Some(In::JoinNotice(notice)) => {
                if self.side_group(&notice.group_id).is_some() {
                    self.on_dm_join_notice(notice);
                } else {
                    self.on_join_notice(notice);
                }
                Ok(())
            }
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
            Some(In::Heartbeat(_)) | None => Ok(()),
        }
    }

    /// group-membership: Manual re-add by explicit action. A device of this
    /// user (or, on admin devices, of anyone; in a DM, the peer) may be
    /// re-added. The server's rejoin notice is advisory: it raises a prompt on
    /// this device and NOTHING is committed without an explicit
    /// [`Command::ConfirmReadd`]. The old auto-commit is gone — a returning or
    /// stuck device never rejoins a group without a person confirming it.
    fn on_rejoin_notice(&mut self, notice: pb::RejoinNotice) {
        let Some(device) = notice.device else {
            return;
        };
        let Some(user) = device.user_id.as_ref().map(UserId::from_pb) else {
            return;
        };
        let Ok(device_id) = DeviceId::try_from(device.device_id.as_slice()) else {
            return;
        };
        if device_id == self.account.device_id {
            return;
        }
        // In a DM either member may re-add the other's device (the server only
        // sends the notice to a device that may). In the lobby and named groups
        // only an admin may — an admin owns lobby and named membership, and there
        // is no own-device-adds-own shortcut (design D3).
        let is_dm = self
            .store()
            .dm_by_group(&notice.group_id)
            .ok()
            .flatten()
            .is_some();
        if !is_dm && !self.account.is_admin {
            return;
        }
        let chat = match self.chat_of(&notice.group_id) {
            Ok(Some(chat)) => chat,
            _ => return,
        };
        tracing::info!(user = %user, "rejoin notice; prompting to re-add the device");
        self.readd_prompts
            .insert((notice.group_id, device_id), user.clone());
        self.emit(Event::ReaddPrompt {
            chat,
            user,
            device: device_id,
        });
    }

    /// group-roster: Reconciler surfaces drift (change `roster-of-record`). The
    /// server reported an extra non-roster device; raise an advisory prompt on
    /// this admin (or DM peer) device so a person may remove it. The group is
    /// unchanged until the admin acts.
    fn on_remove_prompt(&mut self, prompt: pb::RemovePrompt) {
        let Some(device) = prompt.device else {
            return;
        };
        let Some(user) = device.user_id.as_ref().map(UserId::from_pb) else {
            return;
        };
        let Ok(device_id) = DeviceId::try_from(device.device_id.as_slice()) else {
            return;
        };
        if device_id == self.account.device_id {
            return;
        }
        // Only an admin removes in the lobby or a named group; a DM peer removes
        // in a DM. The server sends the prompt only to a device that may.
        let is_dm = self
            .store()
            .dm_by_group(&prompt.group_id)
            .ok()
            .flatten()
            .is_some();
        if !is_dm && !self.account.is_admin {
            return;
        }
        let chat = match self.chat_of(&prompt.group_id) {
            Ok(Some(chat)) => chat,
            _ => return,
        };
        tracing::info!(user = %user, "remove prompt; an extra device is not a roster member");
        self.emit(Event::RemovePrompt {
            chat,
            user,
            device: device_id,
        });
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

    /// group-membership: Manual re-add by explicit action. The user confirmed a
    /// re-add prompt: re-add `device` to the group with id `group_id`. Honoured
    /// only for a pending prompt. The queued job verifies the device's
    /// certificate against the user's pinned identity key before committing the
    /// Add (and the Remove of any stale old leaf) with its Welcome.
    fn confirm_readd(&mut self, group_id: &[u8], device: &DeviceId) {
        let Some(user) = self.readd_prompts.remove(&(group_id.to_vec(), *device)) else {
            tracing::debug!("a re-add was confirmed but no prompt is pending");
            return;
        };
        if self.side_group(group_id).is_some() {
            tracing::info!(user = %user, "re-add confirmed; adding the device to the conversation");
            self.push_job(Job::AddToDm {
                group_id: group_id.to_vec(),
                user,
                device: *device,
            });
            return;
        }
        let seen = self
            .main_group()
            .and_then(|g| crate::membership::leaf_fingerprint(g, device))
            .map(|(_, key)| key);
        tracing::info!(user = %user, "re-add confirmed; re-adding the device to the lobby");
        self.push_job(Job::Readd {
            user,
            device: *device,
            seen,
        });
    }

    /// group-membership: Liveness never shrinks a group. Whether the server's
    /// pending Removes in `group` (external sender `server`) target this device's
    /// own leaf. With inactivity issuing no proposal, every server Remove is of a
    /// revoked or re-keyed leaf and any member commits it (Revoked devices leave
    /// every group) — a still-valid certificate is no proof a leaf was not
    /// revoked, so the client does not re-verify each. The one Remove it refuses
    /// is of its own leaf: a device leaves only by its own leaf rotation or a
    /// deliberate leave, so a server can never trick it into evicting itself.
    pub(super) fn server_removes_own_leaf(&self, group: &MlsGroup, server: Option<u32>) -> bool {
        let own = group.own_leaf_index();
        crate::membership::server_removed_leaves(group, server).contains(&own)
    }

    /// group-membership: Automatic add of new users. On admin devices: a new
    /// user's device waits for its first add; add it with no user action.
    fn on_join_notice(&mut self, notice: pb::JoinNotice) {
        if !self.account.is_admin {
            return;
        }
        let Some(device) = notice.device else {
            return;
        };
        let Some(user) = device.user_id.as_ref().map(UserId::from_pb) else {
            return;
        };
        let Ok(device_id) = DeviceId::try_from(device.device_id.as_slice()) else {
            return;
        };
        if self
            .main_group()
            .is_some_and(|g| crate::mls::verify::leaf_of(g, &device_id).is_some())
        {
            return;
        }
        tracing::info!(user = %user, "join notice; adding the new device");
        self.push_job(Job::AddNew {
            user,
            device: device_id,
        });
    }

    /// direct-messages: DM members kept complete. A device of either user
    /// waits to be added to this DM (its peer at first, a new or upgraded
    /// device, or one back from inactivity): add it with no user action.
    fn on_dm_join_notice(&mut self, notice: pb::JoinNotice) {
        let Some(device) = notice.device else {
            return;
        };
        let Some(user) = device.user_id.as_ref().map(UserId::from_pb) else {
            return;
        };
        let Ok(device_id) = DeviceId::try_from(device.device_id.as_slice()) else {
            return;
        };
        if device_id == self.account.device_id {
            return;
        }
        tracing::info!(user = %user, "DM join notice; adding the device");
        self.push_job(Job::AddToDm {
            group_id: notice.group_id,
            user,
            device: device_id,
        });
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
            if !self.account.is_admin {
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
    /// link drops and the server delivers it again. After
    /// [`MAX_COMMIT_APPLY_FAILURES`] tries the group is stalled with the reason,
    /// which surfaces it and starts its re-add (client-runtime: No commit is
    /// skipped).
    async fn on_envelope(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let key = (envelope.group_id.clone(), envelope.server_seq);
        let kind = Kind::try_from(envelope.kind).unwrap_or(Kind::Unspecified);
        let error = match self.on_envelope_inner(envelope).await {
            Ok(()) => {
                self.apply_failures.remove(&key);
                return Ok(());
            }
            Err(EngineError::LinkLost) => return Err(EngineError::LinkLost),
            Err(error) => error,
        };
        let failures = self.apply_failures.entry(key.clone()).or_default();
        *failures += 1;
        let failures = *failures;
        let (group_id, server_seq) = key;
        tracing::warn!(
            server_seq,
            failures,
            kind = kind.as_str_name(),
            %error,
            "an envelope could not be processed; it will be delivered again"
        );
        if failures < MAX_COMMIT_APPLY_FAILURES {
            return Err(EngineError::LinkLost);
        }
        self.apply_failures.remove(&(group_id.clone(), server_seq));
        let reason = format!("could not apply an update: {error}");
        if kind == Kind::Welcome {
            return self.refuse_welcome(&group_id, server_seq, reason).await;
        }
        let stub = pb::Envelope {
            group_id,
            server_seq,
            ..Default::default()
        };
        self.stall(&stub, reason).await
    }

    async fn on_envelope_inner(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let kind = Kind::try_from(envelope.kind).unwrap_or(Kind::Unspecified);
        let waiting = self.inflight.as_ref().is_some_and(|f| f.accepted.is_none());
        let held = !self.deferred.is_empty() && !self.draining;
        if kind == Kind::Welcome {
            // The Welcome this device already joined from, delivered again
            // because its ACK was lost to a crash or a drop (client-runtime:
            // Local message store, "Crash before ack"): its KeyPackage is used
            // up, so staging it again would fail and ask for a needless
            // re-add. A real re-add's Welcome always comes later.
            if self
                .store()
                .group_for(&envelope.group_id)?
                .is_some_and(|row| envelope.server_seq <= row.processed_seq)
            {
                return self.ack(&envelope.group_id, envelope.server_seq).await;
            }
            if held || waiting {
                self.deferred.push_back(envelope);
                return Ok(());
            }
            return self.on_welcome(envelope).await;
        }
        let Some(row) = self.store().group_for(&envelope.group_id)? else {
            // Not in that group (yet): nothing here is for this device.
            return self.ack(&envelope.group_id, envelope.server_seq).await;
        };
        if envelope.server_seq <= row.processed_seq {
            return self.ack(&envelope.group_id, envelope.server_seq).await;
        }
        if let Some(accepted_seq) = self.inflight.as_ref().and_then(|f| f.accepted)
            && envelope.server_seq > accepted_seq
        {
            self.merge_own().await?;
        }
        if held || waiting {
            tracing::debug!(
                server_seq = envelope.server_seq,
                "holding an envelope while the own commit waits"
            );
            self.deferred.push_back(envelope);
            return Ok(());
        }
        if row.stalled.is_some() {
            self.store()
                .set_processed_seq_in(&envelope.group_id, envelope.server_seq)?;
            return self.ack(&envelope.group_id, envelope.server_seq).await;
        }
        match kind {
            Kind::Commit => self.on_commit(envelope).await,
            Kind::Proposal => self.on_proposal(envelope).await,
            Kind::Application => self.on_application(envelope).await,
            Kind::Welcome | Kind::Unspecified => {
                self.store()
                    .set_processed_seq_in(&envelope.group_id, envelope.server_seq)?;
                self.ack(&envelope.group_id, envelope.server_seq).await
            }
        }
    }

    /// Envelopes held while an own commit waited, in order.
    async fn process_deferred(&mut self) -> Result<(), EngineError> {
        if self.draining {
            return Ok(());
        }
        self.draining = true;
        let mut result = Ok(());
        while self.inflight.as_ref().is_none_or(|f| f.accepted.is_some()) {
            let Some(envelope) = self.deferred.pop_front() else {
                break;
            };
            result = Box::pin(self.on_envelope(envelope)).await;
            if result.is_err() {
                break;
            }
        }
        self.draining = false;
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
        tracing::warn!(server_seq = envelope.server_seq, why = %why, "refused a commit");
        self.store().transaction(|| {
            self.store().set_stalled_in(&envelope.group_id, &why)?;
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
        result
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
                return self
                    .stall(
                        envelope,
                        format!("a commit could not be processed: {error}"),
                    )
                    .await;
            }
        };
        let Sender::Member(committer) = *processed.sender() else {
            return self
                .stall(envelope, "a commit from a non-member".into())
                .await;
        };
        let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
            return self
                .stall(envelope, "a COMMIT envelope without a commit".into())
                .await;
        };
        let needed = verify::users_in_commit(&staged);
        let mut pinned = self.resolve_users(needed.into_keys()).await?;
        let server_index = mls_group::pi_sender_index(group.extensions(), &self.server);
        // key-directory: Clients verify the identity chain. An admin commit
        // that adds a device certified by a user's new identity key (a reset
        // user) is accepted once the server confirms the new key; the key is
        // re-pinned and the UI warned. From anyone else it is refused.
        let mut repinned: Vec<(UserId, Vec<u8>)> = Vec::new();
        let review = loop {
            let review = verify::review_commit(group, &staged, committer, server_index, &|user| {
                pinned.get(user).cloned()
            });
            let problem = match review {
                Ok(review) => break review,
                Err(problem) => problem,
            };
            let user = verify::key_lookup_allowed(group, committer, &problem)
                .filter(|user| !repinned.iter().any(|(done, _)| done == user));
            let new_key = match user {
                Some(user) => self
                    .changed_identity_key(&user)
                    .await
                    .map(|key| (user, key)),
                None => None,
            };
            let Some((user, key)) = new_key else {
                self.note_key_change(&problem).await;
                return self.stall(envelope, problem.to_string()).await;
            };
            tracing::info!(user = %user, "an admin commit uses a new identity key; checking it");
            pinned.insert(user.clone(), key.clone());
            repinned.push((user, key));
        };
        let seq = envelope.server_seq;
        let now = self.now();
        let by = verify::member_claim(group, committer)
            .ok()
            .map(|claim| claim.claimed.user);
        let merged = self
            .store()
            .transaction(|| -> Result<Vec<Member>, EngineError> {
                for (user, key) in &repinned {
                    self.store()
                        .repin_identity_key(&user.to_string(), key, now)?;
                }
                group
                    .merge_staged_commit(self.store().mls(), *staged)
                    .map_err(|e| MlsError::new("merging a commit", e))?;
                self.store().set_processed_seq_in(&envelope.group_id, seq)?;
                Ok(automatic_changes(self.store(), &review, now)?)
            });
        let automatic = match merged {
            Ok(automatic) => automatic,
            Err(error) => {
                if let Some(reloaded) = mls_group::load(self.store().mls(), &envelope.group_id)? {
                    *group = reloaded;
                }
                return Err(error);
            }
        };
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        tracing::info!(
            server_seq = seq,
            epoch = group.epoch().as_u64(),
            added = review.added.len(),
            removed = review.removed.len(),
            "merged a commit"
        );
        if mls_group::kind_of(group.extensions()) != protocol::group_membership::GroupKind::System {
            // local-notifications: Admin-event notifications. Another user (the
            // admin) removed this device from a named group; not the server's
            // inactivity Remove and not the user unlinking its own device.
            let own_device = self.account.device_id;
            if mls_group::kind_named_like(mls_group::kind_of(group.extensions()))
                && review
                    .removed
                    .iter()
                    .any(|(_, device)| *device == own_device)
                && by.as_ref() != Some(&self.user())
                && !automatic.iter().any(|m| m.device == own_device)
            {
                self.store().add_admin_event(
                    crate::notification::AdminEventKind::Removed,
                    &envelope.group_id,
                    now,
                )?;
            }
            if !review.added.is_empty() || !review.removed.is_empty() {
                self.emit(Event::ChatsChanged);
            }
            self.named_devices_added(&envelope.group_id, &review);
        } else {
            self.members_changed(&review, by, automatic);
        }
        self.ack(&envelope.group_id, seq).await
    }

    /// A proposal (the server's inactivity Removes): store it so the next commit
    /// includes it.
    async fn on_proposal(&mut self, envelope: pb::Envelope) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let server = self.server.clone();
        let is_admin = self.account.is_admin;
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
                    Err(error) => tracing::debug!(%error, "skipped a proposal"),
                }
            }
            store.set_processed_seq_in(&envelope.group_id, seq)?;
            Ok(from_server)
        });
        let from_server = match outcome {
            Ok(from_server) => from_server,
            Err(error) => {
                self.reload_group_in(&envelope.group_id)?;
                return Err(error);
            }
        };
        if from_server && (is_dm || is_admin) {
            // group-membership: Inactive devices are kept out. Admin devices
            // commit the server's pending Removes in the lobby and in named
            // groups; no admin is in a DM, so its members do (direct-messages:
            // Inactivity across groups).
            self.push_job(Job::CommitServerRemoves {
                group_id: envelope.group_id.clone(),
            });
        }
        self.ack(&envelope.group_id, seq).await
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
        let admin = mls_group::admin_user_id(group.extensions());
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
                admin.as_deref(),
                &own_user,
                now,
                &mut wipe_media,
            )?;
            store.set_processed_seq_in(&envelope.group_id, seq)?;
            Ok(received)
        });
        let received = match result {
            Ok(received) => received,
            Err(error) => {
                self.reload_group_in(&envelope.group_id)?;
                return Err(error);
            }
        };
        if let Some(blob_id) = wipe_media {
            self.wipe_cached_media(&store, &blob_id)?;
        }
        if wrong_epoch {
            self.mark_wedged(
                &envelope.group_id,
                format!(
                    "a message at epoch {} while this device is at {local_epoch}",
                    envelope.epoch
                ),
            );
        }
        self.emit_received(received);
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
        let staged = StagedWelcome::build_from_welcome(
            self.store().mls(),
            &mls_group::join_config(),
            welcome,
        )
        .and_then(|builder| builder.replace_old_group().build());
        let staged = match staged {
            Ok(staged) => staged,
            Err(error) => {
                tracing::warn!(server_seq = seq, %error, "cannot use a Welcome");
                let reason = format!("a Welcome could not be used: {error}");
                return self.refuse_welcome(&envelope.group_id, seq, reason).await;
            }
        };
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
        let mut repinned: Vec<(UserId, Vec<u8>)> = Vec::new();
        loop {
            let checked = if is_dm {
                verify::check_dm_welcome(
                    staged.members(),
                    staged.group_context().extensions(),
                    &self.user(),
                    &|user| pinned.get(user).cloned(),
                )
                .map(Some)
            } else {
                verify::check_welcome(
                    staged.members(),
                    staged.group_context().extensions(),
                    &|user| pinned.get(user).cloned(),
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
                .filter(|user| !repinned.iter().any(|(done, _)| done == user));
            let new_key = match user {
                Some(user) => self
                    .changed_identity_key(&user)
                    .await
                    .map(|key| (user, key)),
                None => None,
            };
            let Some((user, key)) = new_key else {
                self.note_key_change(&problem).await;
                tracing::warn!(server_seq = seq, %problem, "refused a Welcome");
                if is_dm || is_named {
                    // Nothing to ask the server for: a DM or named group is
                    // not worth a re-add of this device to the lobby.
                    return self.ack(&envelope.group_id, seq).await;
                }
                return self
                    .refuse_welcome(&envelope.group_id, seq, problem.to_string())
                    .await;
            };
            tracing::info!(user = %user, "a Welcome uses a new identity key; checking it");
            pinned.insert(user.clone(), key.clone());
            repinned.push((user, key));
        }
        if let Some(peer) = dm_peer {
            return self.join_dm(&envelope, staged, peer, repinned).await;
        }
        if is_named {
            return self.join_named(&envelope, staged, repinned).await;
        }
        let rejoined = self.store().group()?.is_some();
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let joined = store.transaction(|| -> Result<MlsGroup, EngineError> {
            for (user, key) in &repinned {
                store.repin_identity_key(&user.to_string(), key, now)?;
            }
            let group = staged
                .into_group(store.mls())
                .map_err(|e| MlsError::new("joining from a Welcome", e))?;
            store.set_group(group.group_id().as_slice(), now, seq)?;
            store.set_processed_seq(seq)?;
            Ok(group)
        });
        match joined {
            Ok(group) => {
                tracing::info!(
                    server_seq = seq,
                    epoch = group.epoch().as_u64(),
                    "joined the group"
                );
                self.set_main(group);
                self.rotation_at = None;
                // Re-synced: the wedge is cleared (group-membership: Orphaned
                // device self-recovery). The held messages flush in the new
                // epoch and go to accepted.
                self.rejoined(&envelope.group_id);
                self.out_of_sync_msgs.clear();
                // group-roster: Pseudonymous member reference (change
                // `roster-of-record`). Record this device's ref in the roster of
                // record; advisory, so a failure must not wedge the join.
                if let Err(error) = self.present_member_ref(&envelope.group_id).await {
                    tracing::warn!(%error, "could not present the member_ref");
                }
            }
            Err(error) => {
                self.reload_group()?;
                return Err(error);
            }
        }
        self.emit(if rejoined {
            Event::Rejoined
        } else {
            Event::JoinedGroup
        });
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        // qa-fixes D5: no notices for the commit that added this device.
        self.emit(Event::MembersChanged {
            added: Vec::new(),
            removed: Vec::new(),
            by: None,
            automatic: Vec::new(),
        });
        // device-history-sync: A joining device requests history for groups it
        // lacks. This device joined at the current epoch with no earlier local
        // history, so ask an online own device to backfill it.
        if let Err(error) = self.request_history_if_needed(&envelope.group_id).await {
            tracing::warn!(%error, "could not request history backfill");
        }
        self.ack(&envelope.group_id, seq).await
    }

    /// Joins a DM from its checked Welcome (direct-messages: Several groups
    /// in the core): only this DM's state changes, the main group's stays.
    async fn join_dm(
        &mut self,
        envelope: &pb::Envelope,
        staged: StagedWelcome,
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
            let group = staged
                .into_group(store.mls())
                .map_err(|e| MlsError::new("joining a DM from a Welcome", e))?;
            store.set_dm_joined(group.group_id().as_slice(), &peer.to_string(), now, seq)?;
            Ok(group)
        });
        let group = match joined {
            Ok(group) => group,
            Err(error) => {
                self.reload_group_in(&envelope.group_id)?;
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
        if self.rejoined(&envelope.group_id) {
            self.emit(Event::Rejoined);
        }
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        self.emit(Event::ChatsChanged);
        // device-history-sync: A joining device requests history for groups it
        // lacks. A freshly joined DM has no earlier local history here.
        if let Err(error) = self.request_history_if_needed(&envelope.group_id).await {
            tracing::warn!(%error, "could not request DM history backfill");
        }
        self.ack(&envelope.group_id, seq).await
    }

    /// Joins a named group from its checked Welcome (multi-group: Named group
    /// membership): only this group's state changes, the lobby's stays.
    async fn join_named(
        &mut self,
        envelope: &pb::Envelope,
        staged: StagedWelcome,
        repinned: Vec<(UserId, Vec<u8>)>,
    ) -> Result<(), EngineError> {
        let seq = envelope.server_seq;
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let joined = store.transaction(|| -> Result<MlsGroup, EngineError> {
            for (user, key) in &repinned {
                store.repin_identity_key(&user.to_string(), key, now)?;
            }
            let group = staged
                .into_group(store.mls())
                .map_err(|e| MlsError::new("joining a named group from a Welcome", e))?;
            // A game group is a named group carrying the game marker 0xF0A4
            // (game-referee D5); record the game flag so the referee recognises it.
            // The channels group carries 0xF0A5 (channels: The channels group).
            if mls_group::is_channels(group.extensions()) {
                store.set_channels_group_joined(group.group_id().as_slice(), now, seq)?;
            } else if mls_group::is_game(group.extensions()) {
                store.set_game_joined(group.group_id().as_slice(), now, seq)?;
            } else {
                store.set_named_joined(group.group_id().as_slice(), now, seq)?;
            }
            Ok(group)
        });
        let group = match joined {
            Ok(group) => group,
            Err(error) => {
                self.reload_group_in(&envelope.group_id)?;
                return Err(error);
            }
        };
        tracing::info!(
            server_seq = seq,
            epoch = group.epoch().as_u64(),
            "joined a named group"
        );
        let is_channels = mls_group::is_channels(group.extensions());
        self.groups
            .insert(group.group_id().as_slice().to_vec(), group);
        if self.rejoined(&envelope.group_id) {
            self.emit(Event::Rejoined);
        }
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        if is_channels {
            // channels: Everyone is in the channels group. Joining it is no
            // event for the user and it has no history to ask for.
            self.emit(Event::ChatsChanged);
            return self.ack(&envelope.group_id, seq).await;
        }
        // local-notifications: Admin-event notifications. "Added to a new named
        // group"; the group's name arrives later in its settings.
        self.store().add_admin_event(
            crate::notification::AdminEventKind::Added,
            &envelope.group_id,
            now,
        )?;
        self.emit(Event::ChatsChanged);
        // device-history-sync: A joining device requests history for groups it
        // lacks. A freshly joined named group has no earlier local history here.
        if let Err(error) = self.request_history_if_needed(&envelope.group_id).await {
            tracing::warn!(%error, "could not request named-group history backfill");
        }
        self.ack(&envelope.group_id, seq).await
    }

    /// multi-group: after a commit added devices to the named group
    /// `group_id`, an admin device re-sends the group's name so they learn it
    /// (message-content: Group settings travel encrypted).
    pub(super) fn named_devices_added(&self, group_id: &[u8], review: &verify::CommitReview) {
        if review.added.is_empty() || !self.account.is_admin {
            return;
        }
        if let Err(error) = self.resend_named_name(group_id) {
            tracing::error!(%error, "cannot queue the re-send of a group's name");
        }
        if let Err(error) = self.resend_channel_directory(group_id) {
            tracing::error!(%error, "cannot queue the re-send of the channel directory");
        }
    }

    /// A Welcome this device cannot use: say why, ACK it, and ask the server to
    /// be added again (group-membership: Re-add after an unusable Welcome).
    async fn refuse_welcome(
        &mut self,
        group_id: &[u8],
        seq: u64,
        reason: String,
    ) -> Result<(), EngineError> {
        self.emit(Event::CommitRefused {
            reason: reason.clone(),
        });
        self.ack(group_id, seq).await?;
        self.push_job(Job::RequestReadd {
            refused_seq: seq,
            reason,
            wedged: false,
            group_id: group_id.to_vec(),
        });
        Ok(())
    }

    // --- Identity keys (key-directory: Clients verify the identity chain) ---

    /// The pinned identity key of each user, pinning on first sight with a
    /// key looked up with `Keys.GetIdentityKeys` (key-directory: Identity key
    /// lookup; design D5 clarification "Learning identity keys").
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
                for (user, key) in found {
                    if self
                        .store()
                        .pin_identity_key(&user.to_string(), &key, self.now())?
                        == PinOutcome::Pinned
                    {
                        keys.insert(user, key);
                    }
                }
            }
            Err(error) => tracing::warn!(%error, "cannot look up identity keys"),
        }
        Ok(keys)
    }

    /// The identity key the server has now for `user`, if it differs from the
    /// pinned one.
    async fn changed_identity_key(&self, user: &UserId) -> Option<Vec<u8>> {
        let session = self.session().ok()?;
        let found = match crate::keys::identity_keys(&session, std::slice::from_ref(user)).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(user = %user, %error, "cannot look up an identity key");
                return None;
            }
        };
        let key = found.get(user)?.clone();
        let pinned = self.store().pinned_identity_key(&user.to_string()).ok()??;
        (pinned.key != key).then_some(key)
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
        let Some(key) = self.changed_identity_key(&user).await else {
            return;
        };
        if let Ok(PinOutcome::Changed) =
            self.store()
                .pin_identity_key(&user.to_string(), &key, self.now())
        {
            self.identity_key_changed(user);
        }
    }

    /// Pins the identity key a fetch returned for `user`. A key that differs
    /// from the pinned one warns the UI and refuses (key-directory: Clients
    /// verify the identity chain).
    fn check_pin(&self, user: &UserId, key: &[u8]) -> Result<(), ClientError> {
        match self
            .store()
            .pin_identity_key(&user.to_string(), key, self.now())?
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
            job.commit_purpose().is_some(),
            "a job that reached send_commit has no commit_purpose: {}",
            job.label()
        );
        let row = OutgoingCommitRow {
            msg_id,
            envelope: encoded,
            purpose: job.stored_purpose(),
        };
        self.store().set_outgoing_commit(&row)?;
        tracing::info!(epoch, job = job.label(), "sending a commit");
        self.inflight = Some(InFlight {
            row,
            job,
            group_id,
            sent: false,
            accepted: None,
            merge_failures: 0,
        });
        self.resend_inflight().await
    }

    /// Sends the own commit in flight on the current link, if not yet sent.
    async fn resend_inflight(&mut self) -> Result<(), EngineError> {
        let Some(inflight) = self.inflight.as_ref() else {
            return Ok(());
        };
        if inflight.sent || self.link.is_none() {
            return Ok(());
        }
        if inflight.accepted.is_some() {
            return self.merge_own().await;
        }
        let envelope = pb::Envelope::decode(inflight.row.envelope.as_slice())
            .map_err(|e| StoreError::Inconsistent(format!("stored commit envelope: {e}")))?;
        self.send(Out::Envelope(envelope)).await?;
        if let Some(inflight) = self.inflight.as_mut() {
            inflight.sent = true;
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
                store.clear_outgoing_commit()?;
                Ok(())
            })?;
        } else {
            store.clear_outgoing_commit()?;
        }
        Ok(())
    }

    async fn on_send_result(&mut self, result: pb::SendResult) -> Result<(), EngineError> {
        if self.on_app_result(&result)? {
            return Ok(());
        }
        let ours = self
            .inflight
            .as_ref()
            .is_some_and(|f| f.row.msg_id.as_slice() == result.msg_id.as_slice());
        if !ours {
            return Ok(());
        }
        match result.result {
            Some(pb::send_result::Result::Accepted(accepted)) => {
                // Everything below the commit was delivered before this
                // result: read what is held below it in the old epoch (the
                // first envelope after it merges), then merge.
                if let Some(inflight) = self.inflight.as_mut() {
                    inflight.accepted = Some(accepted.server_seq);
                }
                self.process_deferred().await?;
                self.merge_own().await?;
                self.process_deferred().await
            }
            Some(pb::send_result::Result::Rejected(rejected)) => {
                let group_id = self
                    .inflight
                    .as_ref()
                    .map(|f| f.group_id.clone())
                    .unwrap_or_default();
                self.clear_pending_in(&group_id)?;
                let Some(inflight) = self.inflight.take() else {
                    return Ok(());
                };
                let reason = pb::RejectionReason::try_from(rejected.reason)
                    .unwrap_or(pb::RejectionReason::Unspecified);
                if reason == pb::RejectionReason::StaleEpoch {
                    // message-delivery: Strict epoch rule. Catch up, then
                    // build the commit again.
                    tracing::info!(
                        current_epoch = rejected.current_epoch,
                        "commit was stale; retrying after catching up"
                    );
                    let hint = self.server_epochs.entry(group_id).or_default();
                    *hint = (*hint).max(rejected.current_epoch);
                    self.jobs.push_front(inflight.job);
                } else {
                    tracing::warn!(reason = reason.as_str_name(), "commit rejected");
                    inflight
                        .job
                        .fail(ClientError::Rejected(reason.as_str_name().to_owned()));
                }
                self.process_deferred().await
            }
            None => Ok(()),
        }
    }

    /// The server accepted the own commit: merge it and finish its job.
    async fn merge_own(&mut self) -> Result<(), EngineError> {
        let Some(inflight) = self.inflight.take() else {
            return Ok(());
        };
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let server = self.server.clone();
        let group_id = inflight.group_id.clone();
        let is_dm = self.side_group(&group_id).is_some();
        let merged = match self.group_mut(&group_id) {
            Some(group) => store.transaction(|| -> Result<_, EngineError> {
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
                let automatic = automatic_changes(&store, &review, now)?;
                Ok((review, automatic))
            }),
            None => Ok((verify::CommitReview::default(), Vec::new())),
        };
        let (review, automatic) = match merged {
            Ok(merged) => merged,
            Err(error) => {
                // client-runtime: No commit is skipped. The server has this
                // commit: dropping it would leave this device a commit behind
                // with a pending commit that blocks every send in the group.
                self.reload_group_in(&group_id)?;
                let mut inflight = inflight;
                inflight.merge_failures += 1;
                tracing::warn!(
                    failures = inflight.merge_failures,
                    %error,
                    "could not merge the own accepted commit"
                );
                if inflight.merge_failures < MAX_COMMIT_APPLY_FAILURES {
                    // Try again after a reconnect (`resend_inflight`).
                    inflight.sent = false;
                    self.inflight = Some(inflight);
                    return Err(EngineError::LinkLost);
                }
                let reason = format!("could not apply an own update: {error}");
                self.clear_pending_in(&group_id)?;
                self.store().set_stalled_in(&group_id, &reason)?;
                self.emit(Event::CommitRefused {
                    reason: reason.clone(),
                });
                inflight.job.fail(ClientError::Stalled(reason));
                return Ok(());
            }
        };
        if let Some(group) = self.group_ref(&group_id) {
            tracing::info!(epoch = group.epoch().as_u64(), "own commit merged");
        }
        if is_dm {
            if !review.added.is_empty() || !review.removed.is_empty() {
                self.emit(Event::ChatsChanged);
            }
            self.named_devices_added(&group_id, &review);
        } else {
            self.members_changed(&review, Some(self.user()), automatic);
        }
        self.finish(inflight.job).await;
        Ok(())
    }

    /// Tells the UI what a merged commit changed (client-runtime: Events in
    /// order) and, when it added devices, queues the re-sends they need
    /// (qa-fixes D2).
    fn members_changed(
        &self,
        review: &verify::CommitReview,
        by: Option<UserId>,
        automatic: Vec<Member>,
    ) {
        let members = |list: &[(UserId, DeviceId)]| -> Vec<Member> {
            list.iter()
                .map(|(user, device)| Member {
                    user: user.clone(),
                    device: *device,
                })
                .collect()
        };
        self.emit(Event::MembersChanged {
            added: members(&review.added),
            removed: members(&review.removed),
            by,
            automatic,
        });
        if !review.added.is_empty()
            && let Err(error) = self.resend_state()
        {
            tracing::error!(%error, "cannot queue the re-sends after an add");
        }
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
