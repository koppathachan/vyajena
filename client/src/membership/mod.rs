//! group-membership on the device: building the commits this device sends
//! (admin adds and removes, own-device adds and removes, automatic re-add,
//! the server's inactivity Removes, own-leaf rotation) and checking fetched
//! KeyPackages before adding them (client-core tasks 5.1 to 5.4, design D5).
//!
//! These are synchronous steps on an `MlsGroup`; the engine fetches what they
//! need, runs them inside a store transaction, sends the result and merges or
//! clears it when the server answers.

pub mod pause;

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    KeyPackage, KeyPackageIn, LeafNodeIndex, LeafNodeParameters, MlsGroup, Proposal,
    ProtocolVersion, Sender, SenderExtensionIndex,
};
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::signatures::Signer;

use crate::events::{DeviceId, UserId};
use crate::identity::VerifiedCertificate;
use crate::identity::certificate;
use crate::mls::group::{self as mls_group, wire};
use crate::mls::verify::{LeafClaim, LeafProblem, members};
use crate::mls::{MlsError, MlsProvider};
use crate::pb;
use protocol::invite_proof::InviteProof;

/// A commit this device staged (pending in OpenMLS until the server answers).
#[derive(Debug, Clone)]
pub struct StagedOwnCommit {
    /// The epoch it was created in.
    pub epoch: u64,
    /// The TLS-serialized commit (`PublicMessage`).
    pub commit: Vec<u8>,
    /// The TLS-serialized Welcome, when it adds devices.
    pub welcome: Option<Vec<u8>>,
    /// The TLS-serialized GroupInfo of the epoch it creates, when every leaf then
    /// lists `0xF0AA` (self-rejoin: Fresh group state for a returning device).
    pub group_info: Option<Vec<u8>>,
}

/// What to put in one commit.
#[derive(Debug, Default)]
pub struct CommitPlan {
    /// KeyPackages to add.
    pub adds: Vec<KeyPackage>,
    /// Leaves to remove by value.
    pub removes: Vec<LeafNodeIndex>,
    /// Give the commit an update path even without proposals that need one
    /// (own-leaf rotation).
    pub force_path: bool,
    /// admin-roles: Group admins change their group's admin set. The new
    /// group context extensions, as one GroupContextExtensions proposal.
    pub context: Option<openmls::prelude::Extensions<openmls::prelude::GroupContext>>,
    /// device-pause: what the commit changes in the paused list on purpose.
    pub paused: pause::PausePlan,
    /// invite-proof: the invite proof the commit carries as authenticated data.
    pub proof: Option<InviteProof>,
}

/// Stages a commit with `plan` plus every pending proposal (the server's
/// Removes; OpenMLS commits the proposal store by reference). The paused list
/// follows the devices that leave and come ([`pause::paused_after`]).
pub fn stage(
    group: &mut MlsGroup,
    provider: &MlsProvider,
    signer: &impl Signer,
    plan: CommitPlan,
) -> Result<StagedOwnCommit, MlsError> {
    if let Some(proof) = &plan.proof {
        group.set_aad(proof.to_bytes());
    }
    let staged = stage_plan(group, provider, signer, plan);
    // OpenMLS keeps the data after a failed commit, and the next message would
    // carry it.
    group.set_aad(Vec::new());
    staged
}

fn stage_plan(
    group: &mut MlsGroup,
    provider: &MlsProvider,
    signer: &impl Signer,
    plan: CommitPlan,
) -> Result<StagedOwnCommit, MlsError> {
    let epoch = group.epoch().as_u64();
    let context = match pause::paused_after(group, &plan)? {
        Some(paused) => {
            let extensions = plan.context.as_ref().unwrap_or(group.extensions());
            Some(mls_group::with_paused_set(extensions, &paused)?)
        }
        None => plan.context,
    };
    let adds_devices = !plan.adds.is_empty();
    let others_pause = others_pause_after(group, &plan.adds, &plan.removes, &plan.paused.pause);
    let mut builder = group.commit_builder();
    if let Some(extensions) = context {
        builder = builder
            .propose_group_context_extensions(extensions)
            .map_err(|e| MlsError::new("proposing the group context", e))?;
    }
    // message-padding: The own leaf lists the core's current capabilities.
    if plan.force_path {
        builder = builder.leaf_node_parameters(
            LeafNodeParameters::builder()
                .with_capabilities(mls_group::capabilities())
                .build(),
        );
    }
    let bundle = builder
        .propose_adds(plan.adds)
        .propose_removals(plan.removes.into_iter().chain(plan.paused.pause))
        .force_self_update(plan.force_path)
        .consume_proposal_store(true)
        .load_psks(provider.storage())
        .map_err(|e| MlsError::new("loading PSKs", e))?
        // A Welcome needs the tree; a returning device gets the server's copy.
        .use_ratchet_tree_extension(adds_devices)
        .create_group_info(true)
        .build(provider.rand(), provider.crypto(), signer, |_| true)
        .map_err(|e| MlsError::new("building a commit", e))?
        .stage_commit(provider)
        .map_err(|e| MlsError::new("staging a commit", e))?;
    let own_pauses = group
        .pending_commit()
        .and_then(|staged| staged.update_path_leaf_node())
        .or_else(|| group.own_leaf_node())
        .is_some_and(mls_group::leaf_pauses);
    let (commit, welcome, group_info) = bundle.into_messages();
    Ok(StagedOwnCommit {
        epoch,
        commit: wire(&commit)?,
        welcome: welcome.as_ref().map(wire).transpose()?,
        group_info: group_info
            .filter(|_| own_pauses && others_pause)
            .as_ref()
            .map(wire)
            .transpose()?,
    })
}

/// Whether every leaf but this device's own lists `0xF0AA` once a commit with
/// these Adds and Removes, and every pending Remove, is applied.
fn others_pause_after(
    group: &MlsGroup,
    adds: &[KeyPackage],
    removes: &[LeafNodeIndex],
    pauses: &[LeafNodeIndex],
) -> bool {
    let by_server = pending_removals(group);
    let own = group.own_leaf_index();
    let stays = |leaf: &LeafNodeIndex| {
        *leaf != own
            && !removes.contains(leaf)
            && !pauses.contains(leaf)
            && !by_server.contains(leaf)
    };
    group
        .members()
        .filter(|member| stays(&member.index))
        .all(|member| {
            group
                .public_group()
                .leaf(member.index)
                .is_some_and(mls_group::leaf_pauses)
        })
        && adds
            .iter()
            .all(|added| mls_group::leaf_pauses(added.leaf_node()))
}

/// A KeyPackage the server handed out, checked before it is added
/// (key-directory: Clients verify the identity chain; group-membership:
/// Device-level membership): its certificate verifies against the user's
/// identity key and names `user`, the KeyPackage parses and validates, and
/// its leaf carries exactly that certificate and its MLS key.
pub fn check_fetched(
    provider: &MlsProvider,
    identity_key: &[u8],
    user: &UserId,
    entry: &pb::DeviceKeyPackage,
) -> Result<(KeyPackage, VerifiedCertificate), LeafProblem> {
    let signed = entry
        .certificate
        .as_ref()
        .ok_or(LeafProblem::NoCertificate)?;
    let verified = certificate::verify(signed, identity_key).map_err(|e| match e {
        certificate::CertificateProblem::Forged => LeafProblem::Unverified(user.to_string()),
        other => other.into(),
    })?;
    if verified.user != *user {
        return Err(LeafProblem::Unverified(user.to_string()));
    }
    let key_package = KeyPackageIn::tls_deserialize_exact(entry.key_package.as_slice())
        .map_err(|_| LeafProblem::Structure("a fetched KeyPackage does not parse"))?
        .validate(provider.crypto(), ProtocolVersion::Mls10)
        .map_err(|_| LeafProblem::Structure("a fetched KeyPackage is invalid"))?;
    let leaf = key_package.leaf_node();
    let claim = LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice())?;
    if claim.certificate != *signed {
        return Err(LeafProblem::LeafChanged);
    }
    if claim.signature_key != verified.mls_signature_public_key {
        return Err(LeafProblem::WrongKey);
    }
    Ok((key_package, verified))
}

/// The leaves of `user`'s devices in the group.
pub fn leaves_of_user(group: &MlsGroup, user: &UserId) -> Vec<(LeafNodeIndex, DeviceId)> {
    members(group)
        .into_iter()
        .filter(|(_, claim)| claim.user() == user)
        .map(|(leaf, claim)| (LeafNodeIndex::new(leaf), claim.claimed.device_id))
        .collect()
}

/// Leaves of `user` whose certificate no longer verifies against
/// `identity_key` — the stale old leaves a re-key left behind (reinvite-user:
/// Re-key evicts the user's old group leaves). After a re-invite re-keys a
/// present user, the server revokes their old devices but those leaves still
/// sit in the tree, signed by the user's *old* identity key; once the admin
/// has pinned the new key they no longer verify, which is exactly how the
/// admin recognises them. Leaves already pending removal are excluded. Pass
/// the user's current (new) pinned identity key.
pub fn stale_leaves(group: &MlsGroup, user: &UserId, identity_key: &[u8]) -> Vec<LeafNodeIndex> {
    let pending = pending_removals(group);
    members(group)
        .into_iter()
        .filter(|(_, claim)| claim.user() == user)
        .filter(|(_, claim)| certificate::verify(&claim.certificate, identity_key).is_err())
        .map(|(leaf, _)| LeafNodeIndex::new(leaf))
        .filter(|leaf| !pending.contains(leaf))
        .collect()
}

/// The encryption key of `device`'s current leaf, if it is a member: a
/// re-add replaces it, so a device that sees a different key than when it
/// got the rejoin notice knows someone else re-added it (group-membership:
/// Automatic re-add, "Two devices race to re-add").
pub fn leaf_fingerprint(group: &MlsGroup, device: &DeviceId) -> Option<(LeafNodeIndex, Vec<u8>)> {
    group.members().find_map(|m| {
        let claim = LeafClaim::read(&m.credential, m.signature_key.as_slice()).ok()?;
        (claim.claimed.device_id == *device).then(|| (m.index, m.encryption_key.clone()))
    })
}

/// Leaves the pending proposals remove.
pub fn pending_removals(group: &MlsGroup) -> Vec<LeafNodeIndex> {
    group
        .pending_proposals()
        .filter_map(|queued| match queued.proposal() {
            Proposal::Remove(remove) => Some(remove.removed()),
            _ => None,
        })
        .collect()
}

/// group-membership: Liveness never ends a membership. The leaves the server's
/// pending Remove proposals target in `group` (external sender `server`). With
/// inactivity issuing no proposal, every such Remove is of a revoked or re-keyed
/// leaf and any member commits it; the caller uses this only to spare its own
/// leaf, so a server cannot trick a device into evicting itself.
pub fn server_removed_leaves(group: &MlsGroup, server: Option<u32>) -> Vec<LeafNodeIndex> {
    group
        .pending_proposals()
        .filter(|queued| {
            matches!(queued.sender(), Sender::External(index)
                if server.is_some_and(|server| *index == SenderExtensionIndex::new(server)))
        })
        .filter_map(|queued| match queued.proposal() {
            Proposal::Remove(remove) => Some(remove.removed()),
            _ => None,
        })
        .collect()
}

/// Whether the server (external sender `server`) has pending Remove proposals.
pub fn has_pending_server_removes(group: &MlsGroup, server: Option<u32>) -> bool {
    group.pending_proposals().any(|queued| {
        matches!(queued.proposal(), Proposal::Remove(_))
            && matches!(queued.sender(), Sender::External(index)
                if server.is_some_and(|server| *index == SenderExtensionIndex::new(server)))
    })
}

/// The encoded `COMMIT` envelope for `staged`, its Welcome (if any) in a
/// bundle for `recipients`. `ClientError::TooLarge` if the envelope, Welcome
/// included, is over the handshake cap (wire-transport: Size limits; the
/// client refuses to send it).
pub fn commit_envelope(
    msg_id: [u8; 16],
    group_id: &[u8],
    staged: StagedOwnCommit,
    recipients: Vec<pb::DeviceRef>,
) -> Result<Vec<u8>, crate::ClientError> {
    use prost::Message as _;
    let envelope = pb::Envelope {
        msg_id: msg_id.to_vec(),
        group_id: group_id.to_vec(),
        epoch: staged.epoch,
        kind: pb::envelope::Kind::Commit as i32,
        ciphertext: staged.commit,
        welcome: staged.welcome.map(|welcome| pb::WelcomeBundle {
            welcome,
            recipients,
        }),
        group_info: staged.group_info.unwrap_or_default(),
        ..Default::default()
    };
    let encoded = envelope.encode_to_vec();
    if encoded.len() > protocol::wire_transport::MAX_HANDSHAKE_ENVELOPE_BYTES {
        return Err(crate::ClientError::TooLarge);
    }
    Ok(encoded)
}

/// The `DeviceRef` of a device.
pub fn device_ref(user: &UserId, device: &DeviceId) -> pb::DeviceRef {
    pb::DeviceRef {
        user_id: Some(user.to_pb()),
        device_id: device.to_vec(),
    }
}

/// group-roster: Pseudonymous member reference (change `roster-of-record`). The
/// `MemberRefProof` a device presents for `group_id`: the per-group `member_ref`
/// (derived with `protocol::group_roster::member_ref` from the user identity
/// secret, design D2) signed under the device auth key, which the server checks
/// against the device's pinned certificate.
pub fn member_ref_proof(
    device_auth: &ed25519_dalek::SigningKey,
    member_ref: &[u8],
    group_id: &[u8],
) -> pb::MemberRefProof {
    pb::MemberRefProof {
        member_ref: member_ref.to_vec(),
        group_id: group_id.to_vec(),
        signature: protocol::group_roster::sign_member_ref_proof(device_auth, member_ref, group_id)
            .to_vec(),
    }
}
