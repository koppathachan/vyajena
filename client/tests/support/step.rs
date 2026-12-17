//! Driving `client::engine::step` without a server: an envelope type, a
//! connected state and the own commit in flight.

use std::time::{Duration, Instant, SystemTime};

use client::engine::step::{EnvelopeKind, Input, OwnCommit, Sequenced, State};

/// An envelope as the step reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env {
    pub group: Vec<u8>,
    pub seq: u64,
    pub kind: EnvelopeKind,
}

impl Sequenced for Env {
    fn group_id(&self) -> &[u8] {
        &self.group
    }

    fn server_seq(&self) -> u64 {
        self.seq
    }

    fn kind(&self) -> EnvelopeKind {
        self.kind
    }
}

/// The step with jobs named by a label.
pub type Step = State<&'static str, Env>;

/// The lobby's group id in these tests.
pub const LOBBY: &[u8] = b"lobby";

/// A DM's group id in these tests.
pub const DM: &[u8] = b"dm-with-bob";

/// An envelope in `group` at `seq`.
pub fn env(group: &[u8], seq: u64, kind: EnvelopeKind) -> Env {
    Env {
        group: group.to_vec(),
        seq,
        kind,
    }
}

/// A wall-clock time far from the epoch.
pub fn wall() -> SystemTime {
    crate::support::start_time()
}

/// A state whose link came up at `now`, its token due a day later.
pub fn connected(now: Instant) -> Step {
    let mut state = Step::new(now);
    state.step(Input::LinkUp {
        now,
        renew_at: wall() + Duration::from_secs(86_400),
    });
    state
}

/// An own commit for `job` in `group`, not yet sent.
pub fn own_commit(job: &'static str, group: &[u8]) -> OwnCommit<&'static str> {
    OwnCommit::new([7; 16], vec![1, 2, 3], String::new(), group.to_vec(), job)
}
