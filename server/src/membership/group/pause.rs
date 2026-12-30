//! device-pause: Paused list in the group context; Pause needs every member's
//! app (change `quiet-devices-self-rejoin`). Reads a member's staged commit as a
//! [`PausedChange`], with everything only the server knows, for
//! [`check_paused_change`], and tells the commit decision which of its proposals
//! that rule allowed.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    BasicCredential, ExtensionType, GroupContext, LeafNode, LeafNodeIndex, Proposal, ProposalType,
    StagedCommit,
};
use protocol::device_identity::{DeviceCredential, DeviceId};
use protocol::device_pause::{
    ContextView, DeviceFacts, PausedChange, PausedChangeError, PausedSet, RemovedLeaf,
    check_paused_change,
};
use protocol::group_membership::{Committer, PAUSE_EXTENSION_TYPE, ProposalSender};
use protocol::service_accounts::AccountClass;
use rusqlite::Connection;

use super::{CommitContext, GroupState, HandshakeRejection, Review, malformed, policy};
use crate::federation::{identities, revocations};
use crate::membership::decision::ReviewedKind;
use crate::membership::{certificate, inactivity, paused};
use crate::store::{StoreError, records};

/// The extension types from the private range the app's own extensions use.
const PRIVATE_EXTENSIONS: std::ops::RangeInclusive<u16> = 0xF000..=0xF0FF;

/// What a member's commit does to the paused list, once allowed.
#[derive(Debug, Default)]
pub(super) struct PauseOutcome {
    /// The devices it pauses.
    pub paused: Vec<DeviceId>,
    /// The paused devices it marks as needing a person's agreement.
    pub marked: Vec<DeviceId>,
}

/// Whether `leaf` lists `0xF0AA` in its own capabilities.
pub(super) fn leaf_pause_capable(leaf: &LeafNode) -> bool {
    leaf.capabilities()
        .extensions()
        .contains(&ExtensionType::Unknown(PAUSE_EXTENSION_TYPE))
}

/// A leaf's device credential, unless it does not decode as one.
pub(in crate::membership) fn leaf_credential(leaf: &LeafNode) -> Option<DeviceCredential> {
    let basic = BasicCredential::try_from(leaf.credential().clone()).ok()?;
    DeviceCredential::parse(basic.identity()).ok()
}

/// A group context's paused list, as it carries it.
pub(super) fn paused_data(context: &GroupContext) -> Option<&[u8]> {
    context
        .extensions()
        .unknown(PAUSE_EXTENSION_TYPE)
        .map(|extension| extension.0.as_slice())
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
    fn read(context: &GroupContext) -> Result<Self, StoreError> {
        let inconsistent =
            |e| StoreError::Inconsistent(format!("a group context does not serialize: {e}"));
        let mut parts = Self {
            paused: paused_data(context).map(<[u8]>::to_vec),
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
                    .push(extension.tls_serialize_detached().map_err(inconsistent)?);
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
                    .push(kind.tls_serialize_detached().map_err(inconsistent)?);
            }
            for kind in required.credential_types() {
                parts
                    .other
                    .push(kind.tls_serialize_detached().map_err(inconsistent)?);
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

impl GroupState {
    /// Whether every leaf of the tree lists `0xF0AA`, so the group may pause
    /// devices and let them return (device-pause: Pause needs every member's
    /// app).
    pub fn pause_ready(&self) -> bool {
        self.group.members().all(|member| {
            self.group
                .leaf(member.index)
                .is_some_and(leaf_pause_capable)
        })
    }

    /// The group's paused list.
    pub(crate) fn paused_set(&self) -> Result<PausedSet, StoreError> {
        PausedSet::read(paused_data(self.group.group_context()))
            .map_err(|e| StoreError::Inconsistent(format!("the stored paused list: {e}")))
    }

    /// Checks what a member's commit does to the paused list
    /// ([`check_paused_change`]), for every commit. `is_dm` says whether the DM
    /// rule governs the group; `committer` is as the commit authority rule has it.
    /// Once allowed, describes the proposals that make the change to `review` as
    /// a pause and a paused list change; every other proposal stays as it is.
    pub(super) fn check_paused_list(
        &self,
        conn: &Connection,
        ctx: &CommitContext<'_>,
        committer: &Committer<'_>,
        is_dm: bool,
        staged: &StagedCommit,
        review: &mut Review,
    ) -> Result<Result<PauseOutcome, HandshakeRejection>, StoreError> {
        let before = ContextParts::read(self.group.group_context())?;
        let after = ContextParts::read(staged.group_context())?;
        let other_context_changed = before.other != after.other;

        let by_server: Vec<DeviceId> = review
            .proposals
            .iter()
            .filter(|proposal| proposal.sender == ProposalSender::Server)
            .filter_map(|proposal| match &proposal.kind {
                ReviewedKind::Remove { device_id, .. } => Some(*device_id),
                _ => None,
            })
            .collect();
        let mut leaves = Vec::new();
        for member in &review.removed {
            let credential = self
                .group
                .leaf(LeafNodeIndex::new(member.leaf_index))
                .and_then(leaf_credential);
            if let Some(credential) = credential {
                let is_service = is_service_user(conn, ctx, &credential.user)?;
                leaves.push((member.leaf_index, credential, is_service));
            }
        }
        let removed: Vec<RemovedLeaf<'_>> = leaves
            .iter()
            .map(|(leaf_index, credential, is_service)| RemovedLeaf {
                leaf_index: *leaf_index,
                credential,
                is_service: *is_service,
                by_server: by_server.contains(&credential.device_id),
            })
            .collect();
        let added: Vec<DeviceId> = review.added.iter().map(|leaf| leaf.device_id).collect();

        let sets = PausedSet::read(before.paused.as_deref())
            .and_then(|old| Ok((old, PausedSet::read(after.paused.as_deref())?)));
        let (old_set, new_set) = match sets {
            Ok(sets) => sets,
            Err(error) => return Ok(Err(malformed(error.to_string()))),
        };
        let mut facts = HashMap::new();
        let listed = old_set.devices().chain(new_set.devices());
        for credential in listed
            .map(|entry| &entry.credential)
            .chain(leaves.iter().map(|(_, credential, _)| credential))
        {
            if let Entry::Vacant(unknown) = facts.entry(credential.device_id) {
                unknown.insert(self.device_facts(conn, ctx, credential)?);
            }
        }
        let users_after = self.users_after(review);
        let users_after: Vec<&str> = users_after.iter().map(String::as_str).collect();
        let has_leaf: Vec<DeviceId> = self
            .group
            .members()
            .filter_map(|member| {
                certificate::from_credential(&member.credential)
                    .as_ref()
                    .and_then(certificate::claimed_device_id)
            })
            .collect();

        let change = PausedChange {
            committer: *committer,
            is_dm,
            before: before.view(),
            after: after.view(),
            other_context_changed,
            every_leaf_capable: self.pause_ready() && new_leaves_capable(staged),
            removed: &removed,
            added: &added,
            users_after: &users_after,
        };
        let allowed = check_paused_change(
            &change,
            |id| has_leaf.contains(id),
            |id| facts.get(id).copied().unwrap_or(UNKNOWN_DEVICE),
        );
        let paused = match allowed {
            Ok(paused) => paused,
            Err(PausedChangeError::Malformed(error)) => {
                return Ok(Err(malformed(error.to_string())));
            }
            Err(error) => return Ok(Err(policy(error.to_string()))),
        };
        if !paused.is_empty() && !ctx.limits.pause_enabled {
            return Ok(Err(policy("this server pauses no further device")));
        }

        let only_the_list_changed = before.paused != after.paused && !other_context_changed;
        for proposal in &mut review.proposals {
            match &proposal.kind {
                ReviewedKind::Remove { device_id, .. } if paused.contains(device_id) => {
                    proposal.kind = ReviewedKind::Pause;
                }
                ReviewedKind::Other(kind)
                    if *kind == u16::from(ProposalType::GroupContextExtensions)
                        && only_the_list_changed =>
                {
                    proposal.kind = ReviewedKind::PausedList;
                }
                _ => {}
            }
        }
        let marked = new_set
            .devices()
            .filter(|entry| entry.needs_approval)
            .map(|entry| entry.credential.device_id)
            .filter(|id| old_set.get(id).is_some_and(|old| !old.needs_approval))
            .collect();
        Ok(Ok(PauseOutcome { paused, marked }))
    }

    /// The users with a leaf once the commit of `review` is applied.
    fn users_after(&self, review: &Review) -> Vec<String> {
        let stays = self
            .group
            .members()
            .filter(|member| {
                !review
                    .removed
                    .iter()
                    .any(|removed| removed.leaf_index == member.index.u32())
            })
            .filter_map(|member| self.group.leaf(member.index).and_then(leaf_credential))
            .map(|credential| credential.user);
        let added = review
            .added
            .iter()
            .map(|leaf| format!("{}@{}", leaf.username, leaf.server_id));
        stays.chain(added).collect()
    }

    /// What the server knows of the device of `credential`, a `@peer` one's
    /// revocation as its own server reported it. Every fact is known: a device it
    /// has no record of is not quiet, not revoked and not past the limit, so
    /// nothing is allowed for its sake.
    fn device_facts(
        &self,
        conn: &Connection,
        ctx: &CommitContext<'_>,
        credential: &DeviceCredential,
    ) -> Result<DeviceFacts, StoreError> {
        let device = &credential.device_id;
        let entry = paused::entry(conn, self.group_id(), device)?;
        let revoked = match records::device(conn, device)? {
            Some(device) => device.revoked,
            None => match credential.user.rsplit_once('@') {
                Some((username, server_id)) => {
                    revocations::is_revoked(conn, device, username, server_id)?
                }
                None => false,
            },
        };
        let quiet = !ctx.hub.is_connected(device)
            && inactivity::is_quiet(conn, device, ctx.limits.inactivity_timeout, ctx.now)?;
        let past_limit =
            entry.is_some_and(|entry| entry.past_limit(ctx.limits.pause_return_limit, ctx.now));
        Ok(DeviceFacts {
            quiet: Some(quiet),
            revoked: Some(revoked),
            past_limit: Some(past_limit),
        })
    }
}

/// Stands in for facts not collected, which cannot happen: every listed and every
/// removed device has its own. They allow nothing.
const UNKNOWN_DEVICE: DeviceFacts = DeviceFacts {
    quiet: Some(false),
    revoked: Some(false),
    past_limit: Some(false),
};

/// Whether every leaf the commit adds or replaces lists `0xF0AA`.
fn new_leaves_capable(staged: &StagedCommit) -> bool {
    staged
        .update_path_leaf_node()
        .is_none_or(leaf_pause_capable)
        && staged
            .queued_proposals()
            .all(|queued| match queued.proposal() {
                Proposal::Add(add) => leaf_pause_capable(add.key_package().leaf_node()),
                Proposal::Update(update) => leaf_pause_capable(update.leaf_node()),
                _ => true,
            })
}

/// Whether `user_id` is a service account, here or on a peer: the game referee.
fn is_service_user(
    conn: &Connection,
    ctx: &CommitContext<'_>,
    user_id: &str,
) -> Result<bool, StoreError> {
    if ctx.referee == Some(user_id) {
        return Ok(true);
    }
    let Some((username, server_id)) = user_id.rsplit_once('@') else {
        return Ok(false);
    };
    if server_id == ctx.server_id {
        return records::is_service_username(conn, username);
    }
    Ok(identities::identity_with_class(conn, username, server_id)?
        .is_some_and(|(_, class): (_, AccountClass)| class.is_service()))
}
