//! The server's commit decision after the review, over values (test-pyramid:
//! The server decides commits over values; design D6). [`super::group`] parses
//! the commit, checks its epoch, runs OpenMLS and checks each leaf's
//! certificate; what it decides then lives here, so every rule is testable
//! without a database or an MLS group.

use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    CHANNELS_EXTENSION_TYPE, Committer, DM_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, Proposal,
    ProposalKind, ProposalSender, check_channels_commit_authority, check_commit_authority,
    check_dm_commit_authority, check_named_commit_authority,
};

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

/// Decides a reviewed commit in a group of `kind` on server `server_id`:
/// a device added twice is refused; a device still a member (`is_member`)
/// may be added only with the Remove of its old leaf in the same commit
/// (group-membership: Automatic re-add); and the group kind's commit
/// authority rule must hold, a DM's with its two users.
pub fn decide_commit(
    kind: &GroupKind,
    server_id: &str,
    committer: &Committer<'_>,
    proposals: &[ReviewedProposal],
    is_member: impl Fn(&DeviceId) -> bool,
) -> Result<(), HandshakeRejection> {
    let added = proposals.iter().filter_map(|p| match &p.kind {
        ReviewedKind::Add { device_id, .. } => Some(device_id),
        _ => None,
    });
    let removed: Vec<&DeviceId> = proposals
        .iter()
        .filter_map(|p| match &p.kind {
            ReviewedKind::Remove { device_id, .. } => Some(device_id),
            _ => None,
        })
        .collect();
    let mut seen = Vec::new();
    for device_id in added {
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

    let proposals: Vec<Proposal<'_>> = proposals.iter().map(|p| p.as_proposal()).collect();
    let checked = match kind {
        GroupKind::System => check_commit_authority(committer, &proposals),
        GroupKind::Named { .. } => check_named_commit_authority(committer, &proposals),
        GroupKind::Channels => check_channels_commit_authority(committer, &proposals),
        GroupKind::Dm { users, .. } => {
            let pair = (
                format!("{}@{server_id}", users.0),
                format!("{}@{server_id}", users.1),
            );
            check_dm_commit_authority(committer, (&pair.0, &pair.1), &proposals)
        }
    };
    checked.map_err(|error| policy(error.to_string()))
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
        GroupKind::Named { .. } => (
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
