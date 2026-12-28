//! device-pause: Paused list in the group context; Pause needs every member's app
//! (change `quiet-devices-self-rejoin`). Reads another member's staged commit as a
//! [`PausedChange`] for the rule the server applies too, [`check_paused_change`].
//! A client cannot know whether a device is quiet, revoked or past the return
//! limit, so it leaves [`DeviceFacts`] unknown.

use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    BasicCredential, ExtensionType, GroupContext, LeafNode, LeafNodeIndex, MlsGroup, Proposal,
    StagedCommit,
};
use protocol::device_identity::{DeviceCredential, DeviceId};
use protocol::device_pause::{
    ContextView, DeviceFacts, PausedChange, RemovedLeaf, check_paused_change,
};
use protocol::group_membership::{Committer, PAUSE_EXTENSION_TYPE};

use super::group as mls_group;
use super::verify::LeafProblem;

/// The extension types from the private range the app's own extensions use.
const PRIVATE_EXTENSIONS: std::ops::RangeInclusive<u16> = 0xF000..=0xF0FF;

/// A leaf's device credential, unless it does not decode as one.
pub fn leaf_credential(leaf: &LeafNode) -> Option<DeviceCredential> {
    let basic = BasicCredential::try_from(leaf.credential().clone()).ok()?;
    DeviceCredential::parse(basic.identity()).ok()
}

/// The parts of a group context a [`ContextView`] borrows, and the rest of it.
struct ContextParts {
    paused: Option<Vec<u8>>,
    private: Vec<u16>,
    required: Vec<u16>,
    /// Every other extension and the required proposal and credential types.
    other: Vec<Vec<u8>>,
}

impl ContextParts {
    fn read(context: &GroupContext) -> Result<Self, LeafProblem> {
        let unreadable = |_| LeafProblem::Structure("a group context does not serialize");
        let mut parts = Self {
            paused: mls_group::paused_data(context.extensions()).map(<[u8]>::to_vec),
            private: Vec::new(),
            required: Vec::new(),
            other: Vec::new(),
        };
        for extension in context.extensions().iter() {
            let kind = u16::from(extension.extension_type());
            if PRIVATE_EXTENSIONS.contains(&kind) {
                parts.private.push(kind);
            }
            if kind != PAUSE_EXTENSION_TYPE
                && extension.extension_type() != ExtensionType::RequiredCapabilities
            {
                parts
                    .other
                    .push(extension.tls_serialize_detached().map_err(unreadable)?);
            }
        }
        if let Some(required) = context.required_capabilities() {
            parts.required = required
                .extension_types()
                .iter()
                .map(|kind| u16::from(*kind))
                .collect();
            for kind in required.proposal_types() {
                parts
                    .other
                    .push(kind.tls_serialize_detached().map_err(unreadable)?);
            }
            for kind in required.credential_types() {
                parts
                    .other
                    .push(kind.tls_serialize_detached().map_err(unreadable)?);
            }
        }
        parts.other.sort_unstable();
        Ok(parts)
    }

    fn view(&self) -> ContextView<'_> {
        ContextView {
            paused: self.paused.as_deref(),
            private_extensions: &self.private,
            required_extensions: &self.required,
        }
    }
}

/// A leaf a commit removes.
pub(super) struct Removal {
    /// Its leaf index.
    pub leaf: LeafNodeIndex,
    /// Whether it is a service account's device, the game referee.
    pub is_service: bool,
    /// Whether the server's external sender proposed the Remove.
    pub by_server: bool,
}

/// What a commit does to the paused list, once allowed.
#[derive(Debug, Default)]
pub(super) struct PauseReview {
    /// The devices it pauses.
    pub paused: Vec<DeviceId>,
    /// Whether the paused list is all it changes in the group context.
    pub only_the_list: bool,
}

/// Whether a member's commit may leave the paused list as it does, for every
/// commit. `is_dm` says whether the DM rule governs the group; `committer` is as
/// the commit authority rule has it.
pub(super) fn check_paused_list(
    group: &MlsGroup,
    staged: &StagedCommit,
    committer: &Committer<'_>,
    is_dm: bool,
    removals: &[Removal],
) -> Result<PauseReview, LeafProblem> {
    let before = ContextParts::read(group.public_group().group_context())?;
    let after = ContextParts::read(staged.group_context())?;
    let other_context_changed = before.other != after.other;
    let credential_at =
        |leaf: LeafNodeIndex| group.public_group().leaf(leaf).and_then(leaf_credential);

    let mut leaves = Vec::new();
    for removal in removals {
        let credential = credential_at(removal.leaf).ok_or(LeafProblem::NoCertificate)?;
        leaves.push((removal, credential));
    }
    let removed: Vec<RemovedLeaf<'_>> = leaves
        .iter()
        .map(|(removal, credential)| RemovedLeaf {
            leaf_index: removal.leaf.u32(),
            credential,
            is_service: removal.is_service,
            by_server: removal.by_server,
        })
        .collect();
    let added: Vec<DeviceCredential> = staged
        .add_proposals()
        .filter_map(|add| leaf_credential(add.add_proposal().key_package().leaf_node()))
        .collect();
    let added_ids: Vec<DeviceId> = added.iter().map(|added| added.device_id).collect();
    let members: Vec<(LeafNodeIndex, DeviceCredential)> = group
        .members()
        .filter_map(|member| Some((member.index, credential_at(member.index)?)))
        .collect();
    let users_after: Vec<&str> = members
        .iter()
        .filter(|(leaf, _)| !removals.iter().any(|removal| removal.leaf == *leaf))
        .map(|(_, credential)| credential.user.as_str())
        .chain(added.iter().map(|added| added.user.as_str()))
        .collect();

    let change = PausedChange {
        committer: *committer,
        is_dm,
        before: before.view(),
        after: after.view(),
        other_context_changed,
        every_leaf_capable: mls_group::every_leaf_pauses(group.public_group())
            && new_leaves_pause(staged),
        removed: &removed,
        added: &added_ids,
        users_after: &users_after,
    };
    let paused = check_paused_change(
        &change,
        |id| members.iter().any(|(_, member)| member.device_id == *id),
        |_| DeviceFacts::default(),
    )?;
    Ok(PauseReview {
        paused,
        only_the_list: before.paused != after.paused && !other_context_changed,
    })
}

/// Whether every leaf the commit adds or replaces lists `0xF0AA`.
fn new_leaves_pause(staged: &StagedCommit) -> bool {
    staged
        .update_path_leaf_node()
        .is_none_or(mls_group::leaf_pauses)
        && staged
            .queued_proposals()
            .all(|queued| match queued.proposal() {
                Proposal::Add(add) => mls_group::leaf_pauses(add.key_package().leaf_node()),
                Proposal::Update(update) => mls_group::leaf_pauses(update.leaf_node()),
                _ => true,
            })
}
