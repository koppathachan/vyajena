//! hidden-game-groups: a chat's hidden game group (change
//! `service-class-referee`, owner decision O9). The rules the server and the
//! device core share: who may create a chat's game group, who may be in it, its
//! commit authority (its parent's rule), and the sync plan that keeps it
//! mirroring the chat.

use std::collections::BTreeSet;

use crate::group_membership::{
    CommitAuthorityError, Committer, GroupKind, Proposal, ProposalKind, ProposalSender, Violation,
    check_commit_authority, check_dm_commit_authority,
};

pub use crate::group_membership::HIDDEN_GAME_GROUP_CAPABILITY;

/// The parent chat of a game group, as far as its rules need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parent<'a> {
    /// A DM between two users.
    Dm {
        /// The DM's two user ids.
        users: (&'a str, &'a str),
    },
    /// A named group or the lobby, governed by its admin set.
    Admin,
}

/// Why `GameGroups.CreateGameGroup` is refused (hidden-game-groups: Each chat
/// has at most one hidden game group).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CreateError {
    /// The caller may not create this parent's game group
    /// (`PERMISSION_DENIED`).
    #[error("only a DM member or an admin device of the parent may create its game group")]
    NotAllowed,
    /// The parent is the channels group, a game group or closed
    /// (`FAILED_PRECONDITION`).
    #[error("this chat cannot have a game group")]
    BadParent,
}

/// Checks a create of the game group of a parent of kind `parent`. `closed`
/// says whether the parent is closed, `caller_is_member` whether the calling
/// device is a member of the parent, and `caller_is_parent_admin` whether its
/// user is in the parent's admin set.
pub fn check_create(
    parent: GroupKind,
    closed: bool,
    caller_is_member: bool,
    caller_is_parent_admin: bool,
) -> Result<(), CreateError> {
    if closed || matches!(parent, GroupKind::Channels | GroupKind::Game) {
        return Err(CreateError::BadParent);
    }
    let allowed = match parent {
        GroupKind::Dm => caller_is_member,
        GroupKind::Named | GroupKind::System => caller_is_member && caller_is_parent_admin,
        GroupKind::Channels | GroupKind::Game => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(CreateError::NotAllowed)
    }
}

/// Whether a device of `target_user` may be added to a game group whose parent
/// has members `is_parent_member` and whose offered referee is `referee`
/// (hidden-game-groups: A hidden game group mirrors its chat).
pub fn may_join(
    target_user: &str,
    is_parent_member: impl Fn(&str) -> bool,
    referee: Option<&str>,
) -> bool {
    referee == Some(target_user) || is_parent_member(target_user)
}

/// The commit authority of a hidden game group (hidden-game-groups: Hidden game
/// group commit authority follows its parent). With an [`Parent::Admin`]
/// parent, `committer.is_admin` must say whether the committer's user is in the
/// **parent's** current admin set, and the lobby's admin rule applies. With a
/// [`Parent::Dm`] parent, the DM rule applies, and either DM user's device may
/// also add the offered `referee` and remove the other DM user's devices (the
/// game group holds no chat, and a user who turned games off cannot commit the
/// Remove of their own last leaf). In both cases every Add must be of a parent
/// member or the referee ([`may_join`]).
pub fn check_game_group_commit_authority(
    committer: &Committer<'_>,
    parent: Parent<'_>,
    referee: Option<&str>,
    is_parent_member: impl Fn(&str) -> bool,
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    for (index, proposal) in proposals.iter().enumerate() {
        if let ProposalKind::Add { target_user } = proposal.kind
            && !may_join(target_user, &is_parent_member, referee)
        {
            return Err(CommitAuthorityError {
                index,
                violation: Violation::AddForAnotherUser,
            });
        }
    }
    match parent {
        Parent::Admin => check_commit_authority(committer, proposals),
        Parent::Dm { users } => {
            let in_pair = |user: &str| user == users.0 || user == users.1;
            let is_referee_add = |proposal: &Proposal<'_>| {
                matches!(
                    (proposal.sender, proposal.kind),
                    (ProposalSender::Member { .. }, ProposalKind::Add { target_user })
                        if referee == Some(target_user)
                ) || matches!(
                    (proposal.sender, proposal.kind),
                    (ProposalSender::Member { .. }, ProposalKind::Remove { target_user })
                        if in_pair(committer.user) && in_pair(target_user)
                )
            };
            let rest: Vec<Proposal<'_>> = proposals
                .iter()
                .copied()
                .filter(|proposal| !is_referee_add(proposal))
                .collect();
            check_dm_commit_authority(committer, users, &rest).map_err(|error| {
                let index = proposals
                    .iter()
                    .enumerate()
                    .filter(|(_, proposal)| !is_referee_add(proposal))
                    .nth(error.index)
                    .map_or(error.index, |(index, _)| index);
                CommitAuthorityError { index, ..error }
            })
        }
    }
}

/// One step of the sync plan (hidden-game-groups: The system keeps the game
/// group in sync).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SyncAction {
    /// Add every device of this user.
    Add(String),
    /// Remove every device of this user.
    Remove(String),
}

/// The users a hidden game group should hold: the parent's members whose games
/// switch is on, plus the offered referee (hidden-game-groups: A hidden game
/// group mirrors its chat; The games switch is the only consent).
pub fn desired_members<'a>(
    parent_members: impl IntoIterator<Item = &'a str>,
    games_off: impl Fn(&str) -> bool,
    referee: Option<&str>,
) -> BTreeSet<String> {
    let mut desired: BTreeSet<String> = parent_members
        .into_iter()
        .filter(|user| !games_off(user))
        .map(str::to_owned)
        .collect();
    if let Some(referee) = referee {
        desired.insert(referee.to_owned());
    }
    desired
}

/// The actions that bring `actual` (the users with a leaf in the game group) to
/// `desired`, leaving out every action already `pending` (queued or in flight)
/// and the syncing device's own user `own_user`, which never removes or re-adds
/// itself here. Sorted, so equal inputs give equal plans.
pub fn sync_plan(
    desired: &BTreeSet<String>,
    actual: &BTreeSet<String>,
    pending: &BTreeSet<SyncAction>,
    own_user: &str,
) -> Vec<SyncAction> {
    let adds = desired
        .difference(actual)
        .filter(|user| user.as_str() != own_user)
        .map(|user| SyncAction::Add(user.clone()));
    let removes = actual
        .difference(desired)
        .filter(|user| user.as_str() != own_user)
        .map(|user| SyncAction::Remove(user.clone()));
    let mut plan: Vec<SyncAction> = adds
        .chain(removes)
        .filter(|action| !pending.contains(action))
        .collect();
    plan.sort();
    plan
}

/// Whether a pending action is no longer needed: its Add landed or its Remove
/// took effect, through this device's commit or another's.
pub fn pending_done(action: &SyncAction, actual: &BTreeSet<String>) -> bool {
    match action {
        SyncAction::Add(user) => actual.contains(user),
        SyncAction::Remove(user) => !actual.contains(user),
    }
}
