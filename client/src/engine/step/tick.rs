//! The timer: heartbeats, liveness, token renewal, the timed checks and the
//! surfacing of wedged groups (wire-transport: Heartbeats; client-runtime:
//! Connection lifecycle; group-membership: Own leaf rotation, Orphaned device
//! self-recovery; key-directory: Last-resort KeyPackage refresh).

use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime};

use protocol::wire_transport::{
    HEARTBEAT_INTERVAL, LINK_PROBE_TIMEOUT, SEND_ANSWER_WAIT, STREAM_IDLE_TIMEOUT,
};

use super::{Effect, JobSpec, LinkClock, PENDING_LINK_POLL, Sequenced, State, Upload, WEDGE_GRACE};
use crate::events::{ChatId, Event, MessageId, SendStatus};

/// What the shell read for the timed checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timers {
    /// Monotonic time, for the link poll and the wedge grace.
    pub now: Instant,
    /// The injectable clock, for rotation and the last-resort refresh.
    pub wall: SystemTime,
    /// The lobby's group id, once this device has it.
    pub main_id: Option<Vec<u8>>,
    /// Read only when [`State::upkeep_due`] said so.
    pub upkeep: Option<Upkeep>,
    /// This device's epoch in each group the server named an epoch for.
    pub local_epochs: BTreeMap<Vec<u8>, u64>,
    /// The stored stalled groups (lobby and open, joined DMs/named groups),
    /// read only while idle.
    pub stalled: Vec<(Vec<u8>, String)>,
}

/// The facts of the rotation and last-resort checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upkeep {
    /// The random delay before a due lobby rotation.
    pub jitter: Duration,
    /// The stored lobby, if any.
    pub lobby: Option<LobbyUpkeep>,
    /// When the last-resort KeyPackage was last uploaded.
    pub last_resort_uploaded_at: Option<SystemTime>,
    /// Whether this is an admin device.
    pub is_admin: bool,
    /// Whether the lobby holds the server's pending Removes.
    pub lobby_has_server_removes: bool,
    /// The joined, open, not stalled DMs and named groups.
    pub dms: Vec<DmUpkeep>,
}

/// The stored lobby's rotation facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyUpkeep {
    pub stalled: bool,
    pub own_leaf_updated_at: SystemTime,
    /// Whether the own leaf lists the core's current capabilities
    /// (message-padding: The own leaf lists the core's current capabilities);
    /// one that does not is updated at once, with no jitter.
    pub leaf_pads: bool,
}

/// A DM's or named group's rotation and server-Remove facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmUpkeep {
    pub group_id: Vec<u8>,
    pub own_leaf_updated_at: SystemTime,
    /// Whether the own leaf lists the padding marker; one that does not is due.
    pub leaf_pads: bool,
    pub has_server_removes: bool,
}

/// A wedged group's chat and the own messages held in it, read for
/// [`Effect::Surface`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub group_id: Vec<u8>,
    pub reason: String,
    /// Whether it is the lobby.
    pub is_main: bool,
    /// Its chat.
    pub chat: i64,
    /// Own messages in that chat still sending: local id and `msg_id`.
    pub held: Vec<(MessageId, [u8; 16])>,
}

impl<J, E: Sequenced> State<J, E> {
    /// Held envelopes left by a step that failed, and a queued upload whose
    /// retry is due; then the link checks.
    pub(super) fn tick(&mut self, now: Instant) -> Vec<Effect<J, E>> {
        let mut out = Vec::new();
        if !self.deferred.is_empty()
            && self
                .own_commit
                .as_ref()
                .is_none_or(|own| own.accepted.is_some())
        {
            out.push(Effect::ProcessDeferred);
        }
        if self.link.is_some() && self.upload_due(now) {
            out.push(Effect::FlushOutbox);
        }
        out.push(Effect::LinkChecks);
        out
    }

    /// A heartbeat the server must answer within [`LINK_PROBE_TIMEOUT`]; a probe
    /// already waiting keeps its deadline.
    pub(super) fn probe(&mut self, now: Instant) -> Vec<Effect<J, E>> {
        let Some(link) = self.link.as_mut() else {
            return Vec::new();
        };
        link.probed_at.get_or_insert(now);
        vec![Effect::Heartbeat]
    }

    /// Whether an envelope has waited [`SEND_ANSWER_WAIT`] with nothing back and
    /// no probe out. An upload on the same connection can delay the answer.
    fn send_unanswered(&self, link: &LinkClock, now: Instant) -> bool {
        link.probed_at.is_none()
            && link
                .unanswered_since
                .is_some_and(|at| now.saturating_duration_since(at) >= SEND_ANSWER_WAIT)
            && !self
                .uploads
                .values()
                .any(|upload| matches!(upload, Upload::Running { .. }))
    }

    /// Heartbeat, the probe and idle timeouts, token renewal, then history retries, the
    /// timed checks and the outbox.
    pub(super) fn link_tick(&mut self, now: Instant, wall: SystemTime) -> Vec<Effect<J, E>> {
        let Some(link) = self.link else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if self.send_unanswered(&link, now) {
            out.extend(self.probe(now));
        } else if now.saturating_duration_since(link.last_sent) >= HEARTBEAT_INTERVAL {
            out.push(Effect::Heartbeat);
        }
        if link
            .probed_at
            .is_some_and(|at| now.saturating_duration_since(at) >= LINK_PROBE_TIMEOUT)
        {
            return vec![Effect::DropLink("no answer to a heartbeat")];
        }
        if now.saturating_duration_since(link.last_received) > STREAM_IDLE_TIMEOUT {
            out.push(Effect::DropLink("the server went quiet"));
            return out;
        }
        if wall >= link.renew_at {
            out.push(Effect::RenewToken);
        }
        out.extend([Effect::RetryHistory, Effect::Timers, Effect::FlushOutbox]);
        out
    }

    /// Whether the rotation and last-resort checks are due: their interval
    /// passed and the engine is idle.
    pub fn upkeep_due(&self, wall: SystemTime) -> bool {
        let due = self.last_rotation_check.is_none_or(|last| {
            wall.duration_since(last).unwrap_or_default()
                >= protocol::group_membership::ROTATION_CHECK_INTERVAL
        });
        due && self.idle()
    }

    /// Own-leaf rotation, last-resort refresh, the server's pending Removes,
    /// linked devices waiting to be added, then the wedge check.
    pub(super) fn timers(&mut self, timers: Timers) -> Vec<Effect<J, E>> {
        let Timers {
            now,
            wall,
            main_id,
            upkeep,
            local_epochs,
            stalled,
        } = timers;
        let mut out = Vec::new();
        if self.upkeep_due(wall)
            && let Some(upkeep) = upkeep
        {
            self.last_rotation_check = Some(wall);
            self.upkeep(&upkeep, main_id.as_deref(), wall, &mut out);
        }
        if let Some(at) = self.rotation_at
            && wall >= at
        {
            self.rotation_at = None;
            if let Some(group_id) = main_id {
                out.push(Effect::Queue(JobSpec::Rotate { group_id }));
            }
        }
        if now.saturating_duration_since(self.last_link_poll) >= PENDING_LINK_POLL {
            self.last_link_poll = now;
            out.push(Effect::PollLinks);
        }
        out.extend(self.check_wedged(now, &local_epochs, stalled));
        out
    }

    fn upkeep(
        &mut self,
        upkeep: &Upkeep,
        main_id: Option<&[u8]>,
        wall: SystemTime,
        out: &mut Vec<Effect<J, E>>,
    ) {
        if let Some(lobby) = upkeep.lobby
            && !lobby.stalled
        {
            if !lobby.leaf_pads {
                // group-membership: Own leaf rotation. After an app update the
                // leaf re-announces the core's capabilities at once: devices
                // update at different times, so there is no crowd to spread.
                if let Some(group_id) = main_id {
                    tracing::info!("own leaf lacks the current capabilities; updating it now");
                    self.rotation_at = None;
                    out.push(Effect::Queue(JobSpec::Rotate {
                        group_id: group_id.to_vec(),
                    }));
                }
            } else if self.rotation_at.is_none()
                && crate::keys::own_leaf_due(lobby.own_leaf_updated_at, wall, lobby.leaf_pads)
            {
                // The weekly rotation waits its jitter, so devices that joined
                // together do not all commit at the same moment.
                tracing::info!("own leaf is due for rotation");
                self.rotation_at = Some(wall + upkeep.jitter);
            }
        }
        if crate::keys::last_resort_due(upkeep.last_resort_uploaded_at, wall) {
            out.push(Effect::Queue(JobSpec::UploadKeyPackages {
                remaining: None,
            }));
        }
        if upkeep.is_admin
            && upkeep.lobby_has_server_removes
            && let Some(group_id) = main_id
        {
            out.push(Effect::Queue(JobSpec::CommitServerRemoves {
                group_id: group_id.to_vec(),
            }));
        }
        // change `dms`: the same upkeep in each DM. Any member commits a DM's
        // pending server Removes; no admin is in a DM.
        for dm in &upkeep.dms {
            if crate::keys::own_leaf_due(dm.own_leaf_updated_at, wall, dm.leaf_pads) {
                out.push(Effect::Queue(JobSpec::Rotate {
                    group_id: dm.group_id.clone(),
                }));
            }
            if dm.has_server_removes {
                out.push(Effect::Queue(JobSpec::CommitServerRemoves {
                    group_id: dm.group_id.clone(),
                }));
            }
        }
    }

    /// group-membership: Orphaned device self-recovery, in every group kind.
    /// Once caught up (idle), a group this device sits behind the server's
    /// epoch in, with nothing arriving for [`WEDGE_GRACE`], is wedged; each
    /// wedged or stalled group is then surfaced.
    fn check_wedged(
        &mut self,
        now: Instant,
        local_epochs: &BTreeMap<Vec<u8>, u64>,
        stalled: Vec<(Vec<u8>, String)>,
    ) -> Vec<Effect<J, E>> {
        if !self.idle() {
            return Vec::new();
        }
        if now.saturating_duration_since(self.quiet_since) >= WEDGE_GRACE {
            let behind: Vec<(Vec<u8>, u64, u64)> = self
                .server_epochs
                .iter()
                .filter(|(group_id, _)| !self.wedged.contains_key(*group_id))
                .filter_map(|(group_id, hint)| {
                    let epoch = *local_epochs.get(group_id)?;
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
        self.wedged_groups(stalled)
            .into_iter()
            .map(|(group_id, reason)| Effect::Surface { group_id, reason })
            .collect()
    }

    /// Reports a wedged group's chat and held messages out of sync (once
    /// each) and asks to be re-added to it (once per connection).
    pub(super) fn surface(&mut self, surface: Surface) -> Vec<Effect<J, E>> {
        let Surface {
            group_id,
            reason,
            is_main,
            chat,
            held,
        } = surface;
        let mut out = Vec::new();
        if self.wedged_readd_asked.insert(group_id.clone()) {
            tracing::info!(reason, "wedged behind a group; asking to be re-added");
            out.push(Effect::Queue(JobSpec::RequestReadd {
                refused_seq: 0,
                reason,
                wedged: true,
                group_id: if is_main {
                    Vec::new()
                } else {
                    group_id.clone()
                },
            }));
        }
        if self.out_of_sync.insert(group_id) {
            out.push(Effect::Emit(Event::OutOfSync { chat: ChatId(chat) }));
        }
        for (id, msg_id) in held {
            if !self.apps_in_flight.contains_key(&msg_id) && self.out_of_sync_msgs.insert(id) {
                out.push(Effect::Emit(Event::SendStatus {
                    id,
                    status: SendStatus::OutOfSync,
                }));
            }
        }
        out
    }
}
