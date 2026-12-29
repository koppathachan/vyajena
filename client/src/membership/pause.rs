//! device-pause: Paused list in the group context, on the device: the paused
//! list a commit of this device leaves behind (change
//! `quiet-devices-self-rejoin`). What another member's commit may do is checked
//! in [`crate::mls::pause`].

use std::collections::BTreeSet;

use openmls::prelude::{KeyPackage, LeafNodeIndex, MlsGroup};
use protocol::device_identity::DeviceCredential;
use protocol::device_pause::{MAX_PAUSED_DEVICES, PausedSet};

use super::{CommitPlan, pending_removals};
use crate::events::{DeviceId, UserId};
use crate::mls::group as mls_group;
use crate::mls::pause::leaf_credential;
use crate::mls::{MlsError, verify};

/// What a commit changes in the paused list on purpose. The entries its Adds and
/// Removes make obsolete are dropped without being named here ([`paused_after`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PausePlan {
    /// Leaves to remove with a paused entry in their place.
    pub pause: Vec<LeafNodeIndex>,
    /// Paused devices that need a person's agreement from now on (self-rejoin:
    /// Return limit).
    pub needs_approval: Vec<DeviceId>,
    /// Entries to drop.
    pub drop: Vec<DeviceId>,
    /// Users whose every entry is dropped: the people a commit removes.
    pub drop_users: Vec<UserId>,
    /// What to set the return setting to (self-rejoin: Return setting).
    pub auto_return: Option<bool>,
}

/// What the server asks a member to commit (device-pause: A quiet device is
/// paused; Revoked while paused; self-rejoin: Return limit).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Owed {
    /// Quiet devices, each with the encryption key of the leaf it had when the
    /// server named it: a device with another leaf by now has come back.
    pub quiet: Vec<(DeviceId, Vec<u8>)>,
    /// Revoked devices still in the paused list.
    pub revoked: Vec<DeviceId>,
    /// Devices paused for longer than the return limit.
    pub needs_approval: Vec<DeviceId>,
}

/// The part of `owed` that is still to be done in `group`, as one commit's plan,
/// or `None` when nothing is left: another member may have done it since. A quiet
/// device whose older entry is still listed only loses that entry here, and is
/// paused by the next commit (Paused list in the group context). `own` is never
/// paused, and `is_service` says which users are service accounts, the game
/// referee among them.
pub fn plan_upkeep(
    group: &MlsGroup,
    owed: &Owed,
    own: &DeviceId,
    is_service: impl Fn(&UserId) -> bool,
) -> Result<Option<PausePlan>, MlsError> {
    let paused = current(group)?;
    let leaving = pending_removals(group);
    let mut plan = PausePlan::default();
    let mut room = MAX_PAUSED_DEVICES.saturating_sub(paused.devices().len());
    for (device, seen) in &owed.quiet {
        let Some((leaf, key)) = super::leaf_fingerprint(group, device) else {
            continue;
        };
        if device == own || key != *seen || leaving.contains(&leaf) {
            continue;
        }
        let service = verify::member_claim(group, leaf).is_ok_and(|claim| is_service(claim.user()));
        if service {
            continue;
        }
        if paused.get(device).is_some() {
            plan.drop.push(*device);
        } else if room > 0 {
            room -= 1;
            plan.pause.push(leaf);
        }
    }
    for device in &owed.revoked {
        if paused.get(device).is_some() && !plan.drop.contains(device) {
            plan.drop.push(*device);
        }
    }
    for device in &owed.needs_approval {
        let unmarked = paused
            .get(device)
            .is_some_and(|entry| !entry.needs_approval);
        if unmarked && !plan.drop.contains(device) {
            plan.needs_approval.push(*device);
        }
    }
    Ok((plan != PausePlan::default()).then_some(plan))
}

/// The devices paused in `group`, with their users: those with an entry and no
/// leaf.
pub fn paused_devices(group: &MlsGroup) -> Vec<(UserId, DeviceId)> {
    let Ok(set) = current(group) else {
        return Vec::new();
    };
    set.devices()
        .filter(|entry| verify::leaf_of(group, &entry.credential.device_id).is_none())
        .filter_map(|entry| {
            let user = UserId::parse(&entry.credential.user)?;
            Some((user, entry.credential.device_id))
        })
        .collect()
}

/// Every member device of `group`, a paused one included (device-pause: A paused
/// device stays a member).
pub fn member_devices(group: &MlsGroup) -> Vec<(UserId, DeviceId)> {
    verify::members(group)
        .into_iter()
        .map(|(_, claim)| (claim.claimed.user, claim.claimed.device_id))
        .chain(paused_devices(group))
        .collect()
}

/// Every user with a member device in `group`, a paused one included.
pub fn member_users(group: &MlsGroup) -> BTreeSet<UserId> {
    member_devices(group)
        .into_iter()
        .map(|(user, _)| user)
        .collect()
}

/// The members of `group` whose every device is paused: they are away.
pub fn away_users(group: &MlsGroup) -> BTreeSet<UserId> {
    let here: BTreeSet<UserId> = verify::members(group)
        .into_iter()
        .map(|(_, claim)| claim.claimed.user)
        .collect();
    paused_devices(group)
        .into_iter()
        .map(|(user, _)| user)
        .filter(|user| !here.contains(user))
        .collect()
}

/// Whether any device of `user` is paused in `group`.
pub fn has_paused_device(group: &MlsGroup, user: &UserId) -> bool {
    let user = user.to_string();
    current(group).is_ok_and(|set| set.devices().any(|entry| entry.credential.user == user))
}

/// Whether `device` is paused in `group`: it has an entry and no leaf.
pub fn is_paused(group: &MlsGroup, device: &DeviceId) -> bool {
    current(group).is_ok_and(|set| set.get(device).is_some())
        && verify::leaf_of(group, device).is_none()
}

fn current(group: &MlsGroup) -> Result<PausedSet, MlsError> {
    mls_group::paused_set(group.extensions()).map_err(|e| MlsError::new("the paused list", e))
}

fn added_credential(key_package: &KeyPackage) -> Option<DeviceCredential> {
    leaf_credential(key_package.leaf_node())
}

/// The paused list after a commit of `plan` and every pending proposal, or `None`
/// when it stays as it is. An eviction leaves no way back: the entry of every
/// removed and every added device goes, and so does every entry of a person whose
/// last leaf this commit removes (device-pause: Paused list in the group context).
pub(super) fn paused_after(
    group: &MlsGroup,
    plan: &CommitPlan,
) -> Result<Option<PausedSet>, MlsError> {
    let before = current(group)?;
    let mut after = before.clone();
    let credential_at =
        |leaf: &LeafNodeIndex| group.public_group().leaf(*leaf).and_then(leaf_credential);
    let added: Vec<DeviceCredential> = plan.adds.iter().filter_map(added_credential).collect();
    let by_server = pending_removals(group);
    let removed: Vec<LeafNodeIndex> = plan
        .removes
        .iter()
        .chain(&plan.paused.pause)
        .chain(&by_server)
        .copied()
        .collect();

    if let Some(on) = plan.paused.auto_return {
        after.auto_return = on;
    }
    for credential in added.iter() {
        after.drop_entry(&credential.device_id);
    }
    for credential in plan
        .removes
        .iter()
        .chain(&by_server)
        .filter_map(credential_at)
    {
        after.drop_entry(&credential.device_id);
    }
    for device in &plan.paused.drop {
        after.drop_entry(device);
    }

    let own_user = credential_at(&group.own_leaf_index()).map(|own| own.user);
    let mut gone: Vec<String> = plan
        .paused
        .drop_users
        .iter()
        .map(ToString::to_string)
        .collect();
    for credential in plan.removes.iter().filter_map(credential_at) {
        let stays = group
            .members()
            .filter(|member| !removed.contains(&member.index))
            .filter_map(|member| credential_at(&member.index))
            .chain(added.iter().cloned())
            .any(|other| other.user == credential.user);
        if !stays && own_user.as_ref() != Some(&credential.user) {
            gone.push(credential.user);
        }
    }
    let left: Vec<DeviceId> = after
        .devices()
        .filter(|entry| gone.contains(&entry.credential.user))
        .map(|entry| entry.credential.device_id)
        .collect();
    for device in &left {
        after.drop_entry(device);
    }

    for device in &plan.paused.needs_approval {
        after.require_approval(device);
    }
    for leaf in &plan.paused.pause {
        let credential = credential_at(leaf)
            .ok_or_else(|| MlsError("a leaf to pause carries no device certificate".into()))?;
        after
            .pause(credential)
            .map_err(|e| MlsError::new("pausing a device", e))?;
    }
    Ok((after != before).then_some(after))
}
