//! invite-verified-identity client logic: minting and verifying attestations
//! and deriving a user's badge state. The paper-invite pin fingerprint and the
//! shared-secret challenge proof live in `protocol::invite_verified_identity`;
//! this module adapts them to the core's wire and store types.

use ed25519_dalek::SigningKey;
use protocol::invite_verified_identity::{
    self as vi, AttestationFields, AttestationKind, AttestationMethod, UserIdParts,
};

use crate::client::ClientError;
use crate::events::UserId;
use crate::net::{NetError, Session};
use crate::pb;
use crate::store::{CachedAttestation, Store, StoreError};

/// A user's verified-identity badge, re-derived from the cached attestation and
/// the pinned keys at read time (invite-verified-identity: Clients verify a
/// badge against the admin's pinned key and the pinned subject key). Two tiers,
/// plus the admin's intrinsic badge (D9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedState {
    /// No valid verified attestation.
    Unverified,
    /// Verified through an ordinary invite (method `INVITE`): invite-provenance.
    Invite,
    /// Verified through a shared-secret challenge (method `CHALLENGE`, stronger).
    Challenge,
    /// A later `REVOKED` attestation un-verified the subject.
    Revoked,
    /// The admin: intrinsic from the bootstrap/invite chain, with no minted
    /// attestation (D9).
    Admin,
}

/// The result of an admin verifying a joiner's challenge proof
/// (invite-verified-identity: Challenge invite binds a shared-secret answer to
/// the joiner's key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeOutcome {
    /// The proof matched the agreed answer: a `CHALLENGE` badge was minted.
    Verified,
    /// The joiner has not uploaded a proof yet; try again later.
    ProofNotUploaded,
    /// A proof was uploaded but does not match the agreed answer.
    WrongAnswer,
    /// This admin device holds no agreed answer for the user (no challenge
    /// invite, or it was created on another admin device).
    NoChallenge,
}

/// Whether `attestation` is a well-formed record signed by `signer_key`
/// (invite-verified-identity: attestations are self-verifying). Used before
/// caching a served attestation; the badge is re-verified again at display.
pub fn verifies(attestation: &CachedAttestation, signer_key: &[u8]) -> bool {
    match cached_body(attestation) {
        Some(body) => vi::verify_attestation(signer_key, &body, &attestation.signature).is_ok(),
        None => false,
    }
}

fn kind_of(code: i64) -> AttestationKind {
    match code {
        2 => AttestationKind::Revoked,
        _ => AttestationKind::VerifiedIdentity,
    }
}

fn method_of(code: i64) -> Option<AttestationMethod> {
    match code {
        1 => Some(AttestationMethod::Invite),
        2 => Some(AttestationMethod::Challenge),
        _ => None,
    }
}

/// The canonical signing body of a cached attestation, splitting each stored
/// `username@server_id`. `None` if a stored id is malformed.
fn cached_body(attestation: &CachedAttestation) -> Option<Vec<u8>> {
    let signer = UserId::parse(&attestation.signer_user_id)?;
    let subject = UserId::parse(&attestation.subject_user_id)?;
    Some(
        AttestationFields {
            signer: UserIdParts {
                username: &signer.username,
                server_id: &signer.server_id,
            },
            subject: UserIdParts {
                username: &subject.username,
                server_id: &subject.server_id,
            },
            subject_identity_key: &attestation.subject_identity_key,
            kind: kind_of(attestation.kind),
            method: method_of(attestation.method),
            issued_at: attestation.issued_at,
        }
        .body(),
    )
}

/// Derives the badge for `subject`, given the admin's user id and the admin's
/// currently pinned identity key (the caller resolves it; on the admin's own
/// device that is its own identity public key). The subject that equals the
/// admin is intrinsically `Admin`. Otherwise the cached attestation must be
/// signed by the admin, verify against the admin's current key, bind the
/// subject's currently pinned (and acknowledged) key, and not be revoked.
pub fn verified_state(
    store: &Store,
    admin: &UserId,
    admin_identity_key: &[u8],
    subject: &UserId,
) -> Result<VerifiedState, StoreError> {
    if subject == admin {
        return Ok(VerifiedState::Admin);
    }
    let Some(attestation) = store.cached_attestation(&subject.to_string())? else {
        return Ok(VerifiedState::Unverified);
    };
    if attestation.signer_user_id != admin.to_string() {
        return Ok(VerifiedState::Unverified);
    }
    // The subject's identity key must be currently pinned, acknowledged, and the
    // exact key the attestation binds (a re-key stales the badge until re-mint).
    let Some(pinned) = store.pinned_identity_key(&subject.to_string())? else {
        return Ok(VerifiedState::Unverified);
    };
    if pinned.needs_retrust() || pinned.key != attestation.subject_identity_key {
        return Ok(VerifiedState::Unverified);
    }
    // The admin signature must verify against the admin's currently pinned key.
    let Some(body) = cached_body(&attestation) else {
        return Ok(VerifiedState::Unverified);
    };
    if vi::verify_attestation(admin_identity_key, &body, &attestation.signature).is_err() {
        return Ok(VerifiedState::Unverified);
    }
    Ok(
        match (kind_of(attestation.kind), method_of(attestation.method)) {
            (AttestationKind::Revoked, _) => VerifiedState::Revoked,
            (AttestationKind::VerifiedIdentity, Some(AttestationMethod::Challenge)) => {
                VerifiedState::Challenge
            }
            (AttestationKind::VerifiedIdentity, _) => VerifiedState::Invite,
        },
    )
}

/// The identity key a badge vouches for: the owner signed it and did not revoke
/// it. `None` otherwise.
pub(crate) fn vouched_key(badge: &CachedAttestation, owner_key: &[u8]) -> Option<Vec<u8>> {
    (kind_of(badge.kind) == AttestationKind::VerifiedIdentity && verifies(badge, owner_key))
        .then(|| badge.subject_identity_key.clone())
}

/// Fetches the stored attestation of each of `users` and caches those `owner`
/// signed under the pinned identity key (invite-verified-identity: attestations
/// are stored and served self-verifying). Others are left untouched.
pub(crate) async fn refresh(
    store: &Store,
    session: &Session,
    owner: &UserId,
    users: &[UserId],
) -> Result<(), ClientError> {
    let owner_id = owner.to_string();
    let Some(pinned) = store.pinned_identity_key(&owner_id)? else {
        return Ok(());
    };
    let response = session
        .conn()
        .keys()
        .get_attestations(session.request(pb::GetAttestationsRequest {
            user_ids: users.iter().map(UserId::to_pb).collect(),
        })?)
        .await
        .map_err(NetError::from)?
        .into_inner();
    for badge in response.attestations.iter().filter_map(cached_from_pb) {
        if badge.signer_user_id == owner_id && verifies(&badge, &pinned.key) {
            store.cache_attestation(&badge)?;
        }
    }
    Ok(())
}

fn pb_kind(kind: AttestationKind) -> pb::AttestationKind {
    match kind {
        AttestationKind::VerifiedIdentity => pb::AttestationKind::VerifiedIdentity,
        AttestationKind::Revoked => pb::AttestationKind::Revoked,
    }
}

fn pb_method(method: Option<AttestationMethod>) -> pb::AttestationMethod {
    match method {
        Some(AttestationMethod::Invite) => pb::AttestationMethod::Invite,
        Some(AttestationMethod::Challenge) => pb::AttestationMethod::Challenge,
        None => pb::AttestationMethod::Unspecified,
    }
}

/// Signs an attestation with this device's identity key, returning the wire
/// message ready for `Admin.PutAttestation`.
pub fn signed_attestation(
    identity: &SigningKey,
    signer: &UserId,
    subject: &UserId,
    subject_identity_key: &[u8],
    kind: AttestationKind,
    method: Option<AttestationMethod>,
    issued_at: i64,
) -> pb::Attestation {
    let fields = AttestationFields {
        signer: UserIdParts {
            username: &signer.username,
            server_id: &signer.server_id,
        },
        subject: UserIdParts {
            username: &subject.username,
            server_id: &subject.server_id,
        },
        subject_identity_key,
        kind,
        method,
        issued_at,
    };
    let signature = vi::sign_attestation(identity, &fields.body()).to_vec();
    pb::Attestation {
        signer_user_id: Some(signer.to_pb()),
        subject_user_id: Some(subject.to_pb()),
        subject_identity_key: subject_identity_key.to_vec(),
        kind: pb_kind(kind) as i32,
        method: pb_method(method) as i32,
        issued_at,
        signature,
    }
}

/// Converts a served wire attestation into the cached store form. `None` if a
/// user id is missing.
pub fn cached_from_pb(attestation: &pb::Attestation) -> Option<CachedAttestation> {
    Some(CachedAttestation {
        signer_user_id: UserId::from_pb(attestation.signer_user_id.as_ref()?).to_string(),
        subject_user_id: UserId::from_pb(attestation.subject_user_id.as_ref()?).to_string(),
        subject_identity_key: attestation.subject_identity_key.clone(),
        kind: i64::from(attestation.kind),
        method: i64::from(attestation.method),
        issued_at: attestation.issued_at,
        signature: attestation.signature.clone(),
    })
}
