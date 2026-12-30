//! invite-proof: the secret an invite carries, the two signed records that
//! prove an invite, the check every device and the server run on them, the
//! lobby's inviter list, and the safety number.
//!
//! A proof travels in the authenticated data of the commit that adds the
//! newcomer, so its check is part of the group's agreed state: every member
//! must reach the same answer. [`check_proof`] therefore takes only what all of
//! them hold at the commit's epoch. The clock and what one device remembers
//! belong to [`check_before_adding`], which only the adding device runs.

use std::collections::{BTreeMap, BTreeSet};

use data_encoding::{BASE32_NOPAD, BASE64URL_NOPAD};
use ed25519_dalek::{Signer, SigningKey};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::device_identity::{
    CertificateError, DEVICE_ID_LEN, DeviceCredential, ED25519_PUBLIC_KEY_LEN,
    ED25519_SIGNATURE_LEN, INVITE_TTL,
};
use crate::group_membership::{
    CommitAuthorityError, Committer, Proposal, ProposalKind, ProposalSender, check_commit_authority,
};
use crate::invite_verified_identity::{
    PIN_FINGERPRINT_BYTES, normalize_typed_fingerprint, put_len_prefixed,
    verify_device_certificate_like,
};

/// Bytes of an invite secret (Invites are authorized by an admin's device).
pub const INVITE_SECRET_LEN: usize = 16;
/// Characters of an invite secret on paper, ungrouped base32.
pub const PAPER_SECRET_CHARS: usize = 26;

/// HKDF label of the Ed25519 invite key.
pub const INVITE_KEY_LABEL: &[u8] = b"vyajena2-invite-key-v1";
/// HKDF label of the invite code.
pub const INVITE_CODE_LABEL: &[u8] = b"vyajena2-invite-code-v1";
/// Signing context of an [`InviteAuthorization`].
pub const AUTHORIZATION_CONTEXT: &[u8] = b"vyajena2-invite-authorization-v1";
/// Signing context of an [`InviteClaim`].
pub const CLAIM_CONTEXT: &[u8] = b"vyajena2-invite-claim-v1";
/// Hash context of a safety number.
pub const SAFETY_NUMBER_CONTEXT: &[u8] = b"vyajena2-safety-number-v1";
/// Hash context of the paper fingerprint over the TLS pin and the owner.
pub const PAPER_FINGERPRINT_CONTEXT: &[u8] = b"vyajena2-paper-fingerprint-v1";

/// The most bytes of an encoded [`InviteProof`]; a longer one is not parsed.
pub const MAX_PROOF_BYTES: usize = 4096;

/// MLS extension type of the lobby's inviter list (The lobby names who may
/// invite). Its `extension_data` is [`InviterList::encode`].
pub const INVITER_LIST_EXTENSION_TYPE: u16 = 0xF0AC;

/// How long the server waits for one lobby device to let a newcomer in before it
/// asks the next (Any member's device lets in an invited person).
pub const OFFER_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// The secret an invite carries. It never reaches the server; the code and the
/// invite key derived from it do.
#[derive(Clone, PartialEq, Eq)]
pub struct InviteSecret(Zeroizing<[u8; INVITE_SECRET_LEN]>);

impl std::fmt::Debug for InviteSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InviteSecret(..)")
    }
}

impl InviteSecret {
    /// A secret from random or stored bytes.
    pub fn from_bytes(bytes: [u8; INVITE_SECRET_LEN]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The bytes, for the invite payload and the inviting device's own store.
    pub fn as_bytes(&self) -> &[u8; INVITE_SECRET_LEN] {
        &self.0
    }

    fn derive<const N: usize>(&self, label: &[u8]) -> Zeroizing<[u8; N]> {
        let mut out = Zeroizing::new([0u8; N]);
        Hkdf::<Sha256>::new(None, self.as_bytes())
            .expand(label, out.as_mut())
            .expect("the output is far below the HKDF limit");
        out
    }

    /// The key that signs the [`InviteClaim`].
    pub fn invite_key(&self) -> SigningKey {
        SigningKey::from_bytes(&self.derive(INVITE_KEY_LABEL))
    }

    /// The public half, named in the [`InviteAuthorization`].
    pub fn invite_public_key(&self) -> [u8; ED25519_PUBLIC_KEY_LEN] {
        self.invite_key().verifying_key().to_bytes()
    }

    /// The code the server knows the invite by, in the form its own codes have.
    pub fn code(&self) -> String {
        BASE64URL_NOPAD.encode(self.derive::<16>(INVITE_CODE_LABEL).as_ref())
    }

    /// The secret as typed from paper: base32 in hyphenated groups of four
    /// (Paper invite is typeable and preserves pinned TLS).
    pub fn to_paper(&self) -> String {
        grouped(&BASE32_NOPAD.encode(self.as_bytes()))
    }

    /// Reads a typed secret, forgiving case, spacing and look-alike digits.
    pub fn from_paper(typed: &str) -> Option<Self> {
        let typed = Zeroizing::new(normalize_typed_fingerprint(typed));
        let bytes = Zeroizing::new(BASE32_NOPAD.decode(typed.as_bytes()).ok()?);
        Some(Self::from_bytes(bytes.as_slice().try_into().ok()?))
    }
}

fn grouped(text: &str) -> String {
    text.as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("-")
}

/// Why bytes are not a proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the invite proof does not decode")]
pub struct MalformedProof;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], MalformedProof> {
        let (head, rest) = self.0.split_at_checked(len).ok_or(MalformedProof)?;
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], MalformedProof> {
        self.take(N)?.try_into().map_err(|_| MalformedProof)
    }

    fn prefixed(&mut self) -> Result<&'a [u8], MalformedProof> {
        let len = u32::from_be_bytes(self.array()?);
        self.take(usize::try_from(len).map_err(|_| MalformedProof)?)
    }

    fn prefixed_array<const N: usize>(&mut self) -> Result<[u8; N], MalformedProof> {
        self.prefixed()?.try_into().map_err(|_| MalformedProof)
    }

    fn text(&mut self) -> Result<String, MalformedProof> {
        String::from_utf8(self.prefixed()?.to_vec()).map_err(|_| MalformedProof)
    }

    fn end(&self) -> Result<(), MalformedProof> {
        self.0.is_empty().then_some(()).ok_or(MalformedProof)
    }
}

/// What an inviting device signs with its MLS signature key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteAuthorization {
    /// The server the invite is for.
    pub server_id: String,
    /// The MLS group id of its lobby.
    pub lobby_group_id: Vec<u8>,
    /// The inviter, `<username>@<server_id>`.
    pub inviter: String,
    /// The device that signs.
    pub inviter_device_id: [u8; DEVICE_ID_LEN],
    /// Who is invited, `<username>@<server_id>`.
    pub invited: String,
    /// The public half of the key that signs the claim.
    pub invite_public_key: [u8; ED25519_PUBLIC_KEY_LEN],
    /// Unix milliseconds.
    pub created_at: u64,
    /// Unix milliseconds, at most [`INVITE_TTL`] after `created_at`.
    pub expires_at: u64,
}

impl InviteAuthorization {
    fn body(&self) -> Vec<u8> {
        let mut out = AUTHORIZATION_CONTEXT.to_vec();
        put_len_prefixed(&mut out, self.server_id.as_bytes());
        put_len_prefixed(&mut out, &self.lobby_group_id);
        put_len_prefixed(&mut out, self.inviter.as_bytes());
        put_len_prefixed(&mut out, &self.inviter_device_id);
        put_len_prefixed(&mut out, self.invited.as_bytes());
        put_len_prefixed(&mut out, &self.invite_public_key);
        out.extend_from_slice(&self.created_at.to_be_bytes());
        out.extend_from_slice(&self.expires_at.to_be_bytes());
        out
    }

    fn parse(body: &[u8]) -> Result<Self, MalformedProof> {
        let mut reader = Reader(
            body.strip_prefix(AUTHORIZATION_CONTEXT)
                .ok_or(MalformedProof)?,
        );
        let parsed = Self {
            server_id: reader.text()?,
            lobby_group_id: reader.prefixed()?.to_vec(),
            inviter: reader.text()?,
            inviter_device_id: reader.prefixed_array()?,
            invited: reader.text()?,
            invite_public_key: reader.prefixed_array()?,
            created_at: u64::from_be_bytes(reader.array()?),
            expires_at: u64::from_be_bytes(reader.array()?),
        };
        reader.end()?;
        Ok(parsed)
    }
}

/// What the joining device signs with the invite key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteClaim {
    /// [`SignedAuthorization::digest`] of the authorization it answers.
    pub authorization_digest: [u8; 32],
    /// The joiner, `<username>@<server_id>`.
    pub user: String,
    /// The joiner's identity public key.
    pub identity_public_key: [u8; ED25519_PUBLIC_KEY_LEN],
    /// The joiner's device.
    pub device_id: [u8; DEVICE_ID_LEN],
}

impl InviteClaim {
    fn body(&self) -> Vec<u8> {
        let mut out = CLAIM_CONTEXT.to_vec();
        put_len_prefixed(&mut out, &self.authorization_digest);
        put_len_prefixed(&mut out, self.user.as_bytes());
        put_len_prefixed(&mut out, &self.identity_public_key);
        put_len_prefixed(&mut out, &self.device_id);
        out
    }

    fn parse(body: &[u8]) -> Result<Self, MalformedProof> {
        let mut reader = Reader(body.strip_prefix(CLAIM_CONTEXT).ok_or(MalformedProof)?);
        let parsed = Self {
            authorization_digest: reader.prefixed_array()?,
            user: reader.text()?,
            identity_public_key: reader.prefixed_array()?,
            device_id: reader.prefixed_array()?,
        };
        reader.end()?;
        Ok(parsed)
    }
}

fn split_signed(bytes: &[u8]) -> Result<(&[u8], [u8; ED25519_SIGNATURE_LEN]), MalformedProof> {
    if bytes.len() > MAX_PROOF_BYTES {
        return Err(MalformedProof);
    }
    bytes
        .split_last_chunk()
        .map(|(body, signature)| (body, *signature))
        .ok_or(MalformedProof)
}

/// An authorization with its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedAuthorization {
    fields: InviteAuthorization,
    signature: [u8; ED25519_SIGNATURE_LEN],
}

impl SignedAuthorization {
    /// Signs `fields` through `sign`, which holds the device's MLS signature key.
    pub fn sign<E>(
        fields: InviteAuthorization,
        sign: impl FnOnce(&[u8]) -> Result<[u8; ED25519_SIGNATURE_LEN], E>,
    ) -> Result<Self, E> {
        let signature = sign(&fields.body())?;
        Ok(Self { fields, signature })
    }

    /// What it says. Nothing here is checked until [`check_proof`].
    pub fn fields(&self) -> &InviteAuthorization {
        &self.fields
    }

    /// The bytes the wire carries: the signed body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.fields.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads [`Self::to_bytes`]; every record has exactly one encoding.
    pub fn parse(bytes: &[u8]) -> Result<Self, MalformedProof> {
        let (body, signature) = split_signed(bytes)?;
        Ok(Self {
            fields: InviteAuthorization::parse(body)?,
            signature,
        })
    }

    /// The digest a claim names.
    pub fn digest(&self) -> [u8; 32] {
        Sha256::digest(self.to_bytes()).into()
    }
}

/// A claim with its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedClaim {
    fields: InviteClaim,
    signature: [u8; ED25519_SIGNATURE_LEN],
}

impl SignedClaim {
    /// Signs `fields` with the invite key of `secret`.
    pub fn sign(fields: InviteClaim, secret: &InviteSecret) -> Self {
        let signature = secret.invite_key().sign(&fields.body()).to_bytes();
        Self { fields, signature }
    }

    /// What it says. Nothing here is checked until [`check_proof`].
    pub fn fields(&self) -> &InviteClaim {
        &self.fields
    }

    /// The bytes the wire carries: the signed body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.fields.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads [`Self::to_bytes`]; every record has exactly one encoding.
    pub fn parse(bytes: &[u8]) -> Result<Self, MalformedProof> {
        let (body, signature) = split_signed(bytes)?;
        Ok(Self {
            fields: InviteClaim::parse(body)?,
            signature,
        })
    }
}

/// Both records, as the commit that adds the newcomer carries them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteProof {
    /// Signed by the inviting device.
    pub authorization: SignedAuthorization,
    /// Signed with the invite key.
    pub claim: SignedClaim,
}

impl InviteProof {
    /// The authenticated data of the adding commit.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_len_prefixed(&mut out, &self.authorization.to_bytes());
        put_len_prefixed(&mut out, &self.claim.to_bytes());
        out
    }

    /// Reads [`Self::to_bytes`].
    pub fn parse(bytes: &[u8]) -> Result<Self, MalformedProof> {
        if bytes.len() > MAX_PROOF_BYTES {
            return Err(MalformedProof);
        }
        let mut reader = Reader(bytes);
        let parsed = Self {
            authorization: SignedAuthorization::parse(reader.prefixed()?)?,
            claim: SignedClaim::parse(reader.prefixed()?)?,
        };
        reader.end()?;
        Ok(parsed)
    }
}

/// The lobby at the epoch a commit builds on: only what every member holds.
#[derive(Debug, Clone, Copy)]
pub struct LobbyState<'a> {
    /// The server the lobby is on.
    pub server_id: &'a str,
    /// Its MLS group id.
    pub group_id: &'a [u8],
    /// The lobby's admin set (`0xF0A1`).
    pub admins: &'a [String],
    /// The inviter list, or `None` while the lobby carries none.
    pub inviters: Option<&'a InviterList>,
    /// The credentials of all leaves.
    pub members: &'a [DeviceCredential],
    /// The credentials of the devices on the lobby's paused list.
    pub paused: &'a [DeviceCredential],
}

/// Why a proof lets nobody in (Every device checks the proof itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProofError {
    /// The authorization is for another server or lobby.
    #[error("the invite is for another lobby")]
    OtherLobby,
    /// Its lifetime is empty, negative or longer than [`INVITE_TTL`].
    #[error("the invite's lifetime is not valid")]
    Lifetime,
    /// The inviting device has no leaf in the lobby.
    #[error("the inviting device is not in the lobby")]
    UnknownInviter,
    /// The inviter is neither a lobby admin nor on the inviter list.
    #[error("the inviter may not invite")]
    InviterNotAllowed,
    /// The authorization's signature does not verify.
    #[error("the invite's signature is not valid")]
    AuthorizationSignature,
    /// The claim answers another authorization.
    #[error("the claim is for another invite")]
    OtherInvite,
    /// The claim's signature does not verify.
    #[error("the claim's signature is not valid")]
    ClaimSignature,
    /// The invite, the claim and the device do not name the same user.
    #[error("the invite is for another user")]
    OtherUser,
    /// The claim names another device.
    #[error("the claim is for another device")]
    OtherDevice,
    /// The device is not certified by the identity key the claim names.
    #[error("the claim is for another identity key")]
    OtherIdentityKey,
    /// The user left the lobby after the invite was made.
    #[error("the invited person was removed since")]
    RemovedSince,
    /// The user is in the lobby under another identity key.
    #[error("the user is in the lobby under another identity key")]
    KeyConflict,
}

/// A device whose proof [`check_proof`] accepted; nothing else makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitedDevice {
    user: String,
    device_id: [u8; DEVICE_ID_LEN],
    identity_public_key: [u8; ED25519_PUBLIC_KEY_LEN],
    any_member_may_add: bool,
}

impl InvitedDevice {
    /// The user id it is certified for.
    pub fn user(&self) -> &str {
        &self.user
    }

    /// Its device id.
    pub fn device_id(&self) -> &[u8; DEVICE_ID_LEN] {
        &self.device_id
    }

    /// The identity key to pin for the user.
    pub fn identity_public_key(&self) -> &[u8; ED25519_PUBLIC_KEY_LEN] {
        &self.identity_public_key
    }
}

fn is_on(list: &[String], user: &str) -> bool {
    list.iter().any(|id| id == user)
}

/// Whether `proof` lets `newcomer` into `lobby` (Every device checks the proof
/// itself). The answer depends on nothing but its arguments, all of them shared
/// by every member, so nobody forks off the group over it.
pub fn check_proof(
    lobby: &LobbyState<'_>,
    proof: &InviteProof,
    newcomer: &DeviceCredential,
) -> Result<InvitedDevice, ProofError> {
    let invite = &proof.authorization.fields;
    let claim = &proof.claim.fields;

    if invite.server_id != lobby.server_id || invite.lobby_group_id != lobby.group_id {
        return Err(ProofError::OtherLobby);
    }
    let lifetime = invite.expires_at.checked_sub(invite.created_at);
    if !lifetime.is_some_and(|ms| ms > 0 && u128::from(ms) <= INVITE_TTL.as_millis()) {
        return Err(ProofError::Lifetime);
    }

    let inviter = lobby
        .members
        .iter()
        .find(|leaf| leaf.device_id == invite.inviter_device_id && leaf.user == invite.inviter)
        .ok_or(ProofError::UnknownInviter)?;
    if !is_on(lobby.admins, &inviter.user)
        && !lobby
            .inviters
            .is_some_and(|list| list.inviters.contains(&inviter.user))
    {
        return Err(ProofError::InviterNotAllowed);
    }
    verify_device_certificate_like(
        &inviter.mls_public_key,
        &invite.body(),
        &proof.authorization.signature,
    )
    .map_err(|_: CertificateError| ProofError::AuthorizationSignature)?;

    if claim.authorization_digest != proof.authorization.digest() {
        return Err(ProofError::OtherInvite);
    }
    verify_device_certificate_like(
        &invite.invite_public_key,
        &claim.body(),
        &proof.claim.signature,
    )
    .map_err(|_: CertificateError| ProofError::ClaimSignature)?;

    let on_this_server = newcomer
        .user
        .rsplit_once('@')
        .is_some_and(|(_, server)| server == lobby.server_id);
    if !on_this_server || invite.invited != newcomer.user || claim.user != newcomer.user {
        return Err(ProofError::OtherUser);
    }
    if claim.device_id != newcomer.device_id {
        return Err(ProofError::OtherDevice);
    }
    newcomer
        .verify(&claim.identity_public_key)
        .map_err(|_| ProofError::OtherIdentityKey)?;
    if lobby
        .inviters
        .is_some_and(|list| list.removed_since(&newcomer.user, invite.created_at))
    {
        return Err(ProofError::RemovedSince);
    }
    let conflict = lobby
        .members
        .iter()
        .chain(lobby.paused)
        .filter(|device| device.user == newcomer.user)
        .any(|device| device.verify(&claim.identity_public_key).is_err());
    if conflict {
        return Err(ProofError::KeyConflict);
    }

    Ok(InvitedDevice {
        user: newcomer.user.clone(),
        device_id: newcomer.device_id,
        identity_public_key: claim.identity_public_key,
        any_member_may_add: lobby.inviters.is_some(),
    })
}

/// What the adding device knows about an invite beyond the lobby's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdderView<'a> {
    /// Its clock, Unix milliseconds.
    pub now: u64,
    /// Whether it saw the invite revoked or replaced.
    pub revoked: bool,
    /// The identity key it saw this invite used for, if any.
    pub used_for: Option<&'a [u8]>,
    /// The identity key it has pinned for the user, if any.
    pub pinned: Option<&'a [u8]>,
}

/// Why a device does not add on a valid proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddRefusal {
    /// The invite ran out.
    #[error("the invite has expired")]
    Expired,
    /// The invite was revoked or replaced.
    #[error("the invite was revoked")]
    Revoked,
    /// The invite was used for another identity key.
    #[error("the invite was already used by somebody else")]
    UsedByAnother,
    /// Another identity key is pinned for the user.
    #[error("another identity key is pinned for this user")]
    PinnedDifferently,
}

/// The checks only the adding device makes. A device that receives the commit
/// must not refuse it for these reasons; it warns.
pub fn check_before_adding(
    proof: &InviteProof,
    invited: &InvitedDevice,
    view: &AdderView<'_>,
) -> Result<(), AddRefusal> {
    let key = invited.identity_public_key.as_slice();
    if view.used_for.is_some_and(|used| used != key) {
        return Err(AddRefusal::UsedByAnother);
    }
    if view.revoked {
        return Err(AddRefusal::Revoked);
    }
    if view.pinned.is_some_and(|pinned| pinned != key) {
        return Err(AddRefusal::PinnedDifferently);
    }
    if view.now >= proof.authorization.fields.expires_at {
        return Err(AddRefusal::Expired);
    }
    Ok(())
}

/// The lobby's commit authority rule (group-membership: Commit authority):
/// [`check_commit_authority`], and one more commit any member may send once the
/// lobby carries an inviter list: a single Add, by the committer itself, of the
/// device in `invited`. The caller passes the device it checked for that Add.
pub fn check_lobby_commit_authority(
    committer: &Committer<'_>,
    proposals: &[Proposal<'_>],
    invited: Option<&InvitedDevice>,
) -> Result<(), CommitAuthorityError> {
    if let (Some(invited), [only]) = (invited, proposals)
        && invited.any_member_may_add
        && only.sender
            == (ProposalSender::Member {
                leaf_index: committer.leaf_index,
            })
        && matches!(only.kind, ProposalKind::Add { target_user } if target_user == invited.user)
    {
        return Ok(());
    }
    check_commit_authority(committer, proposals)
}

/// The value of the lobby's [`INVITER_LIST_EXTENSION_TYPE`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviterList {
    /// Who may invite besides the lobby's admins.
    pub inviters: BTreeSet<String>,
    /// Who left the lobby and when, Unix milliseconds: an invite made for them up
    /// to then lets nobody in. An entry is needed for [`INVITE_TTL`].
    pub removed: BTreeMap<String, u64>,
}

/// Why bytes are not an inviter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the inviter list does not decode")]
pub struct MalformedInviterList;

impl From<MalformedProof> for MalformedInviterList {
    fn from(_: MalformedProof) -> Self {
        Self
    }
}

impl InviterList {
    /// Whether the lobby let `user` go at or after `created_at`.
    pub fn removed_since(&self, user: &str, created_at: u64) -> bool {
        self.removed.get(user).is_some_and(|at| *at >= created_at)
    }

    /// Records that `user` left at `at`; a later time stays.
    pub fn remove(&mut self, user: &str, at: u64) {
        let entry = self.removed.entry(user.to_owned()).or_default();
        *entry = at.max(*entry);
    }

    /// Drops what no invite is young enough for any more at `now`, with a day to
    /// spare for clocks that differ.
    pub fn forget_old(&mut self, now: u64) {
        let kept = INVITE_TTL + std::time::Duration::from_secs(24 * 3600);
        let kept = u64::try_from(kept.as_millis()).unwrap_or(u64::MAX);
        self.removed.retain(|_, at| now.saturating_sub(*at) < kept);
    }

    /// The `extension_data`: the number of inviters, their ids sorted, then every
    /// removed id, sorted, with its time.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = (self.inviters.len() as u32).to_be_bytes().to_vec();
        for inviter in &self.inviters {
            put_len_prefixed(&mut out, inviter.as_bytes());
        }
        for (user, at) in &self.removed {
            put_len_prefixed(&mut out, user.as_bytes());
            out.extend_from_slice(&at.to_be_bytes());
        }
        out
    }

    /// Reads [`Self::encode`]; every list has exactly one encoding.
    pub fn parse(data: &[u8]) -> Result<Self, MalformedInviterList> {
        let mut reader = Reader(data);
        let mut list = Self::default();
        for _ in 0..u32::from_be_bytes(reader.array()?) {
            list.inviters.insert(reader.text()?);
        }
        while reader.end().is_err() {
            let user = reader.text()?;
            list.removed
                .insert(user, u64::from_be_bytes(reader.array()?));
        }
        (list.encode() == data)
            .then_some(list)
            .ok_or(MalformedInviterList)
    }
}

/// Digits in a safety number.
pub const SAFETY_NUMBER_DIGITS: usize = 60;
/// Digits in one of its groups.
pub const SAFETY_GROUP_DIGITS: usize = 5;
/// Groups in a safety number.
pub const SAFETY_GROUPS: usize = SAFETY_NUMBER_DIGITS / SAFETY_GROUP_DIGITS;
/// Groups the admin types when comparing without a scan.
pub const TYPED_GROUPS: usize = 4;
/// Prefix of a safety number's QR content.
pub const SAFETY_QR_PREFIX: &str = "vyajena-safety-v1:";

/// The number two people compare to know they mean the same key (Safety numbers
/// can be compared).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyNumber(String);

impl SafetyNumber {
    /// The number of `user`'s `identity_public_key`: SHA-256 over both, as a
    /// big-endian integer modulo 10^60.
    pub fn new(user: &str, identity_public_key: &[u8; ED25519_PUBLIC_KEY_LEN]) -> Self {
        let mut input = SAFETY_NUMBER_CONTEXT.to_vec();
        put_len_prefixed(&mut input, user.as_bytes());
        put_len_prefixed(&mut input, identity_public_key);
        let mut digits = [0u8; SAFETY_NUMBER_DIGITS];
        for byte in Sha256::digest(&input) {
            let mut carry = u32::from(byte);
            for digit in digits.iter_mut().rev() {
                carry += u32::from(*digit) * 256;
                *digit = (carry % 10) as u8;
                carry /= 10;
            }
        }
        Self(digits.iter().map(|d| char::from(b'0' + d)).collect())
    }

    /// The groups, in reading order.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        (0..SAFETY_GROUPS).map(|i| &self.0[i * SAFETY_GROUP_DIGITS..(i + 1) * SAFETY_GROUP_DIGITS])
    }

    /// The content of its QR code.
    pub fn qr_content(&self) -> String {
        format!("{SAFETY_QR_PREFIX}{}", self.0)
    }

    /// Whether `scanned` is this number's QR content.
    pub fn matches_scan(&self, scanned: &str) -> bool {
        scanned.strip_prefix(SAFETY_QR_PREFIX) == Some(self.0.as_str())
    }

    /// Whether `typed` holds exactly the picked groups, in order.
    pub fn matches_typed(&self, picked: &PickedGroups, typed: &[String; TYPED_GROUPS]) -> bool {
        let groups: Vec<&str> = self.groups().collect();
        picked
            .0
            .iter()
            .zip(typed)
            .all(|(&index, typed)| typed.trim() == groups[index])
    }
}

/// The groups asked for in one comparison, picked at random so that a key
/// cannot be made to match them beforehand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickedGroups([usize; TYPED_GROUPS]);

impl PickedGroups {
    /// Picks distinct groups from fresh `random` numbers, in reading order.
    pub fn new(random: [u32; TYPED_GROUPS]) -> Self {
        let mut all: [usize; SAFETY_GROUPS] = std::array::from_fn(|i| i);
        for (i, random) in random.into_iter().enumerate() {
            all.swap(i, i + random as usize % (SAFETY_GROUPS - i));
        }
        let mut picked: [usize; TYPED_GROUPS] = std::array::from_fn(|i| all[i]);
        picked.sort_unstable();
        Self(picked)
    }

    /// Positions of the picked groups, counted from 0.
    pub fn positions(&self) -> [usize; TYPED_GROUPS] {
        self.0
    }
}

/// The paper fingerprint over the server's TLS pin and the owner-admin's id and
/// identity key, 16 base32 characters in groups (Paper invite is typeable and
/// preserves pinned TLS).
pub fn paper_fingerprint(
    tls_spki_sha256: &[u8; 32],
    owner: &str,
    owner_identity_public_key: &[u8; ED25519_PUBLIC_KEY_LEN],
) -> String {
    let mut input = PAPER_FINGERPRINT_CONTEXT.to_vec();
    put_len_prefixed(&mut input, tls_spki_sha256);
    put_len_prefixed(&mut input, owner.as_bytes());
    put_len_prefixed(&mut input, owner_identity_public_key);
    let digest = Sha256::digest(&input);
    grouped(&BASE32_NOPAD.encode(&digest[..PIN_FINGERPRINT_BYTES]))
}

/// Whether a `typed` fingerprint is [`paper_fingerprint`] of these values,
/// forgiving case, spacing and look-alike digits.
pub fn paper_fingerprint_matches(
    tls_spki_sha256: &[u8; 32],
    owner: &str,
    owner_identity_public_key: &[u8; ED25519_PUBLIC_KEY_LEN],
    typed: &str,
) -> bool {
    let expected = paper_fingerprint(tls_spki_sha256, owner, owner_identity_public_key);
    normalize_typed_fingerprint(typed) == normalize_typed_fingerprint(&expected)
}
