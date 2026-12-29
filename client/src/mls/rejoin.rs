//! self-rejoin: Who may rejoin; Fresh group state for a returning device (change
//! `quiet-devices-self-rejoin`).
//!
//! OpenMLS checks no permission on an external commit, so
//! [`review_external_commit`] judges every one this device receives by the rule
//! the server applies too. A returning device reads the state the server hands
//! out into a [`RejoinState`], checks it, and builds its own external commit from
//! it ([`RejoinState::commit`]).

use std::collections::BTreeMap;

use openmls::messages::group_info::VerifiableGroupInfo;
use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    CredentialWithKey, Extensions, GroupContext, LeafNode, LeafNodeParameters, MlsGroup,
    MlsMessageBodyIn, MlsMessageIn, Proposal, ProposalStore, PublicGroup, RatchetTreeIn, Sender,
    StagedCommit,
};
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::signatures::Signer;
use protocol::device_identity::DeviceCredential;
use protocol::group_membership::GroupKind;
use protocol::self_rejoin::{
    ExternalCommit, ExternalProposal, Rejoin, RejoinError, RejoinFacts, RejoinGroup,
    check_external_commit,
};
use protocol::service_accounts::AccountClass;

use super::group as mls_group;
use super::pause::leaf_credential;
use super::verify::{self, CommitReview, LeafProblem};
use super::{MlsError, MlsProvider};
use crate::events::{DeviceId, UserId};
use crate::membership::StagedOwnCommit;

/// Why this device does not return with a state the server handed it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RejoinProblem {
    /// The GroupInfo or the ratchet tree does not decode.
    #[error("the group state does not decode")]
    Malformed,
    /// It is of another group.
    #[error("the group state is of another group")]
    OtherGroup,
    /// It is of an epoch before the one this device already had.
    #[error("the group state is of epoch {state}, before this device's {known}")]
    OldEpoch {
        /// The state's epoch.
        state: u64,
        /// This device's.
        known: u64,
    },
    /// OpenMLS refused it: a bad tree, or a signature of no member.
    #[error("the group state does not verify: {0}")]
    Unverified(String),
    /// Its kind, its DM users or its external senders are not the group's.
    #[error("the group state does not match the group: {0}")]
    OtherRules(&'static str),
    /// A member's leaf, or the group context, fails the check of a Welcome.
    #[error(transparent)]
    Member(#[from] LeafProblem),
    /// This device may not put itself back; only somebody else can add it.
    #[error("this device may not return by itself: {0}")]
    NotAllowed(RejoinError),
}

/// The rules of the group a device returns to, for [`check_external_commit`].
fn rejoin_group(extensions: &Extensions<GroupContext>) -> RejoinGroup {
    if mls_group::is_dm(extensions) {
        RejoinGroup::Dm
    } else if mls_group::is_game(extensions) {
        // Every member's core must decide alike, so the marker decides, not
        // whether this device knows the group's chat.
        RejoinGroup::HiddenGame
    } else {
        RejoinGroup::Admin
    }
}

/// A device's external commit, as [`check_external_commit`] sees it.
struct Attempt<'a> {
    proposals: &'a [ExternalProposal],
    credential: &'a DeviceCredential,
    signature_key: &'a [u8],
    lists_pause: bool,
    is_service: bool,
}

/// The shared rule over `group`, with every fact only the server knows unknown.
fn check(
    group: &PublicGroup,
    attempt: &Attempt<'_>,
    pinned: Option<&[u8]>,
) -> Result<Rejoin, RejoinError> {
    let extensions = group.group_context().extensions();
    let leaves: Vec<(&LeafNode, DeviceCredential)> = group
        .members()
        .filter_map(|member| {
            let leaf = group.leaf(member.index)?;
            Some((leaf, leaf_credential(leaf)?))
        })
        .collect();
    let old_leaf = leaves
        .iter()
        .find(|(_, credential)| credential.device_id == attempt.credential.device_id)
        .map(|(leaf, _)| leaf.signature_key().as_slice());
    let commit = ExternalCommit {
        group: rejoin_group(extensions),
        every_leaf_capable: mls_group::every_leaf_pauses(group) && attempt.lists_pause,
        paused: mls_group::paused_data(extensions),
        proposals: attempt.proposals,
        credential: attempt.credential,
        leaf_signature_key: attempt.signature_key,
        pinned_identity_key: pinned,
        old_leaf_signature_key: old_leaf,
        is_admin: !attempt.is_service
            && mls_group::is_admin_of(extensions, &attempt.credential.user),
        admin_has_leaf: leaves
            .iter()
            .any(|(_, credential)| mls_group::is_admin_of(extensions, &credential.user)),
    };
    check_external_commit(&commit, &RejoinFacts::default())
}

/// Whether `device` may be put back into `group` with nobody asked
/// (group-membership: Approved devices return without a person): this copy of
/// the group holds its leaf, or a paused entry it could return with by itself.
/// `pinned` is the identity key pinned for its user.
pub fn returns_without_a_person(
    group: &MlsGroup,
    device: &DeviceId,
    pinned: Option<&[u8]>,
    is_service: bool,
) -> bool {
    if verify::leaf_of(group, device).is_some() {
        return true;
    }
    let Ok(paused) = mls_group::paused_set(group.extensions()) else {
        return false;
    };
    let Some(entry) = paused.get(device) else {
        return false;
    };
    let attempt = Attempt {
        proposals: &[ExternalProposal::ExternalInit],
        credential: &entry.credential,
        signature_key: &entry.credential.mls_public_key,
        lists_pause: true,
        is_service,
    };
    check(group.public_group(), &attempt, pinned).is_ok()
}

/// The user and device an external commit brings, to look its identity key up.
pub fn returning_device(staged: &StagedCommit) -> Option<(UserId, DeviceId)> {
    let credential = leaf_credential(staged.update_path_leaf_node()?)?;
    Some((UserId::parse(&credential.user)?, credential.device_id))
}

/// Reviews an external commit before it is merged (self-rejoin: Who may rejoin):
/// it only puts back a device this group's own state holds a leaf or a paused
/// entry of, whatever the server accepted.
pub fn review_external_commit(
    group: &MlsGroup,
    staged: &StagedCommit,
    pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
    class: &dyn Fn(&UserId) -> AccountClass,
) -> Result<CommitReview, LeafProblem> {
    let leaf = staged
        .update_path_leaf_node()
        .ok_or(LeafProblem::Structure("an external commit without a leaf"))?;
    let credential = leaf_credential(leaf).ok_or(LeafProblem::NoCertificate)?;
    let user = UserId::parse(&credential.user).ok_or(LeafProblem::Malformed("the user id"))?;

    let mut review = CommitReview::default();
    let mut proposals = Vec::new();
    for queued in staged.queued_proposals() {
        if !matches!(queued.sender(), Sender::NewMemberCommit) {
            return Err(LeafProblem::Structure(
                "an external commit with another sender's proposal",
            ));
        }
        proposals.push(match queued.proposal() {
            Proposal::ExternalInit(_) => ExternalProposal::ExternalInit,
            Proposal::Remove(remove) => {
                let claim = verify::member_claim(group, remove.removed())?;
                let device_id = claim.claimed.device_id;
                review.removed.push((claim.claimed.user, device_id));
                ExternalProposal::Remove { device_id }
            }
            other => ExternalProposal::Other {
                proposal_type: u16::from(other.proposal_type()),
            },
        });
    }
    let attempt = Attempt {
        proposals: &proposals,
        credential: &credential,
        signature_key: leaf.signature_key().as_slice(),
        lists_pause: mls_group::leaf_pauses(leaf),
        is_service: class(&user).is_service(),
    };
    check(group.public_group(), &attempt, pinned(&user).as_deref())?;
    review.added.push((user, credential.device_id));
    review.returned = verify::returning(group, &review.added);
    Ok(review)
}

/// What this device knows of the group it returns to.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    /// The group's id.
    pub group_id: &'a [u8],
    /// This device's own copy of the group, however far behind.
    pub group: &'a MlsGroup,
    /// This device's user.
    pub user: &'a UserId,
}

/// The state `Keys.GetRejoinInfo` returned, decoded; its tree and signature
/// verify, and it is of the wanted group and not older than this device's own
/// copy. [`RejoinState::check`] goes on with the members.
pub struct RejoinState {
    info: VerifiableGroupInfo,
    tree: RatchetTreeIn,
    group: PublicGroup,
}

impl std::fmt::Debug for RejoinState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RejoinState")
            .field("epoch", &self.epoch())
            .finish_non_exhaustive()
    }
}

impl RejoinState {
    /// Reads `group_info` with `ratchet_tree`. Nothing is written to the store.
    pub fn read(
        group_info: &[u8],
        ratchet_tree: &[u8],
        known: &Known<'_>,
    ) -> Result<Self, RejoinProblem> {
        let Ok(MlsMessageBodyIn::GroupInfo(info)) =
            MlsMessageIn::tls_deserialize_exact(group_info).map(MlsMessageIn::extract)
        else {
            return Err(RejoinProblem::Malformed);
        };
        let tree = RatchetTreeIn::tls_deserialize_exact(ratchet_tree)
            .map_err(|_| RejoinProblem::Malformed)?;
        if info.group_id().as_slice() != known.group_id {
            return Err(RejoinProblem::OtherGroup);
        }
        let state = info.epoch().as_u64();
        let own = known.group.epoch().as_u64();
        if state < own {
            return Err(RejoinProblem::OldEpoch { state, known: own });
        }
        // Checks the tree, every leaf's own signature and the GroupInfo's
        // signature by a leaf of that tree, in memory only.
        let memory = OpenMlsRustCrypto::default();
        let (group, _) = PublicGroup::from_external(
            memory.crypto(),
            memory.storage(),
            tree.clone(),
            info.clone(),
            ProposalStore::new(),
        )
        .map_err(|e| RejoinProblem::Unverified(e.to_string()))?;
        Ok(Self { info, tree, group })
    }

    /// The state's epoch.
    pub fn epoch(&self) -> u64 {
        self.group.group_context().epoch().as_u64()
    }

    /// Every member's user with a device id, to look the identity keys up.
    pub fn users(&self) -> BTreeMap<UserId, DeviceId> {
        verify::users_in_welcome(self.group.members())
    }

    /// Whether the state is of the group this device knows, and every leaf's
    /// certificate verifies against its user's pinned identity key, the signer's
    /// among them (self-rejoin: Fresh group state for a returning device).
    pub fn check(
        &self,
        known: &Known<'_>,
        pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
        class: &dyn Fn(&UserId) -> AccountClass,
    ) -> Result<(), RejoinProblem> {
        let extensions = self.group.group_context().extensions();
        let own = known.group.extensions();
        let kind = mls_group::kind_of(extensions);
        if kind != mls_group::kind_of(own) {
            return Err(RejoinProblem::OtherRules("another kind of group"));
        }
        if extensions.external_senders() != own.external_senders() {
            return Err(RejoinProblem::OtherRules("another external sender"));
        }
        if kind == GroupKind::Dm {
            if mls_group::dm_users(extensions) != mls_group::dm_users(own) {
                return Err(RejoinProblem::OtherRules("other DM users"));
            }
            verify::check_dm_welcome(self.group.members(), extensions, known.user, pinned, class)?;
        } else {
            verify::check_welcome(self.group.members(), extensions, pinned, class)?;
        }
        Ok(())
    }

    /// Whether the group's rule lets this device put itself back, as far as a
    /// client can tell. The server and every member check the same.
    pub fn allows(
        &self,
        credential: &CredentialWithKey,
        pinned: Option<&[u8]>,
    ) -> Result<Rejoin, RejoinProblem> {
        let own = openmls::prelude::BasicCredential::try_from(credential.credential.clone())
            .ok()
            .and_then(|basic| DeviceCredential::parse(basic.identity()).ok())
            .ok_or(LeafProblem::NoCertificate)?;
        let has_leaf = self
            .group
            .members()
            .any(|member| member.signature_key.as_slice() == credential.signature_key.as_slice());
        let mut proposals = vec![ExternalProposal::ExternalInit];
        if has_leaf {
            proposals.push(ExternalProposal::Remove {
                device_id: own.device_id,
            });
        }
        let attempt = Attempt {
            proposals: &proposals,
            credential: &own,
            signature_key: credential.signature_key.as_slice(),
            lists_pause: true,
            is_service: false,
        };
        check(&self.group, &attempt, pinned).map_err(RejoinProblem::NotAllowed)
    }

    /// Builds the external commit that puts this device back, removing the leaf
    /// it still has, and writes the group it creates to `staged`, never to the
    /// group this device holds.
    pub fn commit(
        self,
        staged: &MlsProvider,
        signer: &impl Signer,
        credential: CredentialWithKey,
    ) -> Result<StagedOwnCommit, MlsError> {
        let epoch = self.epoch();
        let (_, bundle) = MlsGroup::external_commit_builder()
            .with_ratchet_tree(self.tree)
            .with_config(mls_group::join_config())
            .build_group(staged, self.info, credential)
            .map_err(|e| MlsError::new("preparing an external commit", e))?
            .leaf_node_parameters(
                LeafNodeParameters::builder()
                    .with_capabilities(mls_group::capabilities())
                    .build(),
            )
            .load_psks(staged.storage())
            .map_err(|e| MlsError::new("loading PSKs", e))?
            .use_ratchet_tree_extension(false)
            .create_group_info(true)
            .build(staged.rand(), staged.crypto(), signer, |_| true)
            .map_err(|e| MlsError::new("building an external commit", e))?
            .finalize(staged)
            .map_err(|e| MlsError::new("finalizing an external commit", e))?;
        let (commit, _, group_info) = bundle.into_messages();
        Ok(StagedOwnCommit {
            epoch,
            commit: mls_group::wire(&commit)?,
            welcome: None,
            group_info: group_info.as_ref().map(mls_group::wire).transpose()?,
        })
    }
}
