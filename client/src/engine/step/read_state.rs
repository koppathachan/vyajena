//! read-state-sync: when a device pushes its local reads to its own connected
//! devices (Read state converges across a user's devices). Reads coalesce: every
//! chat read within [`PUSH_DELAY`](protocol::read_state_sync::PUSH_DELAY) of the
//! first unsent one rides in one push.

use std::collections::BTreeSet;
use std::time::Instant;

use protocol::read_state_sync::push_due;

/// The chats read locally since the last push, and when the first of them was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadPush {
    chats: BTreeSet<i64>,
    first_dirty: Option<Instant>,
}

impl ReadPush {
    /// Nothing waiting.
    pub fn new() -> Self {
        Self::default()
    }

    /// The user read chat `chat` at `now`.
    pub fn read(&mut self, chat: i64, now: Instant) {
        self.chats.insert(chat);
        self.first_dirty.get_or_insert(now);
    }

    /// Whether any read waits to be pushed.
    pub fn is_pending(&self) -> bool {
        !self.chats.is_empty()
    }

    /// The chats to push at `now`, emptying the set, once the first unsent read
    /// is [`PUSH_DELAY`](protocol::read_state_sync::PUSH_DELAY) old; empty
    /// before then.
    pub fn take_due(&mut self, now: Instant) -> Vec<i64> {
        match self.first_dirty {
            Some(first) if push_due(first, now) => {
                self.first_dirty = None;
                std::mem::take(&mut self.chats).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }
}
