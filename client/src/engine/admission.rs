//! invite-proof on the device: who this device lets into the lobby, what it
//! notes when somebody came in, and whose Welcome it follows into one (change
//! `invite-proof`).
//!
//! ```text
//! JoinNotice -> confirmed by safety number, or known to the lobby? -> add
//!            -> valid proof of an invite?                          -> add, proof in the commit
//!            -> otherwise: an admin's device lists the person as waiting
//! ```
//!
//! The server's word alone adds nobody. A key pinned because the server named it
//! (for a DM, say) is no reason either.

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use openmls::prelude::{
    BasicCredential, Extensions, GroupContext, KeyPackage, MlsGroup, StagedWelcome,
};
use prost::Message as _;
use protocol::device_identity::DeviceCredential;
use protocol::group_membership::GroupKind;
use protocol::invite_proof::{
    AddRefusal, AdderView, INVITER_LIST_EXTENSION_TYPE, InviteProof, InvitedDevice, InviterList,
    ProofError, SignedAuthorization, SignedClaim, check_before_adding,
};
use protocol::service_accounts::AccountClass;

use super::jobs::Prepared;
use super::{Engine, EngineError, Job, PinOutcome, mls_group, pb};
use crate::client::ClientError;
use crate::events::{DeviceId, Event, UserId, WaitingReason};
use crate::membership::CommitPlan;
use crate::mls::invited::{self, CarriedProof, Lobby};
use crate::mls::pause::leaf_credential;
use crate::mls::verify::{self, CommitReview};
use crate::store::{AccountRow, NewcomerRow, Store, StoreError};
use crate::verified_identity::{self, VerifiedState};

/// Whether the owner's key came from the invite or the link approval, not from
/// the server.
pub(crate) const OWNER_VOUCHED_FLAG: &str = "owner_from_invite";

/// Whether the newcomers of an own commit may be added.
enum Admission {
    /// Yes, with this proof in the commit if there is one.
    Admit(Option<Box<InviteProof>>),
    /// Not without the admin.
    Wait(WaitingReason),
    /// Not by this device.
    Pass,
}

/// Whether to follow a Welcome into a lobby.
pub(super) enum WelcomeSigner {
    /// Somebody this device or the owner vouches for signed it.
    Trusted,
    /// The admin did, under a key this device does not know.
    Changed(UserId, Vec<u8>),
    /// Nobody known did.
    Unknown,
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn proof_of(row: &NewcomerRow) -> Option<InviteProof> {
    Some(InviteProof {
        authorization: SignedAuthorization::parse(&row.authorization).ok()?,
        claim: SignedClaim::parse(&row.claim).ok()?,
    })
}

impl Engine {
    pub(super) fn lobby(&self) -> Option<Lobby> {
        self.main_group().and_then(Lobby::of)
    }

    pub(super) fn owner_user(&self) -> Result<Option<UserId>, StoreError> {
        if self.account.is_admin && !self.store().flag(OWNER_VOUCHED_FLAG)? {
            return Ok(Some(self.user()));
        }
        Ok(self
            .store()
            .owner_user_id()?
            .as_deref()
            .and_then(UserId::parse))
    }

    /// Whether this device may note and add a newcomer the server announced for
    /// the lobby: an admin's any, a member's one that brings a proof.
    pub(super) fn may_let_in(&self, claim: &[u8]) -> bool {
        self.lobby_admin()
            || (!claim.is_empty() && self.lobby().is_some_and(|lobby| lobby.any_member_may_add()))
    }

    /// Whether this device has a reason besides the server's word to believe that
    /// `key` is `user`'s: it is this user, a device in the lobby proves it, or the
    /// safety numbers were compared.
    pub(super) fn vouched(&self, user: &UserId, key: &[u8]) -> Result<bool, StoreError> {
        let name = user.to_string();
        if *user == self.user() {
            return Ok(self.is_own_key(key));
        }
        if self.lobby().is_some_and(|lobby| lobby.vouches(&name, key)) {
            return Ok(true);
        }
        Ok(self.store().comparison(&name)?.approved_key.as_deref() == Some(key))
    }

    /// Whether `key` signed this device's own certificate.
    fn is_own_key(&self, key: &[u8]) -> bool {
        DeviceCredential::parse(self.credential().credential.serialized_content())
            .is_ok_and(|own| own.verify(key).is_ok())
    }

    /// Decides about `newcomers`, checked KeyPackages of `user` under `key`, and
    /// pins the key of somebody it admits. `None`: they are not added now.
    pub(super) fn admit(
        &self,
        user: &UserId,
        key: &[u8],
        newcomers: &[&KeyPackage],
    ) -> Result<Option<Option<InviteProof>>, ClientError> {
        let admission = self.admission(user, key, newcomers)?;
        let devices = newcomers
            .iter()
            .filter_map(|package| leaf_credential(package.leaf_node()))
            .map(|credential| credential.device_id);
        match admission {
            Admission::Admit(proof) => {
                let name = user.to_string();
                if self.store().comparison(&name)?.approved_key.as_deref() == Some(key) {
                    self.store().confirm_identity_key(&name, key, self.now())?;
                } else {
                    self.check_pin(user, key, AccountClass::User)?;
                }
                Ok(Some(proof.map(|proof| *proof)))
            }
            Admission::Wait(reason) => {
                let mut news = false;
                for device in devices {
                    self.store()
                        .note_newcomer(&device, &user.to_string(), &[], &[], self.now())?;
                    news |= self.store().newcomer_waits(&device, reason)?;
                }
                if news {
                    tracing::info!(user = %user, ?reason, "a person waits for the admin");
                    self.emit(Event::WaitingPeopleChanged);
                }
                Ok(None)
            }
            Admission::Pass => {
                for device in devices {
                    self.store().drop_newcomer(&device)?;
                }
                Ok(None)
            }
        }
    }

    fn admission(
        &self,
        user: &UserId,
        key: &[u8],
        newcomers: &[&KeyPackage],
    ) -> Result<Admission, ClientError> {
        let is_admin = self.lobby_admin();
        if self.vouched(user, key)? {
            return Ok(if is_admin || *user == self.user() {
                Admission::Admit(None)
            } else {
                Admission::Pass
            });
        }
        let Some(lobby) = self.lobby() else {
            return Err(ClientError::NoGroup);
        };
        let rows = self.store().newcomers()?;
        let mut reason = WaitingReason::NoProof;
        for package in newcomers {
            let Some(newcomer) = leaf_credential(package.leaf_node()) else {
                continue;
            };
            let Some(row) = rows
                .iter()
                .find(|row| row.device_id == newcomer.device_id && !row.claim.is_empty())
            else {
                continue;
            };
            reason = WaitingReason::FalseProof;
            let Some(proof) = proof_of(row) else {
                continue;
            };
            let server_id = &self.account.server_id;
            // reinvite-user: a person invited again still has old leaves, under a
            // key only an admin replaces.
            let (checked, replaces) = match lobby.check(server_id, &proof, &newcomer) {
                Err(ProofError::KeyConflict) if is_admin => (
                    lobby
                        .without(&newcomer.user)
                        .check(server_id, &proof, &newcomer),
                    true,
                ),
                checked => (checked, false),
            };
            let invited = match checked {
                Ok(invited) => invited,
                Err(error) => {
                    tracing::warn!(user = %user, %error, "an invite proof is not valid");
                    if error == ProofError::RemovedSince {
                        reason = WaitingReason::Revoked;
                    }
                    continue;
                }
            };
            match self.before_adding(&proof, &invited)? {
                Ok(()) if replaces => return Ok(Admission::Admit(None)),
                Ok(()) if is_admin || lobby.any_member_may_add() => {
                    return Ok(Admission::Admit(Some(Box::new(proof))));
                }
                Ok(()) => return Ok(Admission::Pass),
                // key-directory: the admin accepts a changed key first.
                Err(AddRefusal::PinnedDifferently) if is_admin => {
                    self.check_pin(user, key, AccountClass::User)?;
                }
                Err(AddRefusal::PinnedDifferently) => {}
                Err(AddRefusal::Expired) => reason = WaitingReason::Expired,
                Err(AddRefusal::Revoked) => reason = WaitingReason::Revoked,
                Err(AddRefusal::UsedByAnother) => reason = WaitingReason::UsedByAnother,
            }
        }
        Ok(if is_admin {
            Admission::Wait(reason)
        } else {
            Admission::Pass
        })
    }

    fn before_adding(
        &self,
        proof: &InviteProof,
        invited: &InvitedDevice,
    ) -> Result<Result<(), AddRefusal>, StoreError> {
        let seen = self
            .store()
            .invite_key(&proof.authorization.fields().invite_public_key)?;
        let pinned = self.store().pinned_identity_key(invited.user())?;
        Ok(check_before_adding(
            proof,
            invited,
            &AdderView {
                now: unix_ms(self.now()),
                revoked: seen.revoked,
                used_for: seen.identity_key.as_deref(),
                pinned: pinned.as_ref().map(|pinned| pinned.key.as_slice()),
            },
        ))
    }

    /// Whether a newcomer follows a Welcome of this device into the lobby: this
    /// is the owner, or somebody with the owner's badge (invite-proof: The joiner
    /// checks who lets it in).
    pub(super) async fn is_followed(&self) -> Result<bool, ClientError> {
        if self.account.is_admin {
            return Ok(true);
        }
        if self.has_badge()? {
            return Ok(true);
        }
        self.fetch_badges(&[self.user()]).await?;
        self.has_badge()
    }

    fn has_badge(&self) -> Result<bool, ClientError> {
        let Some(owner) = self.owner_user()? else {
            return Ok(false);
        };
        let Some(pinned) = self.store().pinned_identity_key(&owner.to_string())? else {
            return Ok(false);
        };
        let state =
            verified_identity::verified_state(self.store(), &owner, &pinned.key, &self.user())?;
        Ok(matches!(
            state,
            VerifiedState::Admin | VerifiedState::Invite | VerifiedState::Challenge
        ))
    }

    /// Caches what badges the server has for `users`, if the owner signed them.
    async fn fetch_badges(&self, users: &[UserId]) -> Result<(), ClientError> {
        let Some(owner) = self.owner_user()? else {
            return Ok(());
        };
        let session = self.session().map_err(ClientError::from)?;
        verified_identity::refresh(self.store(), &session, &owner, users).await
    }

    // --- Somebody came in, or left ---

    /// The jobs that waited for somebody to be in the lobby.
    pub(super) fn requeue_waiting_adds(&mut self) {
        let Some(lobby) = self.lobby() else {
            return;
        };
        let waiting = std::mem::take(&mut self.adds_waiting);
        for job in waiting {
            let arrived = matches!(&job, Job::AddToDm { user, .. }
                if lobby.users().contains(user.to_string().as_str()));
            if arrived {
                self.push_job(job);
            } else {
                self.adds_waiting.push(job);
            }
        }
    }

    /// Mints and revokes the badges that are due. What fails stays due.
    pub(super) async fn settle_badges(&self) {
        let Some(identity) = self.identity.as_ref().filter(|_| self.account.is_admin) else {
            return;
        };
        let due = match self.store().due_badges() {
            Ok(due) => due,
            Err(error) => {
                tracing::warn!(%error, "cannot read the due badges");
                return;
            }
        };
        for (name, revoke) in due {
            let Some(user) = UserId::parse(&name) else {
                continue;
            };
            let done = if revoke {
                self.revoke_attestation(identity, &user).await
            } else {
                self.mint_attestation(
                    identity,
                    &user,
                    protocol::invite_verified_identity::AttestationMethod::Invite,
                )
                .await
            };
            let done = done.and_then(|()| Ok(self.store().badge_done(&name)?));
            if let Err(error) = done {
                tracing::warn!(%error, user = %user, revoke, "could not settle a badge");
            }
        }
    }

    // --- Following a Welcome into the lobby ---

    /// Who signed a lobby Welcome (invite-proof: The joiner checks who lets it
    /// in). A device that neither knows the owner from its invite nor held a lobby
    /// before has nothing to check against.
    pub(super) async fn lobby_welcome_signer(
        &self,
        staged: &StagedWelcome,
    ) -> Result<WelcomeSigner, EngineError> {
        if !self.checks_lobby_signers()? {
            return Ok(WelcomeSigner::Trusted);
        }
        let Some(signer) = staged.welcome_sender().ok().and_then(leaf_credential) else {
            return Ok(WelcomeSigner::Unknown);
        };
        let Some(user) = UserId::parse(&signer.user) else {
            return Ok(WelcomeSigner::Unknown);
        };
        let pinned = self.store().pinned_identity_key(&signer.user)?;
        let known = pinned
            .as_ref()
            .is_some_and(|pinned| signer.verify(&pinned.key).is_ok());
        let trusted = |known| {
            if known {
                WelcomeSigner::Trusted
            } else {
                WelcomeSigner::Unknown
            }
        };
        if user == self.user() {
            return Ok(trusted(
                pinned
                    .as_ref()
                    .is_some_and(|pinned| known && self.is_own_key(&pinned.key)),
            ));
        }
        let owner = self.owner_user()?;
        if owner.as_ref() == Some(&user) {
            if known {
                return Ok(WelcomeSigner::Trusted);
            }
            let session = self.session()?;
            let served = crate::keys::identity_keys(&session, std::slice::from_ref(&user))
                .await
                .map_err(EngineError::Lookup)?
                .remove(&user);
            return Ok(match served {
                Some((key, _)) if signer.verify(&key).is_ok() => WelcomeSigner::Changed(user, key),
                _ => WelcomeSigner::Unknown,
            });
        }
        if let Some(pinned) = &pinned
            && known
            && self.lobby().is_some_and(|lobby| {
                lobby.is_admin(&signer.user) && lobby.vouches(&signer.user, &pinned.key)
            })
        {
            return Ok(WelcomeSigner::Trusted);
        }
        let Some(owner_key) = owner
            .as_ref()
            .map(|owner| self.store().pinned_identity_key(&owner.to_string()))
            .transpose()?
            .flatten()
        else {
            return Ok(WelcomeSigner::Unknown);
        };
        self.fetch_badges(std::slice::from_ref(&user))
            .await
            .map_err(|error| match error {
                ClientError::Net(error) => EngineError::Lookup(error),
                ClientError::Store(error) => EngineError::Store(error),
                error => {
                    tracing::warn!(%error, "cannot fetch the badge of a Welcome's signer");
                    EngineError::LinkLost
                }
            })?;
        let vouched = self
            .store()
            .cached_attestation(&signer.user)?
            .and_then(|badge| verified_identity::vouched_key(&badge, &owner_key.key))
            .filter(|key| signer.verify(key).is_ok());
        let Some(key) = vouched else {
            return Ok(WelcomeSigner::Unknown);
        };
        match pinned {
            Some(pinned) if pinned.key == key => {}
            Some(_) => {
                self.store()
                    .repin_identity_key(&signer.user, &key, self.now())?;
                self.identity_key_changed(user);
            }
            None => {
                self.store()
                    .pin_identity_key(&signer.user, &key, self.now())?;
            }
        }
        Ok(WelcomeSigner::Trusted)
    }

    /// The owner's new key, if a group this device is let into holds the owner
    /// under another one than the pinned: only the user takes that.
    pub(super) async fn changed_owner(
        &self,
        staged: &StagedWelcome,
    ) -> Result<Option<(UserId, Vec<u8>)>, EngineError> {
        if !self.checks_lobby_signers()? {
            return Ok(None);
        }
        let Some(owner) = self.owner_user()?.filter(|owner| *owner != self.user()) else {
            return Ok(None);
        };
        let Some(pinned) = self.store().pinned_identity_key(&owner.to_string())? else {
            return Ok(None);
        };
        let changed = staged
            .members()
            .filter_map(|member| {
                let basic = BasicCredential::try_from(member.credential).ok()?;
                DeviceCredential::parse(basic.identity()).ok()
            })
            .find(|device| device.user == owner.to_string() && device.verify(&pinned.key).is_err());
        let Some(changed) = changed else {
            return Ok(None);
        };
        let session = self.session()?;
        let served = crate::keys::identity_keys(&session, std::slice::from_ref(&owner))
            .await
            .map_err(EngineError::Lookup)?
            .remove(&owner);
        Ok(served
            .filter(|(key, _)| changed.verify(key).is_ok())
            .map(|(key, _)| (owner, key)))
    }

    pub(super) fn checks_lobby_signers(&self) -> Result<bool, StoreError> {
        Ok(self.store().group()?.is_some() || self.store().flag(OWNER_VOUCHED_FLAG)?)
    }

    /// Whether a changed key of another member may be taken from the server while
    /// checking this Welcome (key-directory: Clients verify the identity chain):
    /// only if an admin of the group, or an own device, signed it under a pinned
    /// key.
    pub(super) fn signer_vouches_for_keys(
        &self,
        staged: &StagedWelcome,
    ) -> Result<bool, StoreError> {
        let extensions = staged.group_context().extensions();
        let kind = mls_group::kind_of(extensions);
        if kind == GroupKind::Dm || (kind == GroupKind::System && !self.checks_lobby_signers()?) {
            return Ok(true);
        }
        let Some(signer) = staged.welcome_sender().ok().and_then(leaf_credential) else {
            return Ok(false);
        };
        let known = self
            .store()
            .pinned_identity_key(&signer.user)?
            .is_some_and(|pinned| signer.verify(&pinned.key).is_ok());
        Ok(known
            && (signer.user == self.user().to_string()
                || mls_group::is_admin_of(extensions, &signer.user)))
    }

    /// Holds a lobby back until the user compared the admin's safety number
    /// (admin-recovery: Admin re-key forces peer re-trust). Its Welcome is kept
    /// here: acknowledging anything later acknowledges it too.
    pub(super) async fn hold_lobby(
        &mut self,
        welcome: &pb::Envelope,
        user: UserId,
        key: &[u8],
        is_lobby: bool,
    ) -> Result<(), EngineError> {
        let news = self.store().hold_lobby(
            &welcome.group_id,
            &user.to_string(),
            key,
            is_lobby,
            welcome.server_seq,
            &welcome.encode_to_vec(),
        )?;
        if news {
            tracing::warn!(user = %user, "the admin's key changed; holding a group back");
            self.emit(Event::LobbyHeld { user });
        }
        self.ack(&welcome.group_id, welcome.server_seq).await
    }

    /// Whether an envelope belongs to a lobby this device stays out of for now,
    /// or for good. It is kept in the first case, and acknowledged.
    pub(super) async fn held_back(
        &mut self,
        envelope: &pb::Envelope,
        is_welcome: bool,
    ) -> Result<bool, EngineError> {
        let group_id = &envelope.group_id;
        let held = self
            .store()
            .held_lobbies()?
            .into_iter()
            .find(|held| held.group_id == *group_id);
        let keep = match held {
            Some(held) if held.refused => false,
            Some(_) if is_welcome => return Ok(false),
            Some(_) => true,
            None if self.store().has_held_envelopes(group_id)? => true,
            None => return Ok(false),
        };
        if keep {
            self.store()
                .hold_envelope(group_id, envelope.server_seq, &envelope.encode_to_vec())?;
        }
        self.ack(group_id, envelope.server_seq).await?;
        Ok(true)
    }

    /// Processes what was kept of a lobby the user confirmed since, in order.
    /// While an own commit waits for its answer nothing is processed, so nothing
    /// is taken out either; it goes on after the answer.
    pub(super) async fn process_released(&mut self) -> Result<(), EngineError> {
        if self.releasing {
            return Ok(());
        }
        self.releasing = true;
        let result = self.process_released_envelopes().await;
        self.releasing = false;
        result
    }

    async fn process_released_envelopes(&mut self) -> Result<(), EngineError> {
        loop {
            let waits = self
                .step
                .own_commit
                .as_ref()
                .is_some_and(|own| own.accepted.is_none());
            if waits || !self.step.deferred.is_empty() {
                return Ok(());
            }
            let Some(bytes) = self.store().next_released_envelope()? else {
                return Ok(());
            };
            let envelope = pb::Envelope::decode(bytes.as_slice())
                .map_err(|error| StoreError::Inconsistent(format!("a kept envelope: {error}")))?;
            let server_seq = envelope.server_seq;
            self.apply_envelope(envelope).await?;
            self.store().drop_released_envelope(server_seq)?;
        }
    }

    /// Whether a Welcome may take the place of the group with its id this device
    /// has: MLS would replace it, whatever the new one is and whoever made it. It
    /// must be the same kind of group and come from somebody this device knows
    /// from it, or from the lobby.
    pub(super) fn may_replace(&self, staged: &StagedWelcome) -> Result<bool, StoreError> {
        let context = staged.group_context();
        let group_id = context.group_id().as_slice();
        let kind = mls_group::kind_of(context.extensions());
        if let Some(lobby) = self.store().group()?
            && lobby.group_id == group_id
        {
            return Ok(kind == GroupKind::System);
        }
        let Some(row) = self.store().dm_by_group(group_id)? else {
            return Ok(true);
        };
        if row.named != mls_group::kind_named_like(kind) || kind == GroupKind::System {
            return Ok(false);
        }
        if !row.named {
            return Ok(mls_group::dm_users(context.extensions())
                .is_some_and(|(a, b)| a == row.peer || b == row.peer));
        }
        let Some(signer) = staged.welcome_sender().ok().and_then(leaf_credential) else {
            return Ok(false);
        };
        let known_from_group = !row.joined
            || self.side_group(group_id).is_none_or(|group| {
                verify::members(group)
                    .iter()
                    .any(|(_, claim)| claim.claimed.user.to_string() == signer.user)
            });
        let known_from_lobby = self
            .lobby()
            .is_some_and(|lobby| lobby.users().contains(signer.user.as_str()));
        let is_owner = self
            .owner_user()?
            .is_some_and(|owner| owner.to_string() == signer.user);
        Ok(known_from_group || known_from_lobby || is_owner)
    }

    /// Drops people from the waiting list who are gone from the server, refused on
    /// another device for example.
    pub(super) async fn refresh_waiting_people(&self) {
        if let Err(error) = self.drop_gone_people().await {
            tracing::warn!(%error, "cannot refresh who waits for the admin");
        }
    }

    async fn drop_gone_people(&self) -> Result<(), ClientError> {
        let waiting: BTreeSet<UserId> = self
            .store()
            .newcomers()?
            .iter()
            .filter(|row| row.reason.is_some())
            .filter_map(|row| UserId::parse(&row.user_id))
            .collect();
        let waiting: Vec<UserId> = waiting.into_iter().collect();
        let session = self.session()?;
        let there = crate::keys::identity_keys(&session, &waiting).await?;
        let mut news = false;
        for user in waiting.iter().filter(|user| !there.contains_key(user)) {
            news |= self.store().drop_newcomers_of(&user.to_string())?;
        }
        if news {
            self.emit(Event::WaitingPeopleChanged);
        }
        Ok(())
    }

    /// Nobody known signed this lobby Welcome: this device does not follow it.
    pub(super) async fn refuse_lobby(
        &mut self,
        envelope: &pb::Envelope,
    ) -> Result<(), EngineError> {
        tracing::warn!("refused a lobby nobody known signed");
        self.emit(Event::FalseLobby);
        self.ack(&envelope.group_id, envelope.server_seq).await
    }

    // --- The inviter list ---

    /// invite-proof: Any member's device lets in an invited person. One commit
    /// that sets the lobby's inviter list.
    pub(super) fn prepare_set_inviters(
        &mut self,
        inviters: &[UserId],
    ) -> Result<Prepared, ClientError> {
        self.require_lobby_admin()?;
        self.usable_group()?;
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        let inviters = inviters.iter().map(ToString::to_string).collect();
        let now_in = invited::inviter_list(group.extensions());
        if now_in
            .as_ref()
            .is_some_and(|list| list.inviters == inviters)
        {
            return Ok(Prepared::Nothing);
        }
        let old_apps = people_with_old_apps(group);
        if !old_apps.is_empty() {
            return Err(ClientError::AppsTooOld(old_apps));
        }
        let list = self.with_owed_removals(InviterList {
            inviters,
            ..now_in.unwrap_or_default()
        })?;
        let context = mls_group::with_inviter_list(group.extensions(), &list)?;
        let staged = self.stage(CommitPlan {
            context: Some(context),
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// `list` with the removals the lobby does not know yet.
    fn with_owed_removals(&self, mut list: InviterList) -> Result<InviterList, StoreError> {
        for (user, at) in self.store().owed_removals()? {
            list.remove(&user, at);
        }
        list.forget_old(unix_ms(self.now()));
        Ok(list)
    }

    /// The lobby's context once it knows who left, and `leaving`, whom an admin
    /// removes now; `None` if it does already, or carries no list yet.
    pub(super) fn context_with_removals(
        &self,
        leaving: Option<&UserId>,
    ) -> Result<Option<Extensions<GroupContext>>, ClientError> {
        let Some(group) = self.main_group().filter(|_| self.lobby_admin()) else {
            return Ok(None);
        };
        let owed = self.store().owed_removals()?;
        if owed.is_empty() && leaving.is_none() {
            return Ok(None);
        }
        let Some(known) = invited::inviter_list(group.extensions()) else {
            return Ok(None);
        };
        let mut list = self.with_owed_removals(known.clone())?;
        if let Some(user) = leaving {
            let user = user.to_string();
            // Somebody invited again came with an invite younger than the entry.
            let after_the_last = list.removed.get(&user).map_or(0, |at| at.saturating_add(1));
            list.remove(&user, after_the_last.max(unix_ms(self.now())));
        }
        if list == known {
            for user in owed.keys() {
                self.store().removal_recorded(user)?;
            }
            return Ok(None);
        }
        Ok(Some(mls_group::with_inviter_list(
            group.extensions(),
            &list,
        )?))
    }

    /// invite-proof: A removed person's invites let nobody in. A lobby admin's
    /// device records who left without an admin's commit saying so.
    pub(super) fn record_removals(&mut self) {
        match self.context_with_removals(None) {
            Ok(Some(_)) => self.push_job(Job::RecordRemovals),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "cannot read who left the lobby"),
        }
    }

    pub(super) fn prepare_record_removals(&mut self) -> Result<Prepared, ClientError> {
        self.usable_group()?;
        let Some(context) = self.context_with_removals(None)? else {
            return Ok(Prepared::Nothing);
        };
        let staged = self.stage(CommitPlan {
            context: Some(context),
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// The step's view of a newcomer the server announced for the lobby.
    pub(super) fn note_newcomer(
        &self,
        device: &DeviceId,
        user: &UserId,
        notice: &pb::JoinNotice,
    ) -> Result<(), StoreError> {
        self.store().note_newcomer(
            device,
            &user.to_string(),
            &notice.authorization,
            &notice.claim,
            self.now(),
        )
    }

    /// The link is dropped and made anew: what was kept of a confirmed lobby is
    /// processed before anything new ([`Engine::process_released`]).
    pub(super) fn reconnect_after_decision(&mut self) {
        self.drop_link("the user decided about a held lobby");
        if !self.halted {
            self.next_attempt = std::time::Instant::now();
        }
    }
}

/// What this device keeps about a merged lobby commit, in the transaction
/// that merges it: newcomers are settled, invite keys used, badges due.
/// `carried` is the valid proof of another member's commit; `None` for an own
/// one, whose proofs are still noted with the newcomers.
pub(super) fn note_lobby_merge(
    store: &Store,
    account: &AccountRow,
    (before, after): (Option<&InviterList>, &MlsGroup),
    review: &CommitReview,
    carried: Option<&CarriedProof>,
    own_commit: bool,
    now: SystemTime,
) -> Result<Vec<Event>, StoreError> {
    let own_user = UserId::new(account.username.clone(), account.server_id.clone());
    let mut events = Vec::new();
    let mut settled = false;
    let added: BTreeSet<&DeviceId> = review.added.iter().map(|(_, device)| device).collect();
    let mut used: Vec<UsedInvite> = Vec::new();
    let mut misused: BTreeSet<String> = BTreeSet::new();
    if let Some(carried) = carried {
        settle_use(&mut used, &carried.proof);
    } else if own_commit {
        for row in store.newcomers()? {
            if added.contains(&row.device_id)
                && let Some(proof) = proof_of(&row)
            {
                settle_use(&mut used, &proof);
            }
        }
    }
    let mut came_with: BTreeMap<String, u64> = BTreeMap::new();
    for (invite_key, identity_key, user, invited_at) in used {
        came_with.insert(user.to_string(), invited_at);
        store.set_account_class(&user.to_string(), &identity_key, AccountClass::User)?;
        let seen = store.invite_key(&invite_key)?;
        let another = seen
            .identity_key
            .is_some_and(|key| key.as_slice() != identity_key.as_slice());
        if seen.revoked || another {
            tracing::warn!(user = %user, "an invite was misused");
            misused.insert(user.to_string());
            events.push(Event::InviteMisused { user });
        }
        store.use_invite_key(&invite_key, &identity_key)?;
    }

    let stayed = review.stayed();
    for (user, device) in &review.added {
        settled |= store.drop_newcomer(device)?;
        let name = user.to_string();
        store.forget_open_invites_for(&name)?;
        store.drop_comparison(&name)?;
        let proven = own_commit || carried.is_some_and(|carried| carried.invited.user() == name);
        let proven = proven && !misused.contains(&name);
        if account.is_admin && proven && !stayed.contains(device) && *user != own_user {
            store.owe_badge(&name, false)?;
        }
    }
    let recorded = invited::inviter_list(after.extensions()).unwrap_or_default();
    let recorded_now = |user: &str| {
        let at = recorded.removed.get(user);
        at.is_some() && at != before.and_then(|list| list.removed.get(user))
    };
    for user in store.owed_removals()?.keys() {
        if recorded_now(user) {
            store.removal_recorded(user)?;
        }
    }
    for (user, device) in &review.added {
        let name = user.to_string();
        if let Some(invited_at) = came_with.get(&name) {
            store.note_arrival(&name, *invited_at)?;
        } else if !stayed.contains(device) {
            let replaced = review.removed.iter().any(|(removed, _)| removed == user);
            if replaced || store.arrival(&name)?.is_none() {
                store.note_arrival(&name, unix_ms(now))?;
            }
        }
    }
    if let Some(lobby) = Lobby::of(after) {
        let still_in = lobby.users();
        for user in review.evicted_users() {
            let name = user.to_string();
            if still_in.contains(name.as_str()) {
                continue;
            }
            store.drop_comparison(&name)?;
            // What an admin decided ends every invite until now. Somebody who left
            // otherwise may hold a newer one already, as a person invited again
            // while still in: then only the one they came with ends.
            let by_an_admin = review
                .removed
                .iter()
                .any(|(who, device)| *who == user && !review.server_removed.contains(device));
            let left_at = if by_an_admin {
                Some(unix_ms(now))
            } else {
                store.arrival(&name)?
            };
            if let Some(left_at) = left_at.filter(|_| !recorded_now(&name)) {
                store.owe_removal(&name, left_at)?;
            }
            store.forget_arrival(&name)?;
            // The invite they came with lets them in no second time.
            if let Some(pinned) = store.pinned_identity_key(&name)? {
                store.spend_invite_keys_of(&pinned.key)?;
            }
            if account.is_admin {
                store.owe_badge(&name, true)?;
            }
        }
    }
    if settled {
        events.push(Event::WaitingPeopleChanged);
    }
    Ok(events)
}

/// The invite key, the identity key that used it, whose that is, and when the
/// invite was made (Unix milliseconds).
type UsedInvite = ([u8; 32], [u8; 32], UserId, u64);

fn settle_use(used: &mut Vec<UsedInvite>, proof: &InviteProof) {
    let claim = proof.claim.fields();
    if let Some(user) = UserId::parse(&claim.user) {
        used.push((
            proof.authorization.fields().invite_public_key,
            claim.identity_public_key,
            user,
            proof.authorization.fields().created_at,
        ));
    }
}

/// A lobby joined from a Welcome vouches for the people in it from now on.
pub(super) fn note_joined_lobby(
    store: &Store,
    group: &MlsGroup,
    now: SystemTime,
) -> Result<(), StoreError> {
    let Some(lobby) = Lobby::of(group) else {
        return Ok(());
    };
    for user in lobby.users() {
        store.drop_comparison(user)?;
        store.drop_newcomers_of(user)?;
    }
    note_arrivals_until(store, group, now)
}

/// This device did not see how the people in the lobby came: with no invite made
/// after `now`.
pub(super) fn note_arrivals_until(
    store: &Store,
    lobby: &MlsGroup,
    now: SystemTime,
) -> Result<(), StoreError> {
    let Some(lobby) = Lobby::of(lobby) else {
        return Ok(());
    };
    for user in lobby.users() {
        store.note_arrival(user, unix_ms(now))?;
    }
    Ok(())
}

/// The people with a device in `group` whose app does not know the inviter list.
pub(crate) fn people_with_old_apps(group: &MlsGroup) -> Vec<UserId> {
    let mut people: BTreeSet<UserId> = BTreeSet::new();
    for (leaf, claim) in verify::members(group) {
        let knows = group
            .public_group()
            .leaf(openmls::prelude::LeafNodeIndex::new(leaf))
            .is_some_and(|leaf| mls_group::leaf_lists(leaf, INVITER_LIST_EXTENSION_TYPE));
        if !knows {
            people.insert(claim.claimed.user);
        }
    }
    people.into_iter().collect()
}

/// Whether the owner known to `store` changes: only a device that knows none
/// takes the server's word.
pub(crate) fn learn_owner(store: &Store, owner: &UserId) -> Result<(), StoreError> {
    if store.owner_user_id()?.is_none() {
        store.set_owner_user_id(&owner.to_string())?;
    }
    Ok(())
}

/// Pins the owner an invite or a link approval names.
pub(crate) fn pin_owner(
    store: &Store,
    owner: &crate::identity::Owner,
    now: SystemTime,
) -> Result<(), StoreError> {
    let name = owner.user.to_string();
    if store.pin_identity_key(&name, &owner.identity_key, now)? == PinOutcome::Changed {
        store.accept_identity_key(&name, &owner.identity_key, now)?;
    }
    store.set_owner_user_id(&name)?;
    store.set_flag(OWNER_VOUCHED_FLAG, now)
}
