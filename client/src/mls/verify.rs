//! The checks OpenMLS does not do (invariant: OpenMLS skips credential
//! checks), run on every Welcome and every commit before it is merged
//! (group-membership: Device-level membership; Commit authority;
//! key-directory: Clients verify the identity chain; client-core design D5).
//!
//! - Every new or changed leaf carries a device certificate that verifies
//!   against its user's pinned identity key, names a user of this server, and
//!   whose MLS key equals the leaf's signature key.
//! - A member's own leaf never changes its certificate or key.
//! - The commit passes `protocol::invite_proof::check_lobby_commit_authority`.
//!
//! The checks are pure: the engine first collects the users whose identity
//! keys are needed ([`users_in_commit`], [`users_in_welcome`]), pins them
//! (fetching a key seen for the first time), then calls [`review_commit`] or
//! [`check_welcome`] with a lookup of the pinned keys.

use std::collections::BTreeMap;

use openmls::prelude::{
    Credential, LeafNodeIndex, MlsGroup, Proposal, ProposalType, Sender, SenderExtensionIndex,
    StagedCommit,
};
use protocol::device_pause::PausedChangeError;
use protocol::group_membership::{
    Committer, ProposalKind, ProposalSender, check_dm_commit_authority,
};
use protocol::hidden_game_groups::{Parent, check_game_group_commit_authority};
use protocol::invite_proof::{InvitedDevice, check_lobby_commit_authority};
use protocol::self_rejoin::RejoinError;
use protocol::service_accounts::AccountClass;

use super::pause::{Removal, check_paused_list};
use crate::events::{DeviceId, UserId};
use crate::identity::certificate::{self, CertificateProblem, VerifiedCertificate};
use crate::pb;

/// Why a commit or Welcome was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LeafProblem {
    /// A leaf carries no readable device certificate.
    #[error("a leaf carries no device certificate")]
    NoCertificate,
    /// A leaf's certificate is malformed.
    #[error("a leaf's certificate is malformed: {0}")]
    Malformed(&'static str),
    /// No identity key is pinned for the user a leaf claims.
    #[error("no identity key is pinned for {0}")]
    NotPinned(String),
    /// A leaf's certificate does not verify against its user's pinned key.
    #[error("a certificate for {0} does not verify against the pinned identity key")]
    Unverified(String),
    /// A valid certificate on a different signature key.
    #[error("a certificate's MLS key differs from the leaf's signature key")]
    WrongKey,
    /// A member's leaf changed its certificate or key.
    #[error("a member's leaf changed its certificate or key")]
    LeafChanged,
    /// The commit breaks commit authority.
    #[error("the commit breaks commit authority: {0}")]
    Authority(String),
    /// The commit changes the paused list in a way it may not (device-pause:
    /// Paused list in the group context).
    #[error("the commit breaks the paused list rule: {0}")]
    PausedList(#[from] PausedChangeError),
    /// An external commit its device may not make (self-rejoin: Who may rejoin).
    #[error("the external commit is not allowed: {0}")]
    Rejoin(#[from] RejoinError),
    /// The group context does not name the admin or does not list the server.
    #[error("the group context is not this server's group: {0}")]
    Context(&'static str),
    /// Something the checks rely on is missing.
    #[error("unexpected commit structure: {0}")]
    Structure(&'static str),
}

impl From<CertificateProblem> for LeafProblem {
    fn from(problem: CertificateProblem) -> Self {
        match problem {
            CertificateProblem::Malformed(why) => LeafProblem::Malformed(why),
            CertificateProblem::Forged => LeafProblem::Unverified(String::new()),
        }
    }
}

/// A leaf as the checks see it.
#[derive(Debug, Clone)]
pub struct LeafClaim {
    /// The signed certificate in its credential.
    pub certificate: pb::SignedDeviceCertificate,
    /// The certificate decoded without checking (to find the user).
    pub claimed: VerifiedCertificate,
    /// The leaf's signature key.
    pub signature_key: Vec<u8>,
}

impl LeafClaim {
    /// Reads a leaf's credential and key.
    pub fn read(credential: &Credential, signature_key: &[u8]) -> Result<Self, LeafProblem> {
        let certificate =
            certificate::from_credential(credential).ok_or(LeafProblem::NoCertificate)?;
        let claimed = certificate::decode(&certificate)?;
        Ok(Self {
            certificate,
            claimed,
            signature_key: signature_key.to_vec(),
        })
    }

    /// The user the leaf claims.
    pub fn user(&self) -> &UserId {
        &self.claimed.user
    }

    /// Checks the leaf: its certificate verifies against the user's pinned
    /// key, and certifies the leaf's key. The user may be a `@peer` user of
    /// another server (server-federation: TOFU) — its pinned key is what the
    /// client learned on first sight; a user the client has pinned no key for
    /// is `NotPinned`.
    pub fn verify(
        &self,
        pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
    ) -> Result<VerifiedCertificate, LeafProblem> {
        let user = self.user();
        let key = pinned(user).ok_or_else(|| LeafProblem::NotPinned(user.to_string()))?;
        let verified = certificate::verify(&self.certificate, &key).map_err(|e| match e {
            CertificateProblem::Forged => LeafProblem::Unverified(user.to_string()),
            other => other.into(),
        })?;
        if verified.mls_signature_public_key != self.signature_key {
            return Err(LeafProblem::WrongKey);
        }
        Ok(verified)
    }

    fn same_leaf(&self, other: &LeafClaim) -> bool {
        self.certificate == other.certificate && self.signature_key == other.signature_key
    }
}

/// The member at `leaf`, read.
pub fn member_claim(group: &MlsGroup, leaf: LeafNodeIndex) -> Result<LeafClaim, LeafProblem> {
    let member = group
        .member_at(leaf)
        .ok_or(LeafProblem::Structure("no member at a referenced leaf"))?;
    LeafClaim::read(&member.credential, member.signature_key.as_slice())
}

/// The device id at each leaf of the group.
pub fn members(group: &MlsGroup) -> Vec<(u32, LeafClaim)> {
    group
        .members()
        .filter_map(|m| {
            LeafClaim::read(&m.credential, m.signature_key.as_slice())
                .ok()
                .map(|claim| (m.index.u32(), claim))
        })
        .collect()
}

/// The leaf of `device_id`, if it is a member.
pub fn leaf_of(group: &MlsGroup, device_id: &DeviceId) -> Option<u32> {
    members(group)
        .into_iter()
        .find(|(_, claim)| claim.claimed.device_id == *device_id)
        .map(|(leaf, _)| leaf)
}

/// The users whose identity keys the review of `staged` needs, with a device
/// id each (to fetch the key with): the users of added leaves.
pub fn users_in_commit(staged: &StagedCommit) -> BTreeMap<UserId, DeviceId> {
    let mut users = BTreeMap::new();
    for add in staged.add_proposals() {
        let leaf = add.add_proposal().key_package().leaf_node();
        if let Ok(claim) = LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice()) {
            users
                .entry(claim.claimed.user.clone())
                .or_insert(claim.claimed.device_id);
        }
    }
    users
}

/// The users whose identity keys a Welcome's check needs: every member's.
pub fn users_in_welcome(
    members: impl Iterator<Item = openmls::prelude::Member>,
) -> BTreeMap<UserId, DeviceId> {
    let mut users = BTreeMap::new();
    for member in members {
        if let Ok(claim) = LeafClaim::read(&member.credential, member.signature_key.as_slice()) {
            users
                .entry(claim.claimed.user.clone())
                .or_insert(claim.claimed.device_id);
        }
    }
    users
}

/// What an accepted commit changes, for events and bookkeeping.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitReview {
    /// Devices added, with their users.
    pub added: Vec<(UserId, DeviceId)>,
    /// Devices removed, with their users.
    pub removed: Vec<(UserId, DeviceId)>,
    /// Devices removed by the server's inactivity Removes (a subset of
    /// `removed`).
    pub server_removed: Vec<DeviceId>,
    /// Devices the commit pauses (a subset of `removed`): they stay members
    /// (device-pause: A paused device stays a member).
    pub paused: Vec<DeviceId>,
    /// Devices whose paused entry the commit turns back into a leaf (a subset of
    /// `added`): they were members all along.
    pub returned: Vec<DeviceId>,
    /// Whether this device is removed.
    pub self_removed: bool,
}

impl CommitReview {
    /// The users of the devices the commit takes out of the group: not those it
    /// pauses, nor one that replaced its own old leaf.
    pub fn evicted_users(&self) -> Vec<UserId> {
        let stayed = self.stayed();
        self.removed
            .iter()
            .filter(|(_, device)| !stayed.contains(device))
            .map(|(user, _)| user.clone())
            .collect()
    }

    /// The devices in `added` or `removed` that were members before and still
    /// are: paused, returned, or with a fresh leaf in place of the old one.
    pub fn stayed(&self) -> Vec<DeviceId> {
        let replaced = self
            .removed
            .iter()
            .filter(|removed| self.added.contains(removed))
            .map(|(_, device)| *device);
        self.paused
            .iter()
            .chain(&self.returned)
            .copied()
            .chain(replaced)
            .collect()
    }
}

/// What this device's own staged commit changes, before it is merged. Its
/// leaves were checked when the commit was built, so nothing is verified.
pub fn own_commit_changes(
    group: &MlsGroup,
    staged: &StagedCommit,
    server: Option<u32>,
) -> CommitReview {
    let mut review = CommitReview::default();
    for queued in staged.queued_proposals() {
        let from_server = matches!(queued.sender(), Sender::External(index)
            if server.is_some_and(|server| *index == SenderExtensionIndex::new(server)));
        match queued.proposal() {
            Proposal::Add(add) => {
                let leaf = add.key_package().leaf_node();
                if let Ok(claim) =
                    LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice())
                {
                    review
                        .added
                        .push((claim.claimed.user, claim.claimed.device_id));
                }
            }
            Proposal::Remove(remove) => {
                if let Ok(claim) = member_claim(group, remove.removed()) {
                    if from_server {
                        review.server_removed.push(claim.claimed.device_id);
                    }
                    review
                        .removed
                        .push((claim.claimed.user, claim.claimed.device_id));
                }
            }
            _ => {}
        }
    }
    review.paused = newly_paused(group, staged, &review.removed);
    review.returned = returning(group, &review.added);
    review.self_removed = staged.self_removed();
    review
}

/// The devices among `added` that are paused in `group`.
pub(super) fn returning(group: &MlsGroup, added: &[(UserId, DeviceId)]) -> Vec<DeviceId> {
    let Ok(paused) = super::group::paused_set(group.extensions()) else {
        return Vec::new();
    };
    added
        .iter()
        .map(|(_, device)| *device)
        .filter(|device| paused.get(device).is_some() && leaf_of(group, device).is_none())
        .collect()
}

/// The devices among `removed` that `staged` records as paused.
fn newly_paused(
    group: &MlsGroup,
    staged: &StagedCommit,
    removed: &[(UserId, DeviceId)],
) -> Vec<DeviceId> {
    let before = super::group::paused_set(group.extensions());
    let after = super::group::paused_set(staged.group_context().extensions());
    let (Ok(before), Ok(after)) = (before, after) else {
        return Vec::new();
    };
    removed
        .iter()
        .map(|(_, device)| *device)
        .filter(|device| after.get(device).is_some() && before.get(device).is_none())
        .collect()
}

/// What the review of a commit in a hidden game group reads about its chat
/// (hidden-game-groups: Hidden game group commit authority follows its parent).
pub struct HiddenParent<'a> {
    /// The chat's rule: a DM's two users, or an admin-governed chat.
    pub parent: Parent<'a>,
    /// The chat's current admin set (empty for a DM).
    pub parent_admins: &'a [String],
    /// Whether a user is a member of the chat.
    pub is_parent_member: &'a (dyn Fn(&str) -> bool + Sync),
    /// The referee this device's server offers, if it may be one.
    pub referee: Option<&'a str>,
    /// Whether a user's pinned `Profile` has games off.
    pub games_off: &'a (dyn Fn(&str) -> bool + Sync),
}

/// What a commit's authority rests on beside the group's own state.
#[derive(Clone, Copy)]
pub enum CommitRule<'a> {
    /// Nothing else.
    Group,
    /// The chat of a linked hidden game group.
    Hidden(&'a HiddenParent<'a>),
    /// The device a valid invite proof in a lobby commit lets in (invite-proof:
    /// Every device checks the proof itself).
    Invited(&'a InvitedDevice),
}

/// Owned form of a proposal for the rule.
enum Kind {
    Add(String),
    Update,
    Remove(String, LeafNodeIndex),
    Pause,
    PausedList,
    Other(u16),
}

/// Reviews a commit another member sent, before it is merged: certificates
/// and keys of new and changed leaves, then commit authority.
///
/// `committer` is the sender leaf, `server` the server's position in the external
/// senders, `pinned` the pinned identity keys, `class` the pinned account
/// classes, and `rule` what decides beside the group itself.
pub fn review_commit(
    group: &MlsGroup,
    staged: &StagedCommit,
    committer: LeafNodeIndex,
    server: Option<u32>,
    pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
    class: &dyn Fn(&UserId) -> AccountClass,
    rule: CommitRule<'_>,
) -> Result<CommitReview, LeafProblem> {
    let (hidden, invited) = match rule {
        CommitRule::Group => (None, None),
        CommitRule::Hidden(parent) => (Some(parent), None),
        CommitRule::Invited(device) => (None, Some(device)),
    };
    let has_game_marker = super::group::is_game(group.extensions());
    let committer_claim = member_claim(group, committer)?;
    let committer_user = committer_claim.user().to_string();
    // direct-messages: a DM names its two users instead of an admin.
    let dm = super::group::dm_users(group.extensions());
    // admin-roles: Group admin set lives in the group context.
    let admins = match (&dm, super::group::admin_set(group.extensions())) {
        (Some(_), None) => Vec::new(),
        (None, Some(admins)) => admins,
        _ => return Err(LeafProblem::Context("neither an admin set nor a DM pair")),
    };
    if dm.is_none() && super::group::admin_set(staged.group_context().extensions()).is_none() {
        return Err(LeafProblem::Context("the commit drops the admin set"));
    }

    // The committer's new path leaf keeps its certificate and key.
    if let Some(leaf) = staged.update_path_leaf_node() {
        let claim = LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice())?;
        if !claim.same_leaf(&committer_claim) {
            return Err(LeafProblem::LeafChanged);
        }
    }

    let mut review = CommitReview::default();
    let mut proposals: Vec<(ProposalSender, Kind)> = Vec::new();
    for queued in staged.queued_proposals() {
        let sender = match queued.sender() {
            Sender::Member(leaf) => ProposalSender::Member {
                leaf_index: leaf.u32(),
            },
            Sender::External(index)
                if server.is_some_and(|server| *index == SenderExtensionIndex::new(server)) =>
            {
                ProposalSender::Server
            }
            _ => ProposalSender::Other,
        };
        let kind = match queued.proposal() {
            Proposal::Add(add) => {
                let leaf = add.key_package().leaf_node();
                let claim = LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice())?;
                let verified = claim.verify(pinned)?;
                // service-accounts: Clients add the referee only to game groups.
                if !crate::engine::step::hidden::add_allowed(class(&verified.user), has_game_marker)
                {
                    return Err(LeafProblem::Authority(
                        "a service device added outside a game group".into(),
                    ));
                }
                review
                    .added
                    .push((verified.user.clone(), verified.device_id));
                Kind::Add(verified.user.to_string())
            }
            Proposal::Remove(remove) => {
                let claim = member_claim(group, remove.removed())?;
                if matches!(sender, ProposalSender::Server) {
                    review.server_removed.push(claim.claimed.device_id);
                }
                review
                    .removed
                    .push((claim.user().clone(), claim.claimed.device_id));
                Kind::Remove(claim.user().to_string(), remove.removed())
            }
            Proposal::SelfRemove => {
                let ProposalSender::Member { leaf_index } = sender else {
                    return Err(LeafProblem::Structure("SelfRemove from a non-member"));
                };
                let claim = member_claim(group, LeafNodeIndex::new(leaf_index))?;
                review
                    .removed
                    .push((claim.user().clone(), claim.claimed.device_id));
                Kind::Remove(claim.user().to_string(), LeafNodeIndex::new(leaf_index))
            }
            Proposal::Update(update) => {
                let ProposalSender::Member { leaf_index } = sender else {
                    return Err(LeafProblem::Structure("Update from a non-member"));
                };
                let old = member_claim(group, LeafNodeIndex::new(leaf_index))?;
                let leaf = update.leaf_node();
                let new = LeafClaim::read(leaf.credential(), leaf.signature_key().as_slice())?;
                if !new.same_leaf(&old) {
                    return Err(LeafProblem::LeafChanged);
                }
                Kind::Update
            }
            other => Kind::Other(u16::from(other.proposal_type())),
        };
        proposals.push((sender, kind));
    }

    let rule = Committer {
        user: &committer_user,
        is_admin: match hidden {
            Some(hidden) => hidden.parent_admins.contains(&committer_user),
            None => dm.is_none() && admins.contains(&committer_user),
        },
        leaf_index: committer.u32(),
    };
    let is_dm = match hidden {
        Some(hidden) => matches!(hidden.parent, Parent::Dm { .. }),
        None => dm.is_some(),
    };
    let mut removals = Vec::new();
    for (sender, kind) in &proposals {
        if let Kind::Remove(_, leaf) = kind {
            removals.push(Removal {
                leaf: *leaf,
                is_service: class(member_claim(group, *leaf)?.user()).is_service(),
                by_server: matches!(sender, ProposalSender::Server),
            });
        }
    }
    let pause = check_paused_list(group, staged, &rule, is_dm, &removals)?;
    for (_, kind) in &mut proposals {
        match kind {
            Kind::Remove(_, leaf) => {
                let device = member_claim(group, *leaf)?.claimed.device_id;
                if pause.paused.contains(&device) {
                    *kind = Kind::Pause;
                }
            }
            Kind::Other(kind_code)
                if *kind_code == u16::from(ProposalType::GroupContextExtensions)
                    && pause.only_the_list =>
            {
                *kind = Kind::PausedList;
            }
            _ => {}
        }
    }

    let rule_proposals: Vec<protocol::group_membership::Proposal<'_>> = proposals
        .iter()
        .map(|(sender, kind)| protocol::group_membership::Proposal {
            sender: *sender,
            kind: match kind {
                Kind::Add(user) => ProposalKind::Add { target_user: user },
                Kind::Update => ProposalKind::Update,
                Kind::Remove(user, _) => ProposalKind::Remove { target_user: user },
                Kind::Pause => ProposalKind::Pause,
                Kind::PausedList => ProposalKind::PausedList,
                Kind::Other(proposal_type) => ProposalKind::Other {
                    proposal_type: *proposal_type,
                },
            },
        })
        .collect();
    match (hidden, &dm) {
        (Some(hidden), _) => check_game_group_commit_authority(
            &rule,
            hidden.parent,
            hidden.referee,
            hidden.is_parent_member,
            &rule_proposals,
        )
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let member_removes =
                proposals
                    .iter()
                    .filter_map(|(sender, kind)| match (sender, kind) {
                        (ProposalSender::Member { .. }, Kind::Remove(user, _)) => {
                            Some(user.as_str())
                        }
                        _ => None,
                    });
            if !is_dm
                || crate::engine::step::hidden::dm_removes_allowed(
                    &committer_user,
                    member_removes,
                    hidden.games_off,
                )
            {
                Ok(())
            } else {
                Err("a Remove of the other DM user, whose games are on".to_owned())
            }
        }),
        (None, None) => {
            check_lobby_commit_authority(&rule, &rule_proposals, invited).map_err(|e| e.to_string())
        }
        (None, Some(users)) => {
            check_dm_commit_authority(&rule, (&users.0, &users.1), &rule_proposals)
                .map_err(|e| e.to_string())
        }
    }
    .map_err(LeafProblem::Authority)?;
    review.paused = pause.paused;
    review.returned = returning(group, &review.added);
    review.self_removed = staged.self_removed();
    Ok(review)
}

/// Whether `committer` is a device of an admin in the group context's `0xF0A1`
/// set.
pub fn committed_by_admin(group: &MlsGroup, committer: LeafNodeIndex) -> bool {
    member_claim(group, committer)
        .is_ok_and(|claim| super::group::is_admin_of(group.extensions(), &claim.user().to_string()))
}

/// key-directory: Clients verify the identity chain. When [`review_commit`]
/// refused a commit because a certificate does not verify against its user's
/// pinned key, the user whose identity key the device may look up again: only
/// for a commit from the admin (a reset user being re-added). The commit is
/// then accepted only if the server returns a new key that makes the review pass.
/// From any other member, `None`: the commit stays refused.
pub fn key_lookup_allowed(
    group: &MlsGroup,
    committer: LeafNodeIndex,
    problem: &LeafProblem,
) -> Option<UserId> {
    let LeafProblem::Unverified(user) = problem else {
        return None;
    };
    if !committed_by_admin(group, committer) {
        return None;
    }
    UserId::parse(user)
}

/// key-directory: Clients verify the identity chain. When [`check_welcome`]
/// refused a Welcome because a member's certificate does not verify against
/// its user's pinned key, the user whose identity key the device looks up
/// again, whoever signed the Welcome. The Welcome is then joined only if the
/// Server returns a new key that makes the check pass.
pub fn welcome_key_lookup(problem: &LeafProblem) -> Option<UserId> {
    let LeafProblem::Unverified(user) = problem else {
        return None;
    };
    UserId::parse(user)
}

/// Checks a DM Welcome's group before joining it (direct-messages: DM
/// members): no admin extension, the DM extension names `own_user` and one
/// other user, and every member's leaf belongs to one of the two and verifies.
/// Returns the other user.
///
/// Like [`check_welcome`], it does NOT require the external sender to be this
/// device's own server: a cross-server DM is ordered by its home (the
/// initiator's server), so the `@peer` side verifies against the home's
/// external sender, never its own. The DM extension and the two verified
/// leaves bind the group to exactly the two users, so the home identity need
/// not match this device's server (server-federation, 2026-12-14 owner
/// decision).
pub fn check_dm_welcome(
    members: impl Iterator<Item = openmls::prelude::Member>,
    context_extensions: &openmls::prelude::Extensions<openmls::prelude::GroupContext>,
    own_user: &UserId,
    pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
    class: &dyn Fn(&UserId) -> AccountClass,
) -> Result<UserId, LeafProblem> {
    if context_extensions
        .unknown(protocol::group_membership::ADMIN_EXTENSION_TYPE)
        .is_some()
    {
        return Err(LeafProblem::Context("a DM with an admin"));
    }
    let (a, b) = super::group::dm_users(context_extensions)
        .ok_or(LeafProblem::Context("no DM extension"))?;
    let own = own_user.to_string();
    let peer = match (a == own, b == own) {
        (true, false) => b,
        (false, true) => a,
        _ => return Err(LeafProblem::Context("a DM that does not name this user")),
    };
    let peer = UserId::parse(&peer).ok_or(LeafProblem::Context("a DM peer without a server id"))?;
    // direct-messages: No DM with a service account.
    if class(&peer).is_service() {
        return Err(LeafProblem::Context("a DM with a service account"));
    }
    for member in members {
        let claim = LeafClaim::read(&member.credential, member.signature_key.as_slice())?;
        if *claim.user() != peer && claim.user() != own_user {
            return Err(LeafProblem::Context("a DM leaf of a third user"));
        }
        claim.verify(pinned)?;
    }
    Ok(peer)
}

/// Checks a Welcome's group before joining it: every member's leaf and the admin
/// extension.
///
/// It does NOT require the external sender to be this device's own server. A
/// shared group is ordered by its home server, so a `@peer` member's device
/// verifies against its own server's key and would never match the home server's
/// external sender. The external sender lives in the group's authenticated
/// context, which only an admin can set or change (`check_commit_authority`:
/// a `GroupContextExtensions` proposal is admin-only), and every member leaf —
/// including the admin's — is verified against its pinned identity below. So the
/// external sender is trusted transitively through the pinned admin (owner
/// decision 2026-12-14: trust the admin-authored external sender over binding it
/// to this device's own server).
pub fn check_welcome(
    members: impl Iterator<Item = openmls::prelude::Member>,
    context_extensions: &openmls::prelude::Extensions<openmls::prelude::GroupContext>,
    pinned: &dyn Fn(&UserId) -> Option<Vec<u8>>,
    class: &dyn Fn(&UserId) -> AccountClass,
) -> Result<(), LeafProblem> {
    if super::group::admin_set(context_extensions).is_none() {
        return Err(LeafProblem::Context("no admin extension"));
    }
    let has_game_marker = super::group::is_game(context_extensions);
    for member in members {
        let verified =
            LeafClaim::read(&member.credential, member.signature_key.as_slice())?.verify(pinned)?;
        // service-accounts: Clients add the referee only to game groups.
        if !crate::engine::step::hidden::add_allowed(class(&verified.user), has_game_marker) {
            return Err(LeafProblem::Context(
                "a service device outside a game group",
            ));
        }
    }
    Ok(())
}
