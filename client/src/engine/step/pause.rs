//! When this device does what the server asks of a group's members
//! (device-pause: A quiet device is paused). Several members are asked at once:
//! each waits a random moment, so one commit usually answers for all, and the
//! others find nothing left to do.

use std::time::{Duration, Instant};

use super::{Effect, JobSpec, Sequenced, State};
use crate::membership::pause::Owed;

/// The longest a member waits before it commits an upkeep.
pub const MAX_UPKEEP_DELAY: Duration = Duration::from_secs(3);

/// What the server last asked for in a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwedUpkeep {
    /// The work.
    pub owed: Owed,
    /// When it is queued; `None` once it was.
    pub due: Option<Instant>,
}

impl<J, E: Sequenced> State<J, E> {
    /// The server names the whole work each time, so the newest frame replaces
    /// an older one; the wait does not start over.
    pub(super) fn membership_upkeep(&mut self, group_id: Vec<u8>, owed: Owed, due: Instant) {
        let waiting = self.owed_upkeep.get(&group_id).and_then(|owed| owed.due);
        let due = Some(waiting.map_or(due, |waiting| waiting.min(due)));
        self.owed_upkeep.insert(group_id, OwedUpkeep { owed, due });
    }

    /// Queues the upkeeps whose wait is over.
    pub(super) fn due_upkeeps(&mut self, now: Instant) -> Vec<Effect<J, E>> {
        if !self.idle() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (group_id, upkeep) in &mut self.owed_upkeep {
            if upkeep.due.is_some_and(|due| now >= due) {
                upkeep.due = None;
                out.push(Effect::Queue(JobSpec::MembershipUpkeep {
                    group_id: group_id.clone(),
                }));
            }
        }
        out
    }
}
