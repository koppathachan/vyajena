//! When this device puts itself back into a group, and when it asks for help
//! instead (self-rejoin: A device returns without help; A waiting return never
//! blocks the user).
//!
//! ```text
//! waiting group -> backlog read? -> Rejoin -> accepted -> Returned
//!                                     |  \-> stale: fetch again, retry
//!                                     v
//!                 refused MAX_REJOIN_ATTEMPTS times, or not allowed
//!                                     |
//!                                     v
//!                                RequestReadd
//! ```

use protocol::self_rejoin::MAX_REJOIN_ATTEMPTS;

use super::{Effect, JobSpec, Rejection, Sequenced, State};
use crate::events::{ChatId, Event, Member, UserId};

/// Starts the stored reason of a group this device stopped following because it
/// refused a commit's content.
const REFUSED: &str = "refused: ";

/// The stored reason for a commit this device refused as not allowed. Such a
/// group is never entered again by an external commit: the state it would be
/// built from holds what was refused.
pub fn refusal(why: &str) -> String {
    format!("{REFUSED}{why}")
}

/// Whether a stored reason is a [`refusal`].
pub fn is_refusal(reason: &str) -> bool {
    reason.starts_with(REFUSED)
}

/// Whether everything the server held for this device when the link came up was
/// delivered. The server answers a heartbeat only after it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Backlog {
    /// Not known on this link.
    #[default]
    Unknown,
    /// A heartbeat went out to find out.
    Asked,
    /// All of it was read.
    Read,
}

/// The own commit in flight is an external one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct External {
    /// The epoch of the state it was built from.
    pub epoch: u64,
    /// Whether its group is the lobby.
    pub is_main: bool,
}

/// Why no external commit could be sent, or why one failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejoinFailure {
    /// Only somebody else can put this device back.
    NotAllowed(String),
    /// The state or the commit was refused; a fresh state may do.
    Refused(String),
}

/// What a device that is back in a group tells the UI of the people who are in it
/// now and were not in its old copy, `newcomers` being their devices: the same as
/// for any person joining. Nothing for a group whose chat (`chat`) shows nobody
/// joining.
pub fn people_joined(is_main: bool, chat: Option<ChatId>, newcomers: &[Member]) -> Vec<Event> {
    let mut users: Vec<UserId> = newcomers.iter().map(|m| m.user.clone()).collect();
    users.sort();
    users.dedup();
    if is_main {
        return users
            .into_iter()
            .map(|user| Event::MembersChanged {
                added: newcomers
                    .iter()
                    .filter(|member| member.user == user)
                    .cloned()
                    .collect(),
                removed: Vec::new(),
                by: Some(user),
                automatic: Vec::new(),
            })
            .collect();
    }
    match chat {
        Some(chat) if !users.is_empty() => vec![Event::PeopleJoined { chat, users }],
        _ => Vec::new(),
    }
}

impl<J, E: Sequenced> State<J, E> {
    /// What a group waiting for this device's return needs now: its backlog
    /// first, then an external commit, or a re-add once those were refused too
    /// often on this link.
    pub(super) fn ask_to_return(
        &mut self,
        group_id: &[u8],
        is_main: bool,
        reason: String,
    ) -> Vec<Effect<J, E>> {
        if self.wedged_readd_asked.contains(group_id) {
            return Vec::new();
        }
        let refused = self
            .rejoin_refusals
            .get(group_id)
            .is_some_and(|refusals| *refusals >= MAX_REJOIN_ATTEMPTS);
        if refused || is_refusal(&reason) {
            self.wedged_readd_asked.insert(group_id.to_vec());
            tracing::info!(reason, "out of a group; asking to be re-added");
            return vec![request_readd(group_id.to_vec(), is_main, reason)];
        }
        match self.backlog {
            Backlog::Unknown => {
                self.backlog = Backlog::Asked;
                vec![Effect::Heartbeat]
            }
            Backlog::Asked => Vec::new(),
            Backlog::Read => {
                self.wedged_readd_asked.insert(group_id.to_vec());
                tracing::info!(reason, "out of a group; returning by an external commit");
                vec![Effect::Queue(JobSpec::Rejoin {
                    group_id: group_id.to_vec(),
                })]
            }
        }
    }

    /// An external commit was refused, or could not be built.
    pub(super) fn rejoin_failed(
        &mut self,
        group_id: Vec<u8>,
        is_main: bool,
        failure: RejoinFailure,
    ) -> Vec<Effect<J, E>> {
        let reason = match failure {
            RejoinFailure::NotAllowed(reason) => reason,
            RejoinFailure::Refused(reason) => {
                let refusals = self.rejoin_refusals.entry(group_id.clone()).or_default();
                *refusals += 1;
                if *refusals < MAX_REJOIN_ATTEMPTS {
                    tracing::info!(
                        reason,
                        refusals = *refusals,
                        "a return failed; trying again"
                    );
                    return vec![Effect::Queue(JobSpec::Rejoin { group_id })];
                }
                reason
            }
        };
        tracing::info!(reason, "cannot return alone; asking to be re-added");
        vec![request_readd(group_id, is_main, reason)]
    }

    /// The server refused the external commit in flight. A stale one is built
    /// again from fresh state at once: this device has nothing to catch up on, so
    /// no other job waits for it. It counts as refused only if the server names no
    /// newer epoch than the state it handed out.
    pub(super) fn external_rejected(
        &mut self,
        group_id: Vec<u8>,
        external: External,
        rejection: Rejection,
    ) -> Vec<Effect<J, E>> {
        match rejection {
            Rejection::StaleEpoch { current_epoch } if current_epoch > external.epoch => {
                tracing::info!(current_epoch, "a return was stale; trying again");
                vec![Effect::Queue(JobSpec::Rejoin { group_id })]
            }
            Rejection::StaleEpoch { .. } => self.rejoin_failed(
                group_id,
                external.is_main,
                RejoinFailure::Refused("the state was stale".into()),
            ),
            Rejection::Other(reason) => {
                self.rejoin_failed(group_id, external.is_main, RejoinFailure::Refused(reason))
            }
        }
    }

    /// The server accepted this device's external commit and the group is
    /// joined. Nothing tells the user "you were added": the chat goes on.
    pub(super) fn returned(&mut self, group_id: Vec<u8>, is_main: bool) -> Vec<Effect<J, E>> {
        self.rejoin_refusals.remove(&group_id);
        let was_out_of_sync = self.rejoined(&group_id);
        let mut out = Vec::new();
        if was_out_of_sync || is_main {
            out.push(Effect::Emit(Event::Rejoined));
        }
        if is_main {
            self.rotation_at = None;
            out.push(Effect::Emit(Event::MembersChanged {
                added: Vec::new(),
                removed: Vec::new(),
                by: None,
                automatic: Vec::new(),
            }));
        } else {
            out.push(Effect::Emit(Event::ChatsChanged));
        }
        out.push(Effect::RequestHistory { group_id });
        out
    }
}

fn request_readd<J, E>(group_id: Vec<u8>, is_main: bool, reason: String) -> Effect<J, E> {
    Effect::Queue(JobSpec::RequestReadd {
        refused_seq: 0,
        reason,
        wedged: true,
        group_id: if is_main { Vec::new() } else { group_id },
    })
}
