//! device-pause: the paused list in a group's context and who may change it
//! (change `quiet-devices-self-rejoin`, design D2, D3).
//!
//! A quiet device loses its leaf but stays a member: the commit that removes the
//! leaf records the device in the group context extension
//! [`PAUSE_EXTENSION_TYPE`], a [`PausedSet`]. [`check_paused_change`] decides
//! whether a member's commit may leave the list as it does. The server and every
//! client read the commit with OpenMLS, describe it as a [`PausedChange`] and
//! call it, so all give the same answer. What only the server knows
//! ([`DeviceFacts`]) is optional: a client leaves it out and accepts what the
//! server vouches for.

use std::collections::BTreeMap;
use std::time::Duration;

use prost::Message as _;

use crate::DAY;
use crate::device_identity::{CredentialError, DeviceCredential, DeviceId, SignedCertificateWire};
use crate::group_membership::Committer;

pub use crate::group_membership::PAUSE_EXTENSION_TYPE;

/// The most entries a [`PausedSet`] holds; past it no further device is paused
/// (Paused list in the group context).
pub const MAX_PAUSED_DEVICES: usize = 256;

/// The least time between two nudges of one device (Nudge a quiet device).
pub const NUDGE_MIN_INTERVAL: Duration = Duration::from_secs(DAY);

/// The wire form of `vyajena.v1.PausedDevice`.
#[derive(Clone, PartialEq, prost::Message)]
struct PausedDeviceWire {
    #[prost(message, optional, tag = "1")]
    certificate: Option<SignedCertificateWire>,
    #[prost(bool, tag = "2")]
    needs_approval: bool,
}

/// The wire form of `vyajena.v1.PausedSet`.
#[derive(Clone, PartialEq, prost::Message)]
struct PausedSetWire {
    #[prost(bool, tag = "1")]
    auto_return_off: bool,
    #[prost(message, repeated, tag = "2")]
    devices: Vec<PausedDeviceWire>,
}

/// Why a [`PAUSE_EXTENSION_TYPE`] value is not a paused list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PausedSetError {
    /// It does not decode, or is not the one canonical encoding.
    #[error("the paused list is malformed")]
    Malformed,
    /// An entry carries no usable device certificate.
    #[error("the paused list has a bad certificate: {0}")]
    Certificate(#[from] CredentialError),
    /// The entries are not in device id order.
    #[error("the paused list is not sorted")]
    Unsorted,
    /// A device appears twice.
    #[error("the paused list repeats a device")]
    Duplicate,
    /// It holds more than [`MAX_PAUSED_DEVICES`] entries.
    #[error("the paused list holds more than {MAX_PAUSED_DEVICES} devices")]
    TooMany,
}

/// One paused device of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedDevice {
    /// The credential its leaf carried.
    pub credential: DeviceCredential,
    /// Whether a person must agree before it returns (self-rejoin: Return
    /// limit).
    pub needs_approval: bool,
}

/// A group's paused list (Paused list in the group context).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedSet {
    /// Whether paused devices return by themselves (self-rejoin: Return
    /// setting).
    pub auto_return: bool,
    devices: BTreeMap<DeviceId, PausedDevice>,
}

impl Default for PausedSet {
    /// What a group without the extension has: nobody paused, `auto_return` on.
    fn default() -> Self {
        Self {
            auto_return: true,
            devices: BTreeMap::new(),
        }
    }
}

impl PausedSet {
    /// The set a group context holds: the parsed `extension_data`, or the
    /// default without the extension.
    pub fn read(extension_data: Option<&[u8]>) -> Result<Self, PausedSetError> {
        extension_data.map_or_else(|| Ok(Self::default()), Self::parse)
    }

    /// Parses the extension's `extension_data`. Every set has exactly one
    /// encoding: anything else, an unknown field included, is refused.
    pub fn parse(data: &[u8]) -> Result<Self, PausedSetError> {
        let wire = PausedSetWire::decode(data).map_err(|_| PausedSetError::Malformed)?;
        if wire.devices.len() > MAX_PAUSED_DEVICES {
            return Err(PausedSetError::TooMany);
        }
        if wire.encode_to_vec() != data {
            return Err(PausedSetError::Malformed);
        }
        let mut devices = BTreeMap::new();
        let mut last: Option<DeviceId> = None;
        for entry in wire.devices {
            let certificate = entry.certificate.ok_or(PausedSetError::Malformed)?;
            let credential = DeviceCredential::from_wire(certificate)?;
            let id = credential.device_id;
            match last.map(|last| last.cmp(&id)) {
                None | Some(std::cmp::Ordering::Less) => {}
                Some(std::cmp::Ordering::Equal) => return Err(PausedSetError::Duplicate),
                Some(std::cmp::Ordering::Greater) => return Err(PausedSetError::Unsorted),
            }
            last = Some(id);
            devices.insert(
                id,
                PausedDevice {
                    credential,
                    needs_approval: entry.needs_approval,
                },
            );
        }
        Ok(Self {
            auto_return: !wire.auto_return_off,
            devices,
        })
    }

    /// The extension's `extension_data`.
    pub fn encode(&self) -> Vec<u8> {
        PausedSetWire {
            auto_return_off: !self.auto_return,
            devices: self
                .devices
                .values()
                .map(|device| PausedDeviceWire {
                    certificate: Some(device.credential.to_wire()),
                    needs_approval: device.needs_approval,
                })
                .collect(),
        }
        .encode_to_vec()
    }

    /// The entry of `device`.
    pub fn get(&self, device: &DeviceId) -> Option<&PausedDevice> {
        self.devices.get(device)
    }

    /// The entries, in device id order.
    pub fn devices(&self) -> impl ExactSizeIterator<Item = &PausedDevice> {
        self.devices.values()
    }

    /// Records the device of `credential` as paused, replacing an older entry.
    pub fn pause(&mut self, credential: DeviceCredential) -> Result<(), PausedSetError> {
        if self.devices.len() >= MAX_PAUSED_DEVICES
            && !self.devices.contains_key(&credential.device_id)
        {
            return Err(PausedSetError::TooMany);
        }
        self.devices.insert(
            credential.device_id,
            PausedDevice {
                credential,
                needs_approval: false,
            },
        );
        Ok(())
    }

    /// Drops the entry of `device`; whether it had one.
    pub fn drop_entry(&mut self, device: &DeviceId) -> bool {
        self.devices.remove(device).is_some()
    }

    /// Sets `needs_approval` on the entry of `device`; whether it has one.
    pub fn require_approval(&mut self, device: &DeviceId) -> bool {
        match self.devices.get_mut(device) {
            Some(entry) => {
                entry.needs_approval = true;
                true
            }
            None => false,
        }
    }
}

/// What the server knows about a device and a client cannot. A client passes the
/// default: an unknown fact never refuses a change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceFacts {
    /// Whether the device is quiet right now (A quiet device is paused).
    pub quiet: Option<bool>,
    /// Whether the device is revoked.
    pub revoked: Option<bool>,
    /// Whether the device has been paused longer than the return limit.
    pub past_limit: Option<bool>,
}

/// The parts of a group context the paused list rule reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextView<'a> {
    /// The `extension_data` of [`PAUSE_EXTENSION_TYPE`], if the context has it.
    pub paused: Option<&'a [u8]>,
    /// The types of the private (`0xF0..`) extensions the context carries.
    pub private_extensions: &'a [u16],
    /// The extension types its required capabilities name.
    pub required_extensions: &'a [u16],
}

/// A leaf a commit removes, whoever proposed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedLeaf<'a> {
    /// Its leaf index.
    pub leaf_index: u32,
    /// The credential it carried.
    pub credential: &'a DeviceCredential,
    /// Whether it is a service account's device, the game referee.
    pub is_service: bool,
    /// Whether the server's external sender proposed the Remove.
    pub by_server: bool,
}

/// A member's commit, as far as the paused list rule needs it.
#[derive(Debug, Clone, Copy)]
pub struct PausedChange<'a> {
    /// The committing device. In a hidden game group `is_admin` speaks of the
    /// parent's admin set.
    pub committer: Committer<'a>,
    /// Whether the group is a DM, or the hidden game group of one: it has no
    /// admin, whatever `committer.is_admin` says.
    pub is_dm: bool,
    /// The group context before the commit.
    pub before: ContextView<'a>,
    /// The group context the commit creates.
    pub after: ContextView<'a>,
    /// Whether the commit changes the context in any other way: another
    /// extension's data, or required proposal or credential types.
    pub other_context_changed: bool,
    /// Whether every leaf before the commit, and every leaf it adds, lists
    /// [`PAUSE_EXTENSION_TYPE`].
    pub every_leaf_capable: bool,
    /// The leaves the commit removes.
    pub removed: &'a [RemovedLeaf<'a>],
    /// The devices the commit adds.
    pub added: &'a [DeviceId],
    /// The users (`name@server`) with a leaf once the commit is applied.
    pub users_after: &'a [&'a str],
}

/// Why a commit's change of the paused list is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PausedChangeError {
    /// The list before or after the commit does not parse.
    #[error(transparent)]
    Malformed(#[from] PausedSetError),
    /// A leaf does not list [`PAUSE_EXTENSION_TYPE`] (Pause needs every member's
    /// app).
    #[error("a member's app does not list the pause extension 0xF0AA; it must update first")]
    OldLeaf,
    /// The context carries the list, but its required capabilities do not name
    /// this private extension of the context.
    #[error("the required capabilities do not name the extension {0:#06x}")]
    NotRequired(u16),
    /// A non-admin changed something else in the group context.
    #[error("a member changed another part of the group context")]
    OtherContextChanged,
    /// `auto_return` changed in a DM.
    #[error("a DM has no return setting")]
    ReturnSettingInDm,
    /// A non-admin changed `auto_return`.
    #[error("only an admin of the group changes the return setting")]
    ReturnSettingByMember,
    /// An entry was added without the Remove of the device's leaf.
    #[error("a device is listed as paused but its leaf is not removed")]
    PausedWithoutRemove,
    /// An entry was added for a device the same commit adds.
    #[error("a device is listed as paused and added in one commit")]
    PausedAndAdded,
    /// An added entry does not carry the certificate of the removed leaf.
    #[error("a paused entry does not carry the removed leaf's certificate")]
    WrongCertificate,
    /// The committer paused itself.
    #[error("a device cannot pause itself")]
    PausedItself,
    /// The game referee's device was paused.
    #[error("the referee's device is never paused")]
    RefereePaused,
    /// The paused device is not quiet (server only).
    #[error("the paused device is not quiet")]
    NotQuiet,
    /// The paused device is revoked (server only).
    #[error("a revoked device is removed, not paused")]
    PausedRevoked,
    /// The committer may not drop the entry.
    #[error("the committer may not drop this paused entry")]
    DropNotAllowed,
    /// A leaf was removed while the device's older entry stayed.
    #[error("a removed device's paused entry is not dropped")]
    EntryLeftBehind,
    /// The last leaf of another user was removed while entries of that user
    /// stayed (server only: a client cannot tell that no removed device is
    /// revoked).
    #[error("a removed person's paused entries are not all dropped")]
    PersonLeftBehind,
    /// `needs_approval` was cleared.
    #[error("needs_approval is never cleared")]
    ApprovalCleared,
    /// `needs_approval` was set before the device was past the return limit.
    #[error("needs_approval is set before the return limit")]
    BeforeLimit,
}

/// Whether a member's commit may leave the paused list as it does (Paused list
/// in the group context; Pause needs every member's app). To be called for every
/// commit a member makes, also one that does not touch the list: removing a
/// device with an entry must drop the entry, and removing another user's last leaf
/// every entry of that user. External commits have their own rule
/// ([`crate::self_rejoin::check_external_commit`]).
///
/// `has_leaf` says which devices have a leaf before the commit, `facts` what the
/// server knows of a device.
///
/// Returns the devices the commit pauses. The caller describes their Removes as
/// [`ProposalKind::Pause`], and the commit's group context change as
/// [`ProposalKind::PausedList`], when it checks commit authority.
///
/// [`ProposalKind::Pause`]: crate::group_membership::ProposalKind::Pause
/// [`ProposalKind::PausedList`]: crate::group_membership::ProposalKind::PausedList
pub fn check_paused_change(
    change: &PausedChange<'_>,
    has_leaf: impl Fn(&DeviceId) -> bool,
    facts: impl Fn(&DeviceId) -> DeviceFacts,
) -> Result<Vec<DeviceId>, PausedChangeError> {
    let before = PausedSet::read(change.before.paused)?;
    let after = PausedSet::read(change.after.paused)?;
    let is_admin = change.committer.is_admin && !change.is_dm;

    check_context(change, is_admin)?;
    if before.auto_return != after.auto_return {
        if change.is_dm {
            return Err(PausedChangeError::ReturnSettingInDm);
        }
        if !is_admin {
            return Err(PausedChangeError::ReturnSettingByMember);
        }
    }

    let kept = |old: &PausedDevice, new: &PausedDevice| old.credential == new.credential;
    let newly_paused =
        |device: &DeviceId| after.get(device).is_some() && before.get(device).is_none();
    // The Remove itself has to pass commit authority, so this lets nobody evict
    // whom they could not evict before.
    let evicted = |user: &str| {
        let leaves = || {
            change
                .removed
                .iter()
                .filter(|leaf| leaf.credential.user == user)
        };
        !change.users_after.contains(&user)
            && !leaves().any(|leaf| newly_paused(&leaf.credential.device_id))
            && leaves().any(|leaf| {
                !leaf.by_server && facts(&leaf.credential.device_id).revoked != Some(true)
            })
    };
    for old in before.devices() {
        let id = &old.credential.device_id;
        if after.get(id).is_some_and(|new| kept(old, new)) {
            continue;
        }
        let may_drop = is_admin
            || old.credential.user == change.committer.user
            || has_leaf(id)
            || change.added.contains(id)
            || evicted(&old.credential.user)
            || facts(id).revoked != Some(false);
        if !may_drop {
            return Err(PausedChangeError::DropNotAllowed);
        }
    }

    let mut paused = Vec::new();
    for new in after.devices() {
        let id = &new.credential.device_id;
        let removed = change
            .removed
            .iter()
            .find(|leaf| leaf.credential.device_id == *id);
        match before.get(id) {
            Some(old) if kept(old, new) => {
                if removed.is_some() {
                    return Err(PausedChangeError::EntryLeftBehind);
                }
                match (old.needs_approval, new.needs_approval) {
                    (true, false) => return Err(PausedChangeError::ApprovalCleared),
                    (false, true) if facts(id).past_limit == Some(false) => {
                        return Err(PausedChangeError::BeforeLimit);
                    }
                    _ => {}
                }
            }
            _ => {
                check_pause(change, new, removed, facts(id))?;
                paused.push(*id);
            }
        }
    }

    let leaves_an_entry = change.removed.iter().any(|leaf| {
        let user = &leaf.credential.user;
        let device = &leaf.credential.device_id;
        user != change.committer.user
            && !leaf.by_server
            && !paused.contains(device)
            && !change.users_after.contains(&user.as_str())
            && after.devices().any(|entry| entry.credential.user == *user)
            && facts(device).revoked == Some(false)
    });
    if leaves_an_entry {
        return Err(PausedChangeError::PersonLeftBehind);
    }
    Ok(paused)
}

fn check_context(change: &PausedChange<'_>, is_admin: bool) -> Result<(), PausedChangeError> {
    let (before, after) = (&change.before, &change.after);
    if after.paused.is_some() {
        if !change.every_leaf_capable {
            return Err(PausedChangeError::OldLeaf);
        }
        let missing = std::iter::once(&PAUSE_EXTENSION_TYPE)
            .chain(after.private_extensions)
            .find(|required| !after.required_extensions.contains(required));
        if let Some(missing) = missing {
            return Err(PausedChangeError::NotRequired(*missing));
        }
    }
    if is_admin {
        return Ok(());
    }
    // Requiring the context's own private extensions is part of adding the list.
    let required_kept = before
        .required_extensions
        .iter()
        .all(|required| after.required_extensions.contains(required));
    let only_needed_added = after.required_extensions.iter().all(|required| {
        before.required_extensions.contains(required)
            || *required == PAUSE_EXTENSION_TYPE
            || after.private_extensions.contains(required)
    });
    if change.other_context_changed || !required_kept || !only_needed_added {
        return Err(PausedChangeError::OtherContextChanged);
    }
    Ok(())
}

fn check_pause(
    change: &PausedChange<'_>,
    entry: &PausedDevice,
    removed: Option<&RemovedLeaf<'_>>,
    facts: DeviceFacts,
) -> Result<(), PausedChangeError> {
    let leaf = removed.ok_or(PausedChangeError::PausedWithoutRemove)?;
    if change.added.contains(&entry.credential.device_id) {
        return Err(PausedChangeError::PausedAndAdded);
    }
    if leaf.credential != &entry.credential {
        return Err(PausedChangeError::WrongCertificate);
    }
    if leaf.leaf_index == change.committer.leaf_index {
        return Err(PausedChangeError::PausedItself);
    }
    if leaf.is_service {
        return Err(PausedChangeError::RefereePaused);
    }
    if entry.needs_approval {
        return Err(PausedChangeError::BeforeLimit);
    }
    if facts.revoked == Some(true) {
        return Err(PausedChangeError::PausedRevoked);
    }
    if facts.quiet == Some(false) {
        return Err(PausedChangeError::NotQuiet);
    }
    Ok(())
}
