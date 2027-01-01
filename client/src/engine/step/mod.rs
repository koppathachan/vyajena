//! The engine's decisions as a pure step (test-pyramid design D4, D5).
//!
//! ```text
//! stream / commands / tick -> Engine (async shell) -> Input + now
//!                                                       |
//!                              State::step (pure)  <----+
//!                                     |
//!                              Vec<Effect>  -> shell runs them in order:
//!                              send, store transaction, emit, queue a job
//! ```
//!
//! [`State`] is the engine's bookkeeping as plain data: the link's timers,
//! the own commit in flight, the envelopes held behind it, the epochs the
//! server named, wedged groups, re-add prompts, upload retries. One
//! [`Input`] (a tick carrying the time, an envelope with its group's stored
//! progress, a send result, a notice, the result of MLS processing given as
//! data) changes the state and returns the [`Effect`]s for the shell to run
//! in order. The step reads no clock, opens no connection and touches no
//! store: time and facts arrive in the input. MLS processing stays in the
//! shell; its result reaches the step as data.
//!
//! An internal API: public so the crate's tests can drive it without a
//! server. Apps go through [`crate::Client`] only.
//!
//! `J` is the shell's job type (the own commit's job comes back in
//! [`Effect::QueueFront`] and [`Effect::FailJob`]); `E` is the envelope type,
//! read through [`Sequenced`].

pub mod game_exit;
mod handshake;
pub mod hidden;
mod order;
pub mod pause;
mod read_state;
mod recovery;
pub mod rejoin;
pub mod switches;
mod tick;
mod unread;
mod uploads;
pub mod vyrds;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant, SystemTime};

use crate::events::{DeviceId, Event, MessageId, UserId};
use crate::notification::AdminEventKind;

pub use handshake::{
    DeviceNotice, JoinNotice, Joined, JoinedKind, Merged, RemovedNotice, ServerRemoves, Standing,
    server_removes,
};
pub use order::{GroupRow, OwnOutcome, Rejection};
pub use read_state::ReadPush;
pub use recovery::{JobSpec, Resume, StoredCommit, recover_job, resume};
pub use tick::{DmUpkeep, LobbyUpkeep, Surface, Timers, Upkeep};
pub use unread::{RowKind, UnreadRow, is_unread};
pub use uploads::{
    MAX_BLOB_EXHAUSTED_RETRIES, MAX_BLOB_UNAVAILABLE_RETRIES, UPLOAD_RETRY_DELAY, Upload,
    UploadEnd, UploadStart, UploadVerdict,
};

/// How often a device retries adding a device it linked that has not
/// uploaded KeyPackages yet.
pub const PENDING_LINK_POLL: Duration = Duration::from_secs(1);

/// group-membership: Orphaned device self-recovery. How long a device behind
/// the epoch the server named in `STALE_EPOCH` stays idle, with no frame
/// received, before the group counts as wedged (change `fix-device-send-wedge`).
pub const WEDGE_GRACE: Duration = Duration::from_secs(5);

/// client-runtime: No envelope is skipped. How many times the core tries to
/// apply the same envelope (or merge its own accepted commit) before it stalls
/// the group and recovers it with a re-add. Tries while the database could not be
/// used do not count.
pub const MAX_COMMIT_APPLY_FAILURES: u32 = 3;

/// Why an envelope or the own commit could not be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub reason: String,
    /// The database could not be used at that moment (an iPhone locks its file
    /// with the screen), which says nothing about the envelope.
    pub store_unavailable: bool,
}

/// What an envelope carries, as far as ordering goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeKind {
    Commit,
    Proposal,
    Application,
    Welcome,
    /// Unspecified or unknown: recorded and acknowledged.
    Other,
}

/// What the step reads of an envelope.
pub trait Sequenced {
    /// The group it was sequenced in.
    fn group_id(&self) -> &[u8];
    /// Its position in that group.
    fn server_seq(&self) -> u64;
    /// What it carries.
    fn kind(&self) -> EnvelopeKind;
}

/// The timers of the open `Connect` stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkClock {
    /// When a frame last went out.
    pub last_sent: Instant,
    /// When a frame last came in.
    pub last_received: Instant,
    /// When a probe went out that nothing has answered yet.
    pub probed_at: Option<Instant>,
    /// When the first envelope went out since a frame last came in.
    pub unanswered_since: Option<Instant>,
    /// When the session token is due for renewal (client clock).
    pub renew_at: SystemTime,
}

/// The own commit in flight (one at a time: OpenMLS keeps one pending
/// commit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnCommit<J> {
    /// The envelope's `msg_id`, matched against send results.
    pub msg_id: [u8; 16],
    /// The stored envelope, resent identically.
    pub envelope: Vec<u8>,
    /// The recoverable record stored with it.
    pub purpose: String,
    /// The group the commit is for.
    pub group_id: Vec<u8>,
    /// The job that staged it.
    pub job: J,
    /// Whether it went out on the current link.
    pub sent: bool,
    /// `Accepted` arrived with this `server_seq`; merged once the held
    /// envelopes below it are read.
    pub accepted: Option<u64>,
    /// How many times merging it after `Accepted` failed (client-runtime: No
    /// commit is skipped).
    pub merge_failures: u32,
    /// Set for an external commit, by which this device puts itself back
    /// (self-rejoin: A device returns without help).
    pub external: Option<rejoin::External>,
}

impl<J> OwnCommit<J> {
    /// A commit staged for `job`, not yet sent.
    pub fn new(
        msg_id: [u8; 16],
        envelope: Vec<u8>,
        purpose: String,
        group_id: Vec<u8>,
        job: J,
    ) -> Self {
        Self {
            msg_id,
            envelope,
            purpose,
            group_id,
            job,
            sent: false,
            accepted: None,
            merge_failures: 0,
            external: None,
        }
    }
}

/// Why a job failed, for the shell to turn into its error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobFailure {
    /// The server rejected the commit with this reason name.
    Rejected(String),
    /// The group stalled with this reason.
    Stalled(String),
}

/// The engine's bookkeeping. Fields are public: tests build the state they
/// need directly.
#[derive(Debug)]
pub struct State<J, E> {
    /// The open stream's timers; `None` while disconnected.
    pub link: Option<LinkClock>,
    /// When the last frame arrived (or the link came up): jobs wait for a
    /// quiet stream, and a wedge for a long one.
    pub quiet_since: Instant,
    /// The own commit in flight.
    pub own_commit: Option<OwnCommit<J>>,
    /// Incoming envelopes held while an own commit waits for its result.
    pub deferred: VecDeque<E>,
    /// The held envelopes are being processed (so one taken from the front
    /// is not held again behind the rest).
    pub draining: bool,
    /// Own application messages sent on the current link and waiting for
    /// their result, by `msg_id`.
    pub apps_in_flight: BTreeMap<[u8; 16], MessageId>,
    /// The epoch the server said each group is at (from `STALE_EPOCH`).
    pub server_epochs: BTreeMap<Vec<u8>, u64>,
    /// Groups the server says this device was paused in by a commit it no longer
    /// keeps, so the own copy still shows the old leaf (self-rejoin: A device
    /// returns without help).
    pub unseen_pauses: BTreeSet<Vec<u8>>,
    /// When the rotation and last-resort checks last ran.
    pub last_rotation_check: Option<SystemTime>,
    /// When the lobby's own leaf is rotated (jittered once due).
    pub rotation_at: Option<SystemTime>,
    /// When the pending linked devices were last polled.
    pub last_link_poll: Instant,
    /// Groups already surfaced as out of sync (emitted once). Cleared on
    /// re-add.
    pub out_of_sync: BTreeSet<Vec<u8>>,
    /// Own messages already reported out of sync. Cleared on re-add.
    pub out_of_sync_msgs: BTreeSet<MessageId>,
    /// Groups this device asked to be back in on this link, by its own external
    /// commit or a re-add.
    pub wedged_readd_asked: BTreeSet<Vec<u8>>,
    /// Groups this device cannot follow until re-added, with why.
    pub wedged: BTreeMap<Vec<u8>, String>,
    /// Failed attempts to process an envelope, by group and `server_seq`.
    pub apply_failures: BTreeMap<(Vec<u8>, u64), u32>,
    /// The blob uploads of queued media messages.
    pub uploads: BTreeMap<MessageId, Upload>,
    /// Whether this link delivered all the server held for this device.
    pub backlog: rejoin::Backlog,
    /// Refused external commits on this link, by group.
    pub rejoin_refusals: BTreeMap<Vec<u8>, u32>,
    /// What the server asked for on this link in each group.
    pub owed_upkeep: BTreeMap<Vec<u8>, pause::OwedUpkeep>,
}

/// One thing that happened, with the facts the step needs.
#[derive(Debug)]
pub enum Input<E> {
    /// The engine's timer fired.
    Tick { now: Instant },
    /// The link checks of a tick, after the held envelopes and uploads ran.
    LinkTick { now: Instant, wall: SystemTime },
    /// The timed checks, with what the shell read for them.
    Timers(Timers),
    /// A wedged group's chat and held messages, read for [`Effect::Surface`].
    Surface(Surface),
    /// A `Connect` stream opened.
    LinkUp { now: Instant, renew_at: SystemTime },
    /// The network changed: check that the open link still carries frames.
    Probe { now: Instant },
    /// The session token was renewed on the open link.
    Renewed { renew_at: SystemTime },
    /// The link dropped: the server delivers the unacked envelopes again.
    LinkLost,
    /// The server revoked this device.
    Revoked,
    /// An envelope from the stream, with its group's stored progress
    /// (`None`: no group with that id is stored).
    Envelope {
        envelope: E,
        group: Option<GroupRow>,
    },
    /// Processing an envelope ended; `Err` carries why it failed.
    Applied {
        group_id: Vec<u8>,
        server_seq: u64,
        welcome: bool,
        outcome: Result<(), Failure>,
    },
    /// A send result for `msg_id` (only the own commit's is decided here).
    OwnResult {
        msg_id: [u8; 16],
        outcome: OwnOutcome,
    },
    /// The rejected own commit's staged state was cleared.
    OwnRejected(Rejection),
    /// Merging the accepted own commit failed; the shell put the commit back.
    OwnMergeFailed { failure: Failure },
    /// The server says a device asks to be back in a group. `standing`: what
    /// this device's own copy says of it; `seen`: its leaf key there.
    RejoinNotice {
        notice: DeviceNotice,
        standing: Standing,
        seen: Option<Vec<u8>>,
    },
    /// The server's advisory remove prompt (an extra non-roster device).
    RemovePrompt(DeviceNotice),
    /// A device waits to be added.
    JoinNotice(JoinNotice),
    /// A proposal was stored (or skipped).
    ProposalStored {
        group_id: Vec<u8>,
        server_seq: u64,
        from_server: bool,
        is_dm: bool,
        is_admin: bool,
    },
    /// The server's "you were unreachable" notice.
    RemovedNotice(RemovedNotice),
    /// The server paused this device in `group_id` by a commit it no longer keeps.
    PausedUnseen { group_id: Vec<u8> },
    /// A commit (another member's or the own one) was merged.
    CommitMerged(Merged),
    /// A Welcome cannot be used. `kind`: its group's kind, `None` if it could
    /// not even be staged.
    WelcomeUnusable {
        group_id: Vec<u8>,
        server_seq: u64,
        reason: String,
        kind: Option<protocol::group_membership::GroupKind>,
    },
    /// This device joined a group from a checked Welcome.
    Joined(Joined),
    /// The user asked to re-sync; `stalled`: the stored stalled groups.
    Resync { stalled: Vec<(Vec<u8>, String)> },
    /// The server answered a heartbeat: all it held was delivered before.
    BacklogRead,
    /// The server asks this member to do `owed` in the group, at `due`.
    MembershipUpkeep {
        group_id: Vec<u8>,
        owed: crate::membership::pause::Owed,
        due: Instant,
    },
    /// No external commit could be sent for the group.
    RejoinFailed {
        group_id: Vec<u8>,
        is_main: bool,
        failure: rejoin::RejoinFailure,
    },
    /// The own external commit was accepted and its group joined.
    Returned { group_id: Vec<u8>, is_main: bool },
}

/// What the shell does, in order. An effect that fails ends the run; the rest
/// are not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect<J, E> {
    /// Process the held envelopes.
    ProcessDeferred,
    /// Send what the outbox holds.
    FlushOutbox,
    /// Run the link checks: feed [`Input::LinkTick`].
    LinkChecks,
    /// Send a heartbeat (wire-transport: Heartbeats).
    Heartbeat,
    /// Drop the link with this reason and reconnect.
    DropLink(&'static str),
    /// Renew the session token on the open link; if that fails, stop.
    RenewToken,
    /// Retry the unanswered history requests.
    RetryHistory,
    /// Read the facts and feed [`Input::Timers`].
    Timers,
    /// Queue an add for each pending linked device.
    PollLinks,
    /// Read the wedged group's chat and held messages and feed
    /// [`Input::Surface`].
    Surface { group_id: Vec<u8>, reason: String },
    /// Queue a job (unless an equal one is queued).
    Queue(JobSpec),
    /// Put a job back at the front of the queue.
    QueueFront(J),
    /// End a job with an error.
    FailJob { job: J, failure: JobFailure },
    /// Acknowledge up to `server_seq` in `group_id`.
    Ack { group_id: Vec<u8>, server_seq: u64 },
    /// Hold the envelope behind the own commit.
    Hold(E),
    /// Merge the accepted own commit.
    MergeOwn,
    /// Send the own commit in flight.
    SendOwn,
    /// Process a commit, proposal or application message.
    Process(E),
    /// Check and join from a Welcome.
    Welcome(E),
    /// Record the envelope as processed and acknowledge it, reading nothing.
    Skip(E),
    /// Fail the current step so the link drops and the server delivers again.
    Redeliver,
    /// Stop following the group: record why and acknowledge `server_seq`.
    Stall {
        group_id: Vec<u8>,
        server_seq: u64,
        reason: String,
    },
    /// Clear the own staged commit in the group and its stored record.
    ClearPending { group_id: Vec<u8> },
    /// Feed [`Input::OwnRejected`].
    Reject(Rejection),
    /// Record the group as stalled with this reason.
    SetStalled { group_id: Vec<u8>, reason: String },
    /// Tell the UI.
    Emit(Event),
    /// Ask the user whether a device may be back in a group.
    AskReadd {
        group_id: Vec<u8>,
        user: UserId,
        device: DeviceId,
    },
    /// Store a local admin-event notification for the group.
    AdminEvent {
        kind: AdminEventKind,
        group_id: Vec<u8>,
    },
    /// An admin re-sends a named group's name and channel directory to the
    /// devices just added.
    ResendNamedState { group_id: Vec<u8> },
    /// Queue the re-sends the lobby's added devices need.
    ResendState,
    /// A user's identity key changed: drop their profile and warn the UI.
    IdentityKeyChanged(UserId),
    /// Ask an own device to backfill the group's history.
    RequestHistory { group_id: Vec<u8> },
    /// Present this device's member reference for the group's roster.
    PresentMemberRef { group_id: Vec<u8> },
    /// The pet starves for the time this device was unreachable.
    PetStarved { missed_ms: i64, now_ms: i64 },
}

impl<J, E: Sequenced> State<J, E> {
    /// The state of an engine that has not connected yet.
    pub fn new(now: Instant) -> Self {
        Self {
            link: None,
            quiet_since: now,
            own_commit: None,
            deferred: VecDeque::new(),
            draining: false,
            apps_in_flight: BTreeMap::new(),
            server_epochs: BTreeMap::new(),
            unseen_pauses: BTreeSet::new(),
            last_rotation_check: None,
            rotation_at: None,
            last_link_poll: now,
            out_of_sync: BTreeSet::new(),
            out_of_sync_msgs: BTreeSet::new(),
            wedged_readd_asked: BTreeSet::new(),
            wedged: BTreeMap::new(),
            apply_failures: BTreeMap::new(),
            uploads: BTreeMap::new(),
            backlog: rejoin::Backlog::default(),
            rejoin_refusals: BTreeMap::new(),
            owed_upkeep: BTreeMap::new(),
        }
    }

    /// Applies one input and returns what the shell does next, in order.
    pub fn step(&mut self, input: Input<E>) -> Vec<Effect<J, E>> {
        match input {
            Input::Tick { now } => self.tick(now),
            Input::LinkTick { now, wall } => self.link_tick(now, wall),
            Input::Timers(timers) => self.timers(timers),
            Input::Surface(surface) => self.surface(surface),
            Input::LinkUp { now, renew_at } => self.link_up(now, renew_at),
            Input::Probe { now } => self.probe(now),
            Input::Renewed { renew_at } => {
                if let Some(link) = self.link.as_mut() {
                    link.renew_at = renew_at;
                }
                Vec::new()
            }
            Input::LinkLost => {
                self.link_lost();
                Vec::new()
            }
            Input::Revoked => {
                self.revoked();
                Vec::new()
            }
            Input::Envelope { envelope, group } => self.route(envelope, group),
            Input::Applied {
                group_id,
                server_seq,
                welcome,
                outcome,
            } => self.applied(group_id, server_seq, welcome, outcome),
            Input::OwnResult { msg_id, outcome } => self.own_result(msg_id, outcome),
            Input::OwnRejected(rejection) => self.own_rejected(rejection),
            Input::OwnMergeFailed { failure } => self.own_merge_failed(&failure),
            Input::RejoinNotice {
                notice,
                standing,
                seen,
            } => handshake::rejoin_notice(notice, standing, seen),
            Input::RemovePrompt(notice) => self.remove_prompt(notice),
            Input::JoinNotice(notice) => self.join_notice(notice),
            Input::ProposalStored {
                group_id,
                server_seq,
                from_server,
                is_dm,
                is_admin,
            } => proposal_stored(group_id, server_seq, from_server && (is_dm || is_admin)),
            Input::RemovedNotice(notice) => removed_notice(&notice),
            Input::PausedUnseen { group_id } => {
                self.unseen_pauses.insert(group_id);
                Vec::new()
            }
            Input::CommitMerged(merged) => merged.effects(),
            Input::WelcomeUnusable {
                group_id,
                server_seq,
                reason,
                kind,
            } => welcome_unusable(group_id, server_seq, reason, kind),
            Input::Joined(joined) => self.joined(joined),
            Input::Resync { stalled } => self.resync(stalled),
            Input::BacklogRead => {
                self.backlog = rejoin::Backlog::Read;
                Vec::new()
            }
            Input::MembershipUpkeep {
                group_id,
                owed,
                due,
            } => {
                self.membership_upkeep(group_id, owed, due);
                Vec::new()
            }
            Input::RejoinFailed {
                group_id,
                is_main,
                failure,
            } => self.rejoin_failed(group_id, is_main, failure),
            Input::Returned { group_id, is_main } => self.returned(group_id, is_main),
        }
    }

    /// Connected, nothing in flight, nothing held.
    pub fn idle(&self) -> bool {
        self.link.is_some() && self.own_commit.is_none() && self.deferred.is_empty()
    }

    /// A frame arrived at `now`.
    pub fn received(&mut self, now: Instant) {
        if let Some(link) = self.link.as_mut() {
            link.last_received = now;
            link.probed_at = None;
            link.unanswered_since = None;
        }
        self.quiet_since = now;
    }

    /// An envelope, which the server answers, went out at `now`.
    pub fn sent_envelope(&mut self, now: Instant) {
        if let Some(link) = self.link.as_mut() {
            link.unanswered_since.get_or_insert(now);
        }
        self.sent(now);
    }

    /// A frame went out at `now`.
    pub fn sent(&mut self, now: Instant) {
        if let Some(link) = self.link.as_mut() {
            link.last_sent = now;
        }
    }

    /// Whether the next job may run: idle with one queued, and caught up to
    /// every epoch the server named after a `STALE_EPOCH`, unless this device
    /// stopped following that group. A wedged group never catches up, so it
    /// does not block the queue (otherwise its own re-add could never run).
    /// `local_epoch` is a group's epoch here (`None`: not held); `follows`
    /// whether it is stored and not stalled.
    pub fn can_run_job(
        &self,
        queued: bool,
        local_epoch: impl Fn(&[u8]) -> Option<u64>,
        follows: impl Fn(&[u8]) -> bool,
    ) -> bool {
        if !self.idle() || !queued {
            return false;
        }
        self.server_epochs.iter().all(|(group_id, hint)| {
            self.wedged.contains_key(group_id)
                || local_epoch(group_id).is_none_or(|epoch| epoch >= *hint)
                || !follows(group_id)
        })
    }

    /// Records that this device cannot follow `group_id` until re-added.
    pub fn mark_wedged(&mut self, group_id: &[u8], reason: String) {
        if self.wedged.contains_key(group_id) {
            return;
        }
        tracing::warn!(reason = %reason, "this device cannot follow a group; it will ask to be re-added");
        self.wedged.insert(group_id.to_vec(), reason);
    }

    /// Every group this device cannot follow, with why: the sticky wedges and
    /// the stored `stalled` groups, whose reason counts first. Inactivity does not
    /// wedge a group (Liveness never ends a membership).
    pub fn wedged_groups(&self, stalled: Vec<(Vec<u8>, String)>) -> Vec<(Vec<u8>, String)> {
        let mut groups = self.wedged.clone();
        for (group_id, why) in stalled {
            groups.insert(group_id, why);
        }
        groups.into_iter().collect()
    }

    /// This device joined `group_id` again from a Welcome: whatever wedged it
    /// is over. Returns whether it was out of sync.
    pub fn rejoined(&mut self, group_id: &[u8]) -> bool {
        self.wedged.remove(group_id);
        self.server_epochs.remove(group_id);
        self.unseen_pauses.remove(group_id);
        self.wedged_readd_asked.remove(group_id);
        self.apply_failures.retain(|(g, _), _| g != group_id);
        let was = self.out_of_sync.remove(group_id);
        if was {
            self.out_of_sync_msgs.clear();
        }
        was
    }

    /// What sending the own commit in flight on the current link takes:
    /// nothing if there is none, it went out already or there is no link;
    /// merging if it was accepted; else sending it.
    pub fn resend_own(&self) -> Option<Effect<J, E>> {
        let own = self.own_commit.as_ref()?;
        if own.sent || self.link.is_none() {
            return None;
        }
        Some(if own.accepted.is_some() {
            Effect::MergeOwn
        } else {
            Effect::SendOwn
        })
    }

    /// The link came up: its timers start, the timed checks run again soon,
    /// uploads waiting to retry go at once, and the own commit is resent.
    fn link_up(&mut self, now: Instant, renew_at: SystemTime) -> Vec<Effect<J, E>> {
        self.link = Some(LinkClock {
            last_sent: now,
            last_received: now,
            probed_at: None,
            unanswered_since: None,
            renew_at,
        });
        self.quiet_since = now;
        self.last_rotation_check = None;
        self.retry_uploads_now();
        self.resend_own().into_iter().collect()
    }

    /// Held envelopes were not acked (acks are cumulative and stop before the
    /// first held one), so the server delivers them again; own messages in
    /// flight are sent again with the same bytes; each new link re-detects a
    /// wedge and re-asks.
    fn link_lost(&mut self) {
        self.link = None;
        self.deferred.clear();
        self.apps_in_flight.clear();
        self.wedged_readd_asked.clear();
        self.backlog = rejoin::Backlog::Unknown;
        self.rejoin_refusals.clear();
        self.owed_upkeep.clear();
        if let Some(own) = self.own_commit.as_mut() {
            own.sent = false;
        }
    }

    fn revoked(&mut self) {
        self.link = None;
        self.deferred.clear();
        self.apps_in_flight.clear();
        if let Some(own) = self.own_commit.as_mut() {
            own.sent = false;
        }
    }

    /// app-ui: Out-of-sync re-sync affordance. Ask again for every wedged
    /// group on the next idle tick; with none, ask for the lobby.
    fn resync(&mut self, stalled: Vec<(Vec<u8>, String)>) -> Vec<Effect<J, E>> {
        let groups = self.wedged_groups(stalled);
        if groups.is_empty() {
            return vec![Effect::Queue(JobSpec::RequestReadd {
                refused_seq: 0,
                reason: "re-sync".into(),
                wedged: true,
                group_id: Vec::new(),
            })];
        }
        for (group_id, _) in groups {
            self.wedged_readd_asked.remove(&group_id);
        }
        Vec::new()
    }
}

/// group-membership: Inactive devices are kept out. A server proposal is
/// committed by admin devices in the lobby and named groups and by any member
/// in a DM; the proposal is acknowledged either way.
fn proposal_stored<J, E>(group_id: Vec<u8>, server_seq: u64, commit: bool) -> Vec<Effect<J, E>> {
    let mut out = Vec::new();
    if commit {
        out.push(Effect::Queue(JobSpec::CommitServerRemoves {
            group_id: group_id.clone(),
        }));
    }
    out.push(Effect::Ack {
        group_id,
        server_seq,
    });
    out
}

/// group-membership: Inactive devices are kept out; Liveness never ends a
/// membership. Being marked undeliverable does not remove this device: nothing is
/// stalled or wedged. Outside a DM, and with a group, the pet starves and the
/// UI is told since when.
fn removed_notice<J, E>(notice: &RemovedNotice) -> Vec<Effect<J, E>> {
    if notice.in_dm || !notice.has_group {
        return Vec::new();
    }
    let now_ms = crate::pet::ms(notice.wall);
    let missed_ms = notice.missed_since.map_or(now_ms, crate::pet::ms);
    let mut out = vec![Effect::PetStarved { missed_ms, now_ms }];
    if let Some(missed_since) = notice.missed_since {
        out.push(Effect::Emit(Event::RemovedForInactivity { missed_since }));
    }
    out
}

/// A Welcome this device cannot use. In the lobby (or one that could not be
/// staged): say why, acknowledge it and ask to be added again
/// (group-membership: Re-add after an unusable Welcome). A DM's or named
/// group's is only acknowledged: not worth a lobby re-add.
fn welcome_unusable<J, E>(
    group_id: Vec<u8>,
    server_seq: u64,
    reason: String,
    kind: Option<protocol::group_membership::GroupKind>,
) -> Vec<Effect<J, E>> {
    use protocol::group_membership::GroupKind;
    let side =
        kind.is_some_and(|kind| kind == GroupKind::Dm || crate::mls::group::kind_named_like(kind));
    if side {
        return vec![Effect::Ack {
            group_id,
            server_seq,
        }];
    }
    refuse_welcome(group_id, server_seq, reason)
}

/// Say why, acknowledge, ask to be added again.
fn refuse_welcome<J, E>(group_id: Vec<u8>, server_seq: u64, reason: String) -> Vec<Effect<J, E>> {
    vec![
        Effect::Emit(Event::CommitRefused {
            reason: reason.clone(),
        }),
        Effect::Ack {
            group_id: group_id.clone(),
            server_seq,
        },
        Effect::Queue(JobSpec::RequestReadd {
            refused_seq: server_seq,
            reason,
            wedged: false,
            group_id,
        }),
    ]
}
