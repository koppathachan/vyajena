//! invite-proof: Every device checks the proof itself. The proof a lobby commit
//! or a newcomer carries, checked against this device's own copy of the lobby
//! and nothing else (change `invite-proof`).

use openmls::prelude::{Extensions, GroupContext, MlsGroup, StagedCommit};
use protocol::device_identity::DeviceCredential;
use protocol::group_membership::GroupKind;
use protocol::invite_proof::{
    INVITER_LIST_EXTENSION_TYPE, InviteProof, InvitedDevice, InviterList, LobbyState, ProofError,
    check_proof,
};

use super::group as mls_group;
use super::pause::leaf_credential;

/// The lobby as a proof is checked against it.
#[derive(Debug, Clone)]
pub struct Lobby {
    group_id: Vec<u8>,
    admins: Vec<String>,
    inviters: Option<InviterList>,
    members: Vec<DeviceCredential>,
    paused: Vec<DeviceCredential>,
}

impl Lobby {
    /// Reads the lobby at its current epoch; `None` for any other kind of group.
    pub fn of(group: &MlsGroup) -> Option<Self> {
        let extensions = group.extensions();
        if mls_group::kind_of(extensions) != GroupKind::System {
            return None;
        }
        Some(Self {
            group_id: group.group_id().as_slice().to_vec(),
            admins: mls_group::admin_set(extensions).unwrap_or_default(),
            inviters: inviter_list(extensions),
            members: group
                .members()
                .filter_map(|member| group.public_group().leaf(member.index))
                .filter_map(leaf_credential)
                .collect(),
            paused: mls_group::paused_set(extensions)
                .map(|set| {
                    set.devices()
                        .map(|entry| entry.credential.clone())
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// Checks `proof` for `newcomer`.
    pub fn check(
        &self,
        server_id: &str,
        proof: &InviteProof,
        newcomer: &DeviceCredential,
    ) -> Result<InvitedDevice, ProofError> {
        let state = LobbyState {
            server_id,
            group_id: &self.group_id,
            admins: &self.admins,
            inviters: self.inviters.as_ref(),
            members: &self.members,
            paused: &self.paused,
        };
        check_proof(&state, proof, newcomer)
    }

    /// The lobby without the devices of `user`: what it is once an admin replaced
    /// them.
    pub fn without(&self, user: &str) -> Self {
        let mut lobby = self.clone();
        lobby.members.retain(|device| device.user != user);
        lobby.paused.retain(|device| device.user != user);
        lobby
    }

    /// Whether `user` is a lobby admin.
    pub fn is_admin(&self, user: &str) -> bool {
        self.admins.iter().any(|admin| admin == user)
    }

    /// Whether a member device of `user`, a paused one included, is certified
    /// by `identity_key`.
    pub fn vouches(&self, user: &str, identity_key: &[u8]) -> bool {
        self.members
            .iter()
            .chain(&self.paused)
            .any(|device| device.user == user && device.verify(identity_key).is_ok())
    }

    /// The users with a device in the lobby, paused or not.
    pub fn users(&self) -> std::collections::BTreeSet<&str> {
        self.members
            .iter()
            .chain(&self.paused)
            .map(|device| device.user.as_str())
            .collect()
    }

    /// Whether any member may add an invited person.
    pub fn any_member_may_add(&self) -> bool {
        self.inviters.is_some()
    }
}

/// The inviter list a group context carries; an unreadable one names nobody.
pub fn inviter_list(extensions: &Extensions<GroupContext>) -> Option<InviterList> {
    extensions
        .unknown(INVITER_LIST_EXTENSION_TYPE)
        .map(|list| InviterList::parse(&list.0).unwrap_or_default())
}

/// A valid proof a commit carries, and whom it lets in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedProof {
    /// The proof.
    pub proof: InviteProof,
    /// The device it lets in.
    pub invited: InvitedDevice,
}

/// The valid proof in the authenticated data of a commit staged on `group`, for
/// a device it adds.
pub fn carried_by(
    group: &MlsGroup,
    staged: &StagedCommit,
    authenticated_data: &[u8],
    server_id: &str,
) -> Option<CarriedProof> {
    let proof = InviteProof::parse(authenticated_data).ok()?;
    let lobby = Lobby::of(group)?;
    let newcomer = staged
        .add_proposals()
        .filter_map(|add| leaf_credential(add.add_proposal().key_package().leaf_node()))
        .find(|device| device.device_id == proof.claim.fields().device_id)?;
    let invited = lobby
        .check(server_id, &proof, &newcomer)
        .inspect_err(|error| tracing::debug!(%error, "a commit carries an invalid invite proof"))
        .ok()?;
    Some(CarriedProof { proof, invited })
}
