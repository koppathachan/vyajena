//! group-roster: Pseudonymous member reference (change `roster-of-record`).
//! The per-group member pseudonym `member_ref`, its signed presentation
//! `MemberRefProof`, and the server-side verification — rules the server and the
//! device core share. The server verifies a proof but never derives or inverts a
//! ref; only a device holding the user identity secret derives it (design D2a).

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::device_identity::{ED25519_PUBLIC_KEY_LEN, ED25519_SIGNATURE_LEN};

type HmacSha256 = Hmac<Sha256>;

/// Length of a `member_ref`, 16 bytes (device-identity: Per-group member
/// pseudonym).
pub const MEMBER_REF_LEN: usize = 16;

/// Domain-separation label for the `MemberRefProof` signing input.
pub const MEMBER_REF_CONTEXT: &[u8] = b"vyajena2-member-ref-v1";

/// Derives a user's per-group pseudonym from the user identity secret seed and
/// the `group_id`: `HMAC-SHA256(identity_secret, group_id)` truncated to 16
/// bytes (design D2). Deterministic for a user and group, unlinkable across
/// groups, and rotating on re-key. Only the device holding the identity secret
/// computes this; it distributes the result to the user's other devices (design
/// D2a, Option A).
pub fn member_ref(identity_secret: &[u8; 32], group_id: &[u8]) -> [u8; MEMBER_REF_LEN] {
    let mut mac =
        HmacSha256::new_from_slice(identity_secret).expect("HMAC-SHA256 accepts any key length");
    mac.update(group_id);
    let full = mac.finalize().into_bytes();
    let mut out = [0u8; MEMBER_REF_LEN];
    out.copy_from_slice(&full[..MEMBER_REF_LEN]);
    out
}

/// The bytes a `MemberRefProof` signs: `MEMBER_REF_CONTEXT || member_ref ||
/// group_id`.
pub fn member_ref_signing_input(member_ref: &[u8], group_id: &[u8]) -> Vec<u8> {
    let mut input =
        Vec::with_capacity(MEMBER_REF_CONTEXT.len() + member_ref.len() + group_id.len());
    input.extend_from_slice(MEMBER_REF_CONTEXT);
    input.extend_from_slice(member_ref);
    input.extend_from_slice(group_id);
    input
}

/// Signs a `MemberRefProof` with a device auth key (device-identity: Per-group
/// member pseudonym). Every device — the first or a linked one — signs the ref
/// it holds under its OWN key; the server checks that key against the device's
/// pinned certificate.
pub fn sign_member_ref_proof(
    device_auth_key: &SigningKey,
    member_ref: &[u8],
    group_id: &[u8],
) -> [u8; ED25519_SIGNATURE_LEN] {
    device_auth_key
        .sign(&member_ref_signing_input(member_ref, group_id))
        .to_bytes()
}

/// Why a `MemberRefProof` was refused.
#[derive(Debug, thiserror::Error)]
pub enum MemberRefProofError {
    /// `member_ref` is not [`MEMBER_REF_LEN`] bytes.
    #[error("member_ref is not {MEMBER_REF_LEN} bytes")]
    InvalidRefLength,
    /// The device auth public key does not decode to a valid Ed25519 key.
    #[error("device auth key is not valid")]
    InvalidAuthKey,
    /// The signature is not the right length.
    #[error("signature is not {ED25519_SIGNATURE_LEN} bytes")]
    InvalidSignatureLength,
    /// The signature does not verify against the device auth key.
    #[error("signature does not verify against the device auth key")]
    BadSignature,
}

/// Verifies a `MemberRefProof` signature over `member_ref || group_id` against a
/// device auth public key (group-roster: Pseudonymous member reference). Strict
/// Ed25519, as for device certificates. The server records the ref only if this
/// passes.
pub fn verify_member_ref_proof(
    auth_public_key: &[u8],
    member_ref: &[u8],
    group_id: &[u8],
    signature: &[u8],
) -> Result<(), MemberRefProofError> {
    if member_ref.len() != MEMBER_REF_LEN {
        return Err(MemberRefProofError::InvalidRefLength);
    }
    let key_bytes: &[u8; ED25519_PUBLIC_KEY_LEN] = auth_public_key
        .try_into()
        .map_err(|_| MemberRefProofError::InvalidAuthKey)?;
    let key =
        VerifyingKey::from_bytes(key_bytes).map_err(|_| MemberRefProofError::InvalidAuthKey)?;
    if key.is_weak() {
        return Err(MemberRefProofError::InvalidAuthKey);
    }
    let signature = Signature::from_slice(signature)
        .map_err(|_| MemberRefProofError::InvalidSignatureLength)?;
    key.verify_strict(&member_ref_signing_input(member_ref, group_id), &signature)
        .map_err(|_| MemberRefProofError::BadSignature)
}
