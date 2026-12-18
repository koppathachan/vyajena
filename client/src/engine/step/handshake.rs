//! Membership decisions after MLS processing, given as data: notices and
//! prompts (group-membership: Manual re-add by explicit action, Automatic add
//! of new users; group-roster: Reconciler surfaces drift; direct-messages: DM
//! members kept complete), what a merged commit tells the UI (client-runtime:
//! Events in order; local-notifications: Admin-event notifications) and what
//! joining from a Welcome does.

use std::time::SystemTime;

use super::{Effect, JobSpec, Sequenced, State};
use crate::events::{ChatId, DeviceId, Event, Member, UserId};
use crate::notification::AdminEventKind;

/// A rejoin notice or remove prompt from the server, with what this device
/// knows of the group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNotice {
    pub group_id: Vec<u8>,
    /// The device the notice is about, and its user.
    pub user: UserId,
    pub device: DeviceId,
    /// This device.
    pub own_device: DeviceId,
    /// Whether the group is a DM.
    pub is_dm: bool,
    /// Whether this is an admin device.
    pub is_admin: bool,
    /// The group's chat here (`None`: no chat for it).
    pub chat: Option<ChatId>,
}

impl DeviceNotice {
    /// Only an admin acts in the lobby and named groups; either member in a
    /// DM. Never about this device; only in a chat this device holds.
    fn chat_to_prompt(&self) -> Option<ChatId> {
        if self.device == self.own_device || (!self.is_dm && !self.is_admin) {
            return None;
        }
        self.chat
    }
}

/// A device waiting to be added (`JoinNotice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinNotice {
    pub group_id: Vec<u8>,
    pub user: UserId,
    pub device: DeviceId,
    /// Whether the group is a DM or named group this device holds (else the
    /// lobby).
    pub side: bool,
    /// Whether this is an admin device.
    pub is_admin: bool,
    /// This device.
    pub own_device: DeviceId,
    /// Whether the device already has a leaf in the lobby.
    pub in_lobby: bool,
}

/// The server's "you were unreachable since" notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedNotice {
    /// The notice names a DM.
    pub in_dm: bool,
    /// This device holds a lobby.
    pub has_group: bool,
    /// When the missed period started, if the server said.
    pub missed_since: Option<SystemTime>,
    /// The time now.
    pub wall: SystemTime,
}

/// A merged commit as data: the review of what it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub group_id: Vec<u8>,
    /// A DM, named group or channels group (else the lobby).
    pub side: bool,
    /// A named group (or game group, or channels group).
    pub named_like: bool,
    pub added: Vec<(UserId, DeviceId)>,
    pub removed: Vec<(UserId, DeviceId)>,
    /// The committer's user, if known.
    pub by: Option<UserId>,
    /// The devices removed by the server's inactivity Removes or re-added.
    pub automatic: Vec<Member>,
    /// This device's user and device.
    pub own_user: UserId,
    pub own_device: DeviceId,
    /// Whether this is an admin device.
    pub is_admin: bool,
}

/// What a Welcome joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinedKind {
    /// The lobby; `rejoined`: this device had one before.
    Lobby { rejoined: bool },
    /// A DM.
    Dm,
    /// A named group; `channels`: the channels group.
    Named { channels: bool },
}

/// This device joined a group from a checked Welcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joined {
    pub group_id: Vec<u8>,
    pub server_seq: u64,
    pub kind: JoinedKind,
    /// Users whose new identity key the Welcome was accepted with.
    pub repinned: Vec<UserId>,
}

/// What a device does with the server's pending Removes in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerRemoves {
    /// None are pending.
    Nothing,
    /// One targets this device's own leaf: a device leaves only by its own
    /// rotation or a deliberate leave, so a server cannot trick it into
    /// evicting itself.
    RefuseOwnLeaf,
    /// Commit them.
    Commit,
}

/// group-membership: Liveness never shrinks a group. With inactivity issuing
/// no proposal, every server Remove is of a revoked or re-keyed leaf and any
/// member commits it (Revoked devices leave every group); the one it refuses
/// is of its own leaf. `pending`: the server has pending Removes;
/// `removed_leaves`: the leaves they target; `own_leaf`: this device's.
pub fn server_removes(pending: bool, removed_leaves: &[u32], own_leaf: u32) -> ServerRemoves {
    if !pending {
        ServerRemoves::Nothing
    } else if removed_leaves.contains(&own_leaf) {
        ServerRemoves::RefuseOwnLeaf
    } else {
        ServerRemoves::Commit
    }
}

fn members(list: &[(UserId, DeviceId)]) -> Vec<Member> {
    list.iter()
        .map(|(user, device)| Member {
            user: user.clone(),
            device: *device,
        })
        .collect()
}

impl Merged {
    /// In a DM or named group: an admin-event notice when another user took
    /// this device out of a named group (not the server's inactivity Remove,
    /// not its own user), the chat list, and an admin re-sends the group's
    /// state to added devices. In the lobby: the member change, and the
    /// re-sends added devices need (qa-fixes D2).
    pub(super) fn effects<J, E>(self) -> Vec<Effect<J, E>> {
        let mut out = Vec::new();
        let changed = !self.added.is_empty() || !self.removed.is_empty();
        if self.side {
            let own = self.own_device;
            if self.named_like
                && self.removed.iter().any(|(_, device)| *device == own)
                && self.by.as_ref() != Some(&self.own_user)
                && !self.automatic.iter().any(|m| m.device == own)
            {
                out.push(Effect::AdminEvent {
                    kind: AdminEventKind::Removed,
                    group_id: self.group_id.clone(),
                });
            }
            if changed {
                out.push(Effect::Emit(Event::ChatsChanged));
            }
            if !self.added.is_empty() && self.is_admin {
                out.push(Effect::ResendNamedState {
                    group_id: self.group_id,
                });
            }
            return out;
        }
        out.push(Effect::Emit(Event::MembersChanged {
            added: members(&self.added),
            removed: members(&self.removed),
            by: self.by,
            automatic: self.automatic,
        }));
        if !self.added.is_empty() {
            out.push(Effect::ResendState);
        }
        out
    }
}

impl<J, E: Sequenced> State<J, E> {
    /// The server's rejoin notice is advisory: it raises a prompt and nothing
    /// is committed without an explicit [`super::Input::ConfirmReadd`].
    pub(super) fn rejoin_notice(&mut self, notice: DeviceNotice) -> Vec<Effect<J, E>> {
        let Some(chat) = notice.chat_to_prompt() else {
            return Vec::new();
        };
        tracing::info!(user = %notice.user, "rejoin notice; prompting to re-add the device");
        self.readd_prompts
            .insert((notice.group_id, notice.device), notice.user.clone());
        vec![Effect::Emit(Event::ReaddPrompt {
            chat,
            user: notice.user,
            device: notice.device,
        })]
    }

    /// An extra non-roster device: prompt a person to remove it. The group is
    /// unchanged until they act.
    pub(super) fn remove_prompt(&mut self, notice: DeviceNotice) -> Vec<Effect<J, E>> {
        let Some(chat) = notice.chat_to_prompt() else {
            return Vec::new();
        };
        tracing::info!(user = %notice.user, "remove prompt; an extra device is not a roster member");
        vec![Effect::Emit(Event::RemovePrompt {
            chat,
            user: notice.user,
            device: notice.device,
        })]
    }

    /// Honoured only for a pending prompt, so the app cannot drive an
    /// arbitrary add. The queued job verifies the device's certificate before
    /// committing.
    pub(super) fn confirm_readd(
        &mut self,
        group_id: Vec<u8>,
        device: DeviceId,
        side: bool,
        seen: Option<Vec<u8>>,
    ) -> Vec<Effect<J, E>> {
        let Some(user) = self.readd_prompts.remove(&(group_id.clone(), device)) else {
            tracing::debug!("a re-add was confirmed but no prompt is pending");
            return Vec::new();
        };
        if side {
            tracing::info!(user = %user, "re-add confirmed; adding the device to the conversation");
            return vec![Effect::Queue(JobSpec::AddToDm {
                group_id,
                user,
                device,
            })];
        }
        tracing::info!(user = %user, "re-add confirmed; re-adding the device to the lobby");
        vec![Effect::Queue(JobSpec::Readd { user, device, seen })]
    }

    /// In a DM or named group any member adds a device of either user with
    /// no user action; in the lobby an admin adds a new user's device that is
    /// not in yet.
    pub(super) fn join_notice(&mut self, notice: JoinNotice) -> Vec<Effect<J, E>> {
        if notice.side {
            if notice.device == notice.own_device {
                return Vec::new();
            }
            tracing::info!(user = %notice.user, "DM join notice; adding the device");
            return vec![Effect::Queue(JobSpec::AddToDm {
                group_id: notice.group_id,
                user: notice.user,
                device: notice.device,
            })];
        }
        if !notice.is_admin || notice.in_lobby {
            return Vec::new();
        }
        tracing::info!(user = %notice.user, "join notice; adding the new device");
        vec![Effect::Queue(JobSpec::AddNew {
            user: notice.user,
            device: notice.device,
        })]
    }

    /// Joined from a Welcome: whatever wedged the group is over, the UI is
    /// told, history is asked for, the Welcome is acknowledged.
    pub(super) fn joined(&mut self, joined: Joined) -> Vec<Effect<J, E>> {
        let Joined {
            group_id,
            server_seq,
            kind,
            repinned,
        } = joined;
        let ack = Effect::Ack {
            group_id: group_id.clone(),
            server_seq,
        };
        let mut out = Vec::new();
        match kind {
            JoinedKind::Lobby { rejoined } => {
                self.rotation_at = None;
                self.rejoined(&group_id);
                self.out_of_sync_msgs.clear();
                out.push(Effect::PresentMemberRef {
                    group_id: group_id.clone(),
                });
                out.push(Effect::Emit(if rejoined {
                    Event::Rejoined
                } else {
                    Event::JoinedGroup
                }));
                out.extend(repinned.into_iter().map(Effect::IdentityKeyChanged));
                // qa-fixes D5: no notices for the commit that added this device.
                out.push(Effect::Emit(Event::MembersChanged {
                    added: Vec::new(),
                    removed: Vec::new(),
                    by: None,
                    automatic: Vec::new(),
                }));
                out.push(Effect::RequestHistory { group_id });
            }
            JoinedKind::Dm => {
                if self.rejoined(&group_id) {
                    out.push(Effect::Emit(Event::Rejoined));
                }
                out.extend(repinned.into_iter().map(Effect::IdentityKeyChanged));
                out.push(Effect::Emit(Event::ChatsChanged));
                out.push(Effect::RequestHistory { group_id });
            }
            JoinedKind::Named { channels } => {
                if self.rejoined(&group_id) {
                    out.push(Effect::Emit(Event::Rejoined));
                }
                out.extend(repinned.into_iter().map(Effect::IdentityKeyChanged));
                if channels {
                    // channels: Everyone is in the channels group. Joining it
                    // is no event for the user; its channel posts are
                    // backfilled like any group's history (device-history-sync
                    // design B9).
                    out.push(Effect::Emit(Event::ChatsChanged));
                    out.push(Effect::RequestHistory { group_id });
                } else {
                    out.push(Effect::AdminEvent {
                        kind: AdminEventKind::Added,
                        group_id: group_id.clone(),
                    });
                    out.push(Effect::Emit(Event::ChatsChanged));
                    out.push(Effect::RequestHistory { group_id });
                }
            }
        }
        out.push(ack);
        out
    }
}
