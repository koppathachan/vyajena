//! self-rejoin: who may put itself back into a group with an MLS external commit
//! (change `quiet-devices-self-rejoin`, design D4, D15).
//!
//! OpenMLS checks no permission on an external commit: whoever holds the
//! GroupInfo can join. [`check_external_commit`] is the only barrier, so the
//! server applies it before it accepts one and every client applies it again.

use std::time::Duration;

use crate::DAY;
use crate::device_identity::{CertificateError, DeviceCredential, DeviceId};
use crate::device_pause::{PausedSet, PausedSetError};

/// A device paused for longer than this returns only after a person agreed
/// (Return limit). The default; an operator may change it in config.
pub const PAUSE_RETURN_LIMIT: Duration = Duration::from_secs(180 * DAY);

/// After this many refused external commits for a group on one connection the
/// core falls back to `Keys.RequestReadd` (A waiting return never blocks the
/// user).
pub const MAX_REJOIN_ATTEMPTS: u32 = 3;

/// What kind of group a device returns to, as far as the rule needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejoinGroup {
    /// The lobby, a named group or the channels group: it has admins and a
    /// return setting.
    Admin,
    /// A DM: no admin and no return setting.
    Dm,
    /// A hidden game group: it follows its parent, so the setting and the limit
    /// are the parent's to apply (Return setting; Return limit).
    HiddenGame,
}

/// A proposal an external commit carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalProposal {
    /// The ExternalInit every external commit has.
    ExternalInit,
    /// A Remove of `device_id`'s leaf.
    Remove {
        /// The removed device.
        device_id: DeviceId,
    },
    /// Any other proposal, by its RFC 9420 code point.
    Other {
        /// The MLS proposal type.
        proposal_type: u16,
    },
}

/// An external commit and the group it is for.
#[derive(Debug, Clone, Copy)]
pub struct ExternalCommit<'a> {
    /// The kind of group.
    pub group: RejoinGroup,
    /// Whether every leaf of the group, and the new leaf, lists `0xF0AA`
    /// (device-pause: Pause needs every member's app).
    pub every_leaf_capable: bool,
    /// The `extension_data` of the group context's paused list, if it has one.
    pub paused: Option<&'a [u8]>,
    /// The commit's proposals.
    pub proposals: &'a [ExternalProposal],
    /// The credential of the new leaf.
    pub credential: &'a DeviceCredential,
    /// The signature key of the new leaf.
    pub leaf_signature_key: &'a [u8],
    /// The pinned identity key of the credential's user, if one is known.
    pub pinned_identity_key: Option<&'a [u8]>,
    /// The signature key of the leaf the same device has in the group now.
    pub old_leaf_signature_key: Option<&'a [u8]>,
    /// Whether the device's user is in the group's admin set.
    pub is_admin: bool,
    /// Whether any device of an admin has a leaf in the group now.
    pub admin_has_leaf: bool,
}

/// What the server knows and a client cannot. A client passes the default: an
/// unknown fact never refuses a commit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RejoinFacts {
    /// The device that authenticated the stream the commit came on.
    pub authenticated: Option<DeviceId>,
    /// Whether the device is revoked.
    pub revoked: Option<bool>,
    /// Whether the device has been paused longer than the return limit.
    pub past_limit: Option<bool>,
    /// For a hidden game group: whether the device has a leaf in the parent. The
    /// offered referee is in no parent and counts as having one.
    pub in_parent: Option<bool>,
}

/// How an allowed external commit puts the device back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejoin {
    /// A paused device returns.
    Return,
    /// A device that fell behind replaces its own old leaf.
    Resync,
}

/// Why an external commit is refused; the server answers `POLICY_VIOLATION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RejoinError {
    /// A leaf does not list `0xF0AA`.
    #[error("a member's app does not list the pause extension 0xF0AA; it must update first")]
    OldLeaf,
    /// The commit does not hold exactly one ExternalInit.
    #[error("an external commit holds exactly one ExternalInit")]
    ExternalInit,
    /// The commit holds more than one Remove.
    #[error("an external commit holds at most one Remove")]
    TooManyRemoves,
    /// The commit holds a proposal of this other type.
    #[error("an external commit may not hold a proposal of type {0}")]
    OtherProposal(u16),
    /// No identity key is pinned for the device's user.
    #[error("the device's user has no pinned identity key")]
    UnknownUser,
    /// The certificate does not verify against the pinned identity key.
    #[error("the new leaf's certificate does not verify: {0}")]
    Certificate(#[from] CertificateError),
    /// The leaf's signature key is not the one its certificate names.
    #[error("the new leaf's key is not the certified one")]
    LeafKey,
    /// Another device authenticated the stream (server only).
    #[error("the new leaf is not the authenticated device's")]
    NotAuthenticatedDevice,
    /// The device is revoked (server only).
    #[error("the device is revoked")]
    Revoked,
    /// The device has no leaf in the game group's parent (server only).
    #[error("the device is not in the game group's parent")]
    NotInParent,
    /// The group's paused list does not parse.
    #[error(transparent)]
    PausedSet(#[from] PausedSetError),
    /// The device has a leaf, and the commit does not remove it.
    #[error("the commit does not remove the device's old leaf")]
    OldLeafKept,
    /// The commit removes another device's leaf.
    #[error("the commit removes another device")]
    RemovesAnother,
    /// The device's old leaf has another signature key.
    #[error("the device's old leaf has another key")]
    OldLeafKey,
    /// The device has neither a leaf nor an entry with its certificate.
    #[error("the device has neither a leaf nor a paused entry in the group")]
    NotAMember,
    /// The return setting is off for this device.
    #[error("paused devices do not return by themselves in this group")]
    ReturnOff,
    /// The entry says a person must agree first.
    #[error("a person must agree before the device returns")]
    NeedsApproval,
    /// The device was paused too long; its entry is not marked yet (server only).
    #[error("the device was paused longer than the return limit")]
    PastLimit,
}

/// Whether an external commit may put its device into the group (Who may rejoin;
/// Return setting; Return limit).
pub fn check_external_commit(
    commit: &ExternalCommit<'_>,
    facts: &RejoinFacts,
) -> Result<Rejoin, RejoinError> {
    if !commit.every_leaf_capable {
        return Err(RejoinError::OldLeaf);
    }
    let removed = check_proposals(commit.proposals)?;

    let device = commit.credential;
    let pinned = commit.pinned_identity_key.ok_or(RejoinError::UnknownUser)?;
    device.verify(pinned)?;
    if commit.leaf_signature_key != device.mls_public_key {
        return Err(RejoinError::LeafKey);
    }
    if facts
        .authenticated
        .is_some_and(|authenticated| authenticated != device.device_id)
    {
        return Err(RejoinError::NotAuthenticatedDevice);
    }
    if facts.revoked == Some(true) {
        return Err(RejoinError::Revoked);
    }
    if commit.group == RejoinGroup::HiddenGame && facts.in_parent == Some(false) {
        return Err(RejoinError::NotInParent);
    }

    let paused = PausedSet::read(commit.paused)?;
    if removed.is_some_and(|removed| removed != device.device_id) {
        return Err(RejoinError::RemovesAnother);
    }
    if let Some(old_key) = commit.old_leaf_signature_key {
        if removed.is_none() {
            return Err(RejoinError::OldLeafKept);
        }
        if old_key != device.mls_public_key {
            return Err(RejoinError::OldLeafKey);
        }
        return Ok(Rejoin::Resync);
    }
    let entry = paused
        .get(&device.device_id)
        .filter(|entry| entry.credential == *device && removed.is_none())
        .ok_or(RejoinError::NotAMember)?;

    let is_admin = commit.group == RejoinGroup::Admin && commit.is_admin;
    if commit.group == RejoinGroup::Admin && !paused.auto_return && !is_admin {
        return Err(RejoinError::ReturnOff);
    }
    let exempt_from_limit =
        commit.group == RejoinGroup::HiddenGame || (is_admin && !commit.admin_has_leaf);
    if !exempt_from_limit {
        if entry.needs_approval {
            return Err(RejoinError::NeedsApproval);
        }
        if facts.past_limit == Some(true) {
            return Err(RejoinError::PastLimit);
        }
    }
    Ok(Rejoin::Return)
}

/// The device the commit removes, if its proposals are ones an external commit
/// may hold.
fn check_proposals(proposals: &[ExternalProposal]) -> Result<Option<DeviceId>, RejoinError> {
    let mut inits = 0usize;
    let mut removed = None;
    for proposal in proposals {
        match proposal {
            ExternalProposal::ExternalInit => inits += 1,
            ExternalProposal::Remove { device_id } => {
                if removed.replace(*device_id).is_some() {
                    return Err(RejoinError::TooManyRemoves);
                }
            }
            ExternalProposal::Other { proposal_type } => {
                return Err(RejoinError::OtherProposal(*proposal_type));
            }
        }
    }
    if inits != 1 {
        return Err(RejoinError::ExternalInit);
    }
    Ok(removed)
}
