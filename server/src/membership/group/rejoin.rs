//! self-rejoin: Who may rejoin; Fresh group state for a returning device
//! (change `quiet-devices-self-rejoin`). OpenMLS checks no permission on an
//! external commit, so [`GroupState::check_rejoin`] is the server's only barrier.
//! It judges the commit itself and `Keys.GetRejoinInfo` alike, so a device whose
//! commit would be refused is never given the group's state.

use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    LeafNode, MlsMessageBodyIn, MlsMessageIn, OpenMlsSignaturePublicKey, Proposal, RatchetTreeIn,
    StagedCommit, Verifiable as _,
};
use protocol::device_identity::{DeviceCredential, DeviceId};
use protocol::group_membership::{is_group_admin, parse_admin_set};
use protocol::self_rejoin::{
    ExternalCommit, ExternalProposal, Rejoin, RejoinError, RejoinFacts, RejoinGroup,
    check_external_commit,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::pause::{leaf_credential, leaf_pause_capable, paused_data};
use super::{
    AcceptedCommit, CommitContext, GroupKind, GroupState, HandshakeRejection, MemberDevice,
    leaf_admin_set_capable, leaf_is_device, malformed, parse_exact, policy, row,
};
use crate::auth::Caller;
use crate::membership::{paused, readd};
use crate::store::{StoreError, records};

/// What the server knows about a returning device. Every fact is stated, so none
/// can pass as unknown.
struct ServerFacts {
    authenticated: DeviceId,
    revoked: bool,
    past_limit: bool,
    in_parent: bool,
}

impl From<ServerFacts> for RejoinFacts {
    fn from(facts: ServerFacts) -> Self {
        Self {
            authenticated: Some(facts.authenticated),
            revoked: Some(facts.revoked),
            past_limit: Some(facts.past_limit),
            in_parent: Some(facts.in_parent),
        }
    }
}

/// A device's attempt to put itself back.
struct Attempt<'a> {
    proposals: &'a [ExternalProposal],
    credential: &'a DeviceCredential,
    leaf_signature_key: &'a [u8],
    leaf_capable: bool,
}

/// What `Keys.GetRejoinInfo` returns of the current epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejoinState {
    /// The newest GroupInfo the server accepted.
    pub group_info: Vec<u8>,
    /// The server's own copy of the ratchet tree, TLS-serialized.
    pub ratchet_tree: Vec<u8>,
    /// The epoch of both.
    pub epoch: u64,
}

/// Why a device gets no [`RejoinState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RejoinStateError {
    /// The device may not return to the group by itself.
    #[error("this device may not return to that group by itself")]
    NotAllowed,
    /// It may, but no commit of the current epoch carried a GroupInfo.
    #[error("the group has no current state to return with")]
    NoState,
}

impl GroupState {
    /// Whether `caller`'s `attempt` to put itself back is allowed, with every
    /// fact only the server knows (self-rejoin: Who may rejoin).
    fn check_rejoin(
        &self,
        conn: &Connection,
        ctx: &CommitContext<'_>,
        caller: &Caller,
        attempt: &Attempt<'_>,
    ) -> Result<Result<Rejoin, RejoinError>, StoreError> {
        let user = &attempt.credential.user;
        let pinned = match user.rsplit_once('@') {
            Some((username, server_id)) if server_id == ctx.server_id => {
                records::account(conn, username)?.map(|account| account.identity_public_key)
            }
            _ => None,
        };
        let revoked = records::device(conn, &caller.device_id)?.is_none_or(|device| device.revoked);
        let past_limit = paused::entry(conn, self.group_id(), &caller.device_id)?
            .is_some_and(|entry| entry.past_limit(ctx.limits.pause_return_limit, ctx.now));
        let (group, in_parent) = match &self.kind {
            GroupKind::System | GroupKind::Named { .. } | GroupKind::Channels => {
                (RejoinGroup::Admin, false)
            }
            GroupKind::Dm { .. } => (RejoinGroup::Dm, false),
            GroupKind::Game {
                parent_group_id, ..
            } => {
                let open = row(conn, parent_group_id)?.is_some_and(|row| !row.kind.is_closed());
                let offered_referee = caller.is_service && ctx.referee == Some(&caller.user_id);
                let has_leaf = readd::is_member(conn, &caller.device_id, parent_group_id)?;
                (
                    RejoinGroup::HiddenGame,
                    open && (has_leaf || offered_referee),
                )
            }
        };
        let old_leaf = self.leaf_of_device(&attempt.credential.device_id);
        let admin_set = self.admin_set();
        let commit = ExternalCommit {
            group,
            every_leaf_capable: self.pause_ready() && attempt.leaf_capable,
            paused: paused_data(self.group.group_context()),
            proposals: attempt.proposals,
            credential: attempt.credential,
            leaf_signature_key: attempt.leaf_signature_key,
            pinned_identity_key: pinned.as_deref(),
            old_leaf_signature_key: old_leaf.map(|leaf| leaf.signature_key().as_slice()),
            is_admin: !caller.is_service && is_group_admin(admin_set.as_deref(), user),
            admin_has_leaf: self.admin_has_leaf(),
        };
        let facts = ServerFacts {
            authenticated: caller.device_id,
            revoked,
            past_limit,
            in_parent,
        };
        Ok(check_external_commit(&commit, &facts.into()))
    }

    /// Whether any leaf in the tree is of a user in the group's admin set.
    pub(crate) fn admin_has_leaf(&self) -> bool {
        let admin_set = self.admin_set();
        self.leaves()
            .filter_map(leaf_credential)
            .any(|credential| is_group_admin(admin_set.as_deref(), &credential.user))
    }

    fn leaves(&self) -> impl Iterator<Item = &LeafNode> {
        self.group
            .members()
            .filter_map(|member| self.group.leaf(member.index))
    }

    fn leaf_of_device(&self, device: &DeviceId) -> Option<&LeafNode> {
        self.leaves().find(|leaf| {
            leaf_credential(leaf).is_some_and(|credential| credential.device_id == *device)
        })
    }

    /// Checks `caller`'s external commit, already verified by OpenMLS, and merges
    /// it. Besides [`Self::check_rejoin`], the new leaf must carry the device's
    /// registered certificate and key and every capability an added leaf needs.
    pub(super) fn accept_external_commit(
        &mut self,
        conn: &Connection,
        ctx: &CommitContext<'_>,
        caller: &Caller,
        staged: StagedCommit,
    ) -> Result<Result<AcceptedCommit, HandshakeRejection>, StoreError> {
        let from_epoch = self.epoch();
        let Some(leaf) = staged.update_path_leaf_node() else {
            return Ok(Err(policy("an external commit brings no leaf")));
        };
        let Some(credential) = leaf_credential(leaf) else {
            return Ok(Err(policy("the new leaf carries no device certificate")));
        };
        let mut removed = Vec::new();
        let mut proposals = Vec::new();
        for queued in staged.queued_proposals() {
            proposals.push(match queued.proposal() {
                Proposal::ExternalInit(_) => ExternalProposal::ExternalInit,
                Proposal::Remove(remove) => {
                    match self.removed_member(conn, ctx.server_id, remove.removed())? {
                        Ok((member, _)) => {
                            let device_id = member.device_id;
                            removed.push(member);
                            ExternalProposal::Remove { device_id }
                        }
                        Err(_) => return Ok(Err(policy("the Remove names an empty leaf"))),
                    }
                }
                other => ExternalProposal::Other {
                    proposal_type: u16::from(other.proposal_type()),
                },
            });
        }
        let attempt = Attempt {
            proposals: &proposals,
            credential: &credential,
            leaf_signature_key: leaf.signature_key().as_slice(),
            leaf_capable: leaf_pause_capable(leaf),
        };
        let rejoin = match self.check_rejoin(conn, ctx, caller, &attempt)? {
            Ok(rejoin) => rejoin,
            Err(error) => return Ok(Err(policy(error.to_string()))),
        };
        let registered = records::device(conn, &caller.device_id)?.is_some_and(|device| {
            leaf_is_device(leaf.credential(), leaf.signature_key().as_slice(), &device)
        });
        if !registered {
            return Ok(Err(policy(
                "the new leaf does not carry the device's registered certificate and key",
            )));
        }
        if let Err(rejection) = self.check_group_kind_extension(leaf) {
            return Ok(Err(rejection));
        }
        let several_admins = self
            .admin_set()
            .and_then(|set| parse_admin_set(&set).ok())
            .is_some_and(|admins| admins.len() > 1);
        if several_admins && !leaf_admin_set_capable(conn, leaf)? {
            return Ok(Err(policy(
                "the new leaf does not list the admin set marker 0xF0A6",
            )));
        }

        self.group
            .merge_commit(&self.storage, staged)
            .map_err(|e| StoreError::Inconsistent(format!("merging an accepted commit: {e:?}")))?;
        self.committed_at = Some(ctx.now);
        let leaf_index = self
            .group
            .members()
            .find(|member| {
                self.group
                    .leaf(member.index)
                    .and_then(leaf_credential)
                    .is_some_and(|credential| credential.device_id == caller.device_id)
            })
            .map(|member| member.index.u32())
            .ok_or_else(|| StoreError::Inconsistent("a returned device has no leaf".into()))?;
        tracing::info!(
            device = %crate::runtime::redact(&caller.device_id),
            resync = rejoin == Rejoin::Resync,
            epoch = self.epoch(),
            "a device put itself back into a group"
        );
        Ok(Ok(AcceptedCommit {
            from_epoch,
            epoch: self.epoch(),
            committer: MemberDevice {
                username: caller.username.clone(),
                device_id: caller.device_id,
                leaf_index,
            },
            added: Vec::new(),
            removed,
            peer_added: Vec::new(),
            paused: Vec::new(),
            marked: Vec::new(),
            rejoined: true,
            // Only a group past the gate accepts an external commit.
            owes_group_info: true,
        }))
    }

    /// Checks the GroupInfo a committer sent for the epoch this state is now in,
    /// after its commit was merged (self-rejoin: Fresh group state for a returning
    /// device): a GroupInfo with exactly this group context and confirmation tag,
    /// signed by the committer's leaf `signer`, that carries an `external_pub` and,
    /// if a ratchet tree, this one. Anything else is `Malformed`.
    pub fn check_group_info(&self, signer: u32, bytes: &[u8]) -> Result<(), HandshakeRejection> {
        let Some(MlsMessageBodyIn::GroupInfo(info)) =
            parse_exact::<MlsMessageIn>(bytes).map(MlsMessageIn::extract)
        else {
            return Err(malformed("group_info is not a GroupInfo"));
        };
        if info.group_context() != self.group.group_context() {
            return Err(malformed("group_info is not for the epoch it comes with"));
        }
        if info.extensions().external_pub().is_none() {
            return Err(malformed("group_info carries no external_pub"));
        }
        let own_tree = RatchetTreeIn::from(self.group.export_ratchet_tree());
        if info
            .extensions()
            .ratchet_tree()
            .is_some_and(|tree| *tree.ratchet_tree() != own_tree)
        {
            return Err(malformed("group_info carries another ratchet tree"));
        }
        // The signed content is the context, the extensions, the confirmation tag
        // and the signer's leaf index. OpenMLS exposes the last two only here.
        let expected = [
            self.group.group_context().tls_serialize_detached(),
            info.extensions().tls_serialize_detached(),
            self.group.confirmation_tag().tls_serialize_detached(),
            signer.tls_serialize_detached(),
        ]
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map(|parts| parts.concat());
        match (info.unsigned_payload(), expected) {
            (Ok(payload), Ok(expected)) if payload == expected => {}
            _ => {
                return Err(malformed(
                    "group_info has another confirmation tag or signer",
                ));
            }
        }
        let key = self
            .group
            .leaf(openmls::prelude::LeafNodeIndex::new(signer))
            .map(|leaf| {
                OpenMlsSignaturePublicKey::from_signature_key(
                    leaf.signature_key().clone(),
                    self.group.ciphersuite().signature_algorithm(),
                )
            })
            .ok_or_else(|| malformed("group_info is signed by no member"))?;
        info.verify_no_out(&self.crypto, &key)
            .map_err(|_| malformed("the signature of group_info does not verify"))
    }

    /// The state `caller` needs to put itself back, if its external commit for the
    /// current epoch would be accepted (self-rejoin: Fresh group state for a
    /// returning device).
    pub fn rejoin_state(
        &self,
        conn: &Connection,
        ctx: &CommitContext<'_>,
        caller: &Caller,
    ) -> Result<Result<RejoinState, RejoinStateError>, StoreError> {
        let Some(device) = records::device(conn, &caller.device_id)? else {
            return Ok(Err(RejoinStateError::NotAllowed));
        };
        let Some(credential) = registered_credential(&device) else {
            return Ok(Err(RejoinStateError::NotAllowed));
        };
        let mut proposals = vec![ExternalProposal::ExternalInit];
        if self.leaf_of_device(&caller.device_id).is_some() {
            proposals.push(ExternalProposal::Remove {
                device_id: caller.device_id,
            });
        }
        let attempt = Attempt {
            proposals: &proposals,
            credential: &credential,
            leaf_signature_key: &device.mls_signature_public_key,
            leaf_capable: true,
        };
        if let Err(refused) = self.check_rejoin(conn, ctx, caller, &attempt)? {
            tracing::debug!(
                device = %crate::runtime::redact(&caller.device_id),
                %refused,
                "refused a device the state to return with"
            );
            return Ok(Err(RejoinStateError::NotAllowed));
        }
        let stored: Option<Vec<u8>> = conn
            .query_row(
                "SELECT group_info FROM group_infos WHERE group_id = ?1 AND epoch = ?2",
                params![
                    self.group_id(),
                    i64::try_from(self.epoch()).unwrap_or(i64::MAX)
                ],
                |row| row.get(0),
            )
            .optional()?;
        let Some(group_info) = stored else {
            return Ok(Err(RejoinStateError::NoState));
        };
        let ratchet_tree = self
            .group
            .export_ratchet_tree()
            .tls_serialize_detached()
            .map_err(|e| StoreError::Inconsistent(format!("the tree does not serialize: {e}")))?;
        Ok(Ok(RejoinState {
            group_info,
            ratchet_tree,
            epoch: self.epoch(),
        }))
    }
}

/// The credential a leaf of the registered `device` carries.
fn registered_credential(device: &records::DeviceRow) -> Option<DeviceCredential> {
    use prost::Message as _;
    let signed = crate::pb::SignedDeviceCertificate {
        certificate: device.certificate.clone(),
        signature: device.certificate_signature.clone(),
    };
    DeviceCredential::parse(&signed.encode_to_vec()).ok()
}

/// Keeps `group_info`, already checked, as `group_id`'s state of `epoch`, or none
/// when the commit that made the epoch carried none: only the newest is kept.
pub(crate) fn keep_group_info(
    tx: &Transaction<'_>,
    group_id: &[u8],
    epoch: u64,
    group_info: &[u8],
) -> Result<(), StoreError> {
    if group_info.is_empty() {
        tx.execute(
            "DELETE FROM group_infos WHERE group_id = ?1",
            params![group_id],
        )?;
        return Ok(());
    }
    tx.execute(
        "INSERT INTO group_infos (group_id, epoch, group_info) VALUES (?1, ?2, ?3)
         ON CONFLICT (group_id) DO UPDATE SET epoch = ?2, group_info = ?3",
        params![
            group_id,
            i64::try_from(epoch).unwrap_or(i64::MAX),
            group_info
        ],
    )?;
    Ok(())
}
