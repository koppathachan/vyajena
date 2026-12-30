//! The server's commit decision after the review, over values (test-pyramid:
//! The server decides commits over values; design D6). [`super::group`] parses
//! the commit, checks its epoch, runs OpenMLS and checks each leaf's
//! certificate; what it decides then lives here, so every rule is testable
//! without a database or an MLS group.

use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    CHANNELS_EXTENSION_TYPE, Committer, DM_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, Proposal,
    ProposalKind, ProposalSender, check_channels_commit_authority, check_dm_commit_authority,
    check_named_commit_authority,
};
use protocol::hidden_game_groups::{Parent, check_game_group_commit_authority};
use protocol::invite_proof::{InvitedDevice, check_lobby_commit_authority};
use protocol::service_accounts::{AccountClass, server_allows_add};

use super::group::{GroupKind, HandshakeRejection};

/// What one proposal of a reviewed commit does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewedKind {
    /// Adds `device_id`, whose certificate names `user_id`
    /// (`<username>@<server_id>`, a @peer member's own server id).
    Add {
        /// The added device's user.
        user_id: String,
        /// The added device.
        device_id: DeviceId,
        /// Its account's class (service-accounts: Server refuses service
        /// accounts outside game play).
        class: AccountClass,
    },
    /// The sender updates its own leaf.
    Update,
    /// Removes the member `device_id` of `user_id`.
    Remove {
        /// The removed device's user.
        user_id: String,
        /// The removed device.
        device_id: DeviceId,
    },
    /// Removes the leaf of a device the same commit pauses
    /// (`protocol::device_pause::check_paused_change` allowed it).
    Pause,
    /// Replaces the group context extensions in a way that rule allowed: only the
    /// paused list changes.
    PausedList,
    /// Any other proposal type.
    Other(u16),
}

/// One proposal of a reviewed commit and who sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewedProposal {
    /// Who created it.
    pub sender: ProposalSender,
    /// What it does.
    pub kind: ReviewedKind,
}

impl ReviewedProposal {
    fn as_proposal(&self) -> Proposal<'_> {
        let kind = match &self.kind {
            ReviewedKind::Add { user_id, .. } => ProposalKind::Add {
                target_user: user_id,
            },
            ReviewedKind::Update => ProposalKind::Update,
            ReviewedKind::Remove { user_id, .. } => ProposalKind::Remove {
                target_user: user_id,
            },
            ReviewedKind::Pause => ProposalKind::Pause,
            ReviewedKind::PausedList => ProposalKind::PausedList,
            ReviewedKind::Other(proposal_type) => ProposalKind::Other {
                proposal_type: *proposal_type,
            },
        };
        Proposal {
            sender: self.sender,
            kind,
        }
    }
}

fn policy(why: impl Into<String>) -> HandshakeRejection {
    HandshakeRejection::PolicyViolation(why.into())
}

/// The parent chat of a hidden game group, as the commit decision needs it
/// (hidden-game-groups: Hidden game group commit authority follows its parent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentRule {
    /// A named group or the lobby: its current `0xF0A1` admin set governs.
    Admin,
    /// A DM between these two user ids.
    Dm {
        /// The DM's two user ids.
        users: (String, String),
    },
}

/// A hidden game group's parent, read from the server's state at the commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameParent {
    /// The parent's rule.
    pub rule: ParentRule,
    /// The user ids with a member device in the parent (hidden-game-groups: A hidden game
    /// group mirrors its chat).
    pub members: Vec<String>,
    /// The referee this server offers, if any.
    pub referee: Option<String>,
}

/// A device added twice is refused, and a device still a member (`is_member`)
/// may be added only with the Remove of its old leaf in the same commit
/// (group-membership: Automatic re-add).
fn check_adds(
    proposals: &[ReviewedProposal],
    is_member: impl Fn(&DeviceId) -> bool,
) -> Result<(), HandshakeRejection> {
    let removed: Vec<&DeviceId> = proposals
        .iter()
        .filter_map(|p| match &p.kind {
            ReviewedKind::Remove { device_id, .. } => Some(device_id),
            _ => None,
        })
        .collect();
    let mut seen = Vec::new();
    for proposal in proposals {
        let ReviewedKind::Add { device_id, .. } = &proposal.kind else {
            continue;
        };
        if seen.contains(&device_id) {
            return Err(policy("the same device is added twice"));
        }
        seen.push(device_id);
        if is_member(device_id) && !removed.contains(&device_id) {
            return Err(policy(
                "an added device is already a member and its old leaf is not removed",
            ));
        }
    }
    Ok(())
}

/// The kind `protocol` rules know `kind` as.
fn protocol_kind(kind: &GroupKind) -> protocol::group_membership::GroupKind {
    use protocol::group_membership::GroupKind as Kind;
    match kind {
        GroupKind::System => Kind::System,
        GroupKind::Named { .. } => Kind::Named,
        GroupKind::Dm { .. } => Kind::Dm,
        GroupKind::Channels => Kind::Channels,
        GroupKind::Game { .. } => Kind::Game,
    }
}

/// Refuses an Add of a service account's device into a group of `kind` the
/// server can tell is no game group: the lobby, the channels group or a DM
/// (service-accounts: Server refuses service accounts outside game play).
fn check_service_adds(
    kind: &GroupKind,
    proposals: &[ReviewedProposal],
) -> Result<(), HandshakeRejection> {
    let refused = proposals.iter().any(|proposal| {
        matches!(proposal.kind, ReviewedKind::Add { class, .. }
            if !server_allows_add(class, protocol_kind(kind)))
    });
    if refused {
        return Err(policy("a service account's device joins only game groups"));
    }
    Ok(())
}

/// Decides a reviewed commit in a group of `kind` on server `server_id`:
/// a device added twice is refused; a device still a member (`is_member`)
/// may be added only with the Remove of its old leaf in the same commit
/// (group-membership: Automatic re-add); a service device joins no lobby,
/// channels group or DM; and the group kind's commit authority rule must hold,
/// a DM's with its two users, the lobby's with the newcomer a valid proof in the
/// commit lets in (`invited`). A hidden game group is decided by
/// [`decide_game_commit`] against its parent.
pub fn decide_commit(
    kind: &GroupKind,
    server_id: &str,
    committer: &Committer<'_>,
    proposals: &[ReviewedProposal],
    invited: Option<&InvitedDevice>,
    is_member: impl Fn(&DeviceId) -> bool,
) -> Result<(), HandshakeRejection> {
    check_adds(proposals, is_member)?;
    check_service_adds(kind, proposals)?;
    let proposals: Vec<Proposal<'_>> = proposals.iter().map(|p| p.as_proposal()).collect();
    let checked = match kind {
        GroupKind::System => check_lobby_commit_authority(committer, &proposals, invited),
        GroupKind::Named { .. } => check_named_commit_authority(committer, &proposals),
        GroupKind::Channels => check_channels_commit_authority(committer, &proposals),
        GroupKind::Dm { users, .. } => {
            let pair = (
                format!("{}@{server_id}", users.0),
                format!("{}@{server_id}", users.1),
            );
            check_dm_commit_authority(committer, (&pair.0, &pair.1), &proposals)
        }
        GroupKind::Game { .. } => {
            return Err(policy(
                "a game group's commit is decided against its parent chat",
            ));
        }
    };
    checked.map_err(|error| policy(error.to_string()))
}

/// Decides a reviewed commit in a hidden game group whose parent is `parent`
/// (hidden-game-groups: Hidden game group commit authority follows its parent;
/// A hidden game group mirrors its chat). `committer.is_admin` must say whether
/// the committer's user is in the parent's current admin set. The checks of
/// [`decide_commit`] on adds hold too.
pub fn decide_game_commit(
    parent: &GameParent,
    committer: &Committer<'_>,
    proposals: &[ReviewedProposal],
    is_member: impl Fn(&DeviceId) -> bool,
) -> Result<(), HandshakeRejection> {
    check_adds(proposals, is_member)?;
    let referee = parent.referee.as_deref();
    let service_not_referee = proposals.iter().any(|proposal| {
        matches!(&proposal.kind, ReviewedKind::Add { user_id, class, .. }
            if class.is_service() && referee != Some(user_id.as_str()))
    });
    if service_not_referee {
        return Err(policy(
            "the only service device a game group may hold is the offered referee's",
        ));
    }
    let proposals: Vec<Proposal<'_>> = proposals.iter().map(|p| p.as_proposal()).collect();
    let rule = match &parent.rule {
        ParentRule::Admin => Parent::Admin,
        ParentRule::Dm { users } => Parent::Dm {
            users: (&users.0, &users.1),
        },
    };
    check_game_group_commit_authority(
        committer,
        rule,
        referee,
        |user| parent.members.iter().any(|member| member == user),
        &proposals,
    )
    .map_err(|error| policy(error.to_string()))
}

/// Refuses an added leaf whose `extensions` (its capabilities' extension
/// types) lack the one its group kind requires: 0xF0A2 in a DM
/// (direct-messages: Old apps never join a DM), 0xF0A3 in a named group
/// (multi-group: Named groups reach only v3 apps), 0xF0A5 in the channels
/// group (channels: Channels reach only version 5 apps).
pub fn check_kind_extension(
    kind: &GroupKind,
    extensions: &[u16],
) -> Result<(), HandshakeRejection> {
    let (required, why) = match kind {
        GroupKind::Channels => (
            CHANNELS_EXTENSION_TYPE,
            "an added leaf does not list the channels extension 0xF0A5",
        ),
        GroupKind::Dm { .. } => (
            DM_EXTENSION_TYPE,
            "an added leaf does not list the DM extension 0xF0A2",
        ),
        GroupKind::Named { .. } | GroupKind::Game { .. } => (
            NAMED_EXTENSION_TYPE,
            "an added leaf does not list the named-group extension 0xF0A3",
        ),
        GroupKind::System => return Ok(()),
    };
    if extensions.contains(&required) {
        Ok(())
    } else {
        Err(policy(why))
    }
}
