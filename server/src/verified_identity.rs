//! invite-verified-identity: mapping between the wire `Attestation` and the
//! stored [`AttestationRow`], and the canonical signing body the admin device
//! and this server both derive. The server verifies every attestation's
//! signature against the admin's pinned identity key before storing it, and
//! never asserts verification on its own (invite-verified-identity:
//! Attestations are stored and served self-verifying).

use protocol::invite_verified_identity::{
    AttestationFields, AttestationKind, AttestationMethod, UserIdParts,
};
use tonic::Status;

use crate::pb;
use crate::store::verified_identity::AttestationRow;

/// Ed25519 public key length.
const ED25519_PUBLIC_KEY_LEN: usize = 32;
/// Ed25519 signature length.
const ED25519_SIGNATURE_LEN: usize = 64;

/// Validates the shape of an incoming `pb::Attestation` and converts it to a
/// stored row. Checks that the signer is the admin on this server, the subject
/// is a user on this server, the kind/method combination is valid, and the key
/// and signature lengths are right. It does NOT check the signature — that
/// needs the admin's pinned key from the database. Returns `PERMISSION_DENIED`
/// for a wrong signer, `INVALID_ARGUMENT` for a malformed record.
pub fn row_from_pb(
    attestation: &pb::Attestation,
    admin_username: &str,
    server_id: &str,
) -> Result<AttestationRow, Status> {
    let signer = attestation
        .signer_user_id
        .as_ref()
        .ok_or_else(|| Status::invalid_argument("signer_user_id is required"))?;
    let subject = attestation
        .subject_user_id
        .as_ref()
        .ok_or_else(|| Status::invalid_argument("subject_user_id is required"))?;
    if signer.server_id != server_id || signer.username != admin_username {
        return Err(Status::permission_denied("the signer is not the admin"));
    }
    if subject.server_id != server_id || subject.username.is_empty() {
        return Err(Status::invalid_argument(
            "subject_user_id is not a user of this server",
        ));
    }
    let kind = pb::AttestationKind::try_from(attestation.kind)
        .map_err(|_| Status::invalid_argument("unknown attestation kind"))?;
    let method = pb::AttestationMethod::try_from(attestation.method)
        .map_err(|_| Status::invalid_argument("unknown attestation method"))?;
    match (kind, method) {
        (pb::AttestationKind::VerifiedIdentity, pb::AttestationMethod::Invite)
        | (pb::AttestationKind::VerifiedIdentity, pb::AttestationMethod::Challenge) => {}
        (pb::AttestationKind::Revoked, pb::AttestationMethod::Unspecified) => {}
        (pb::AttestationKind::VerifiedIdentity, pb::AttestationMethod::Unspecified) => {
            return Err(Status::invalid_argument(
                "a VERIFIED_IDENTITY attestation needs a method",
            ));
        }
        (pb::AttestationKind::Revoked, _) => {
            return Err(Status::invalid_argument(
                "a REVOKED attestation carries no method",
            ));
        }
        (pb::AttestationKind::Unspecified, _) => {
            return Err(Status::invalid_argument("attestation kind is unspecified"));
        }
    }
    if attestation.subject_identity_key.len() != ED25519_PUBLIC_KEY_LEN {
        return Err(Status::invalid_argument(
            "subject_identity_key is not 32 bytes",
        ));
    }
    if attestation.signature.len() != ED25519_SIGNATURE_LEN {
        return Err(Status::invalid_argument("signature is not 64 bytes"));
    }
    Ok(AttestationRow {
        signer_username: signer.username.clone(),
        subject_username: subject.username.clone(),
        subject_identity_key: attestation.subject_identity_key.clone(),
        kind: i64::from(attestation.kind),
        method: i64::from(attestation.method),
        issued_at: attestation.issued_at,
        signature: attestation.signature.clone(),
    })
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

/// The canonical signing body for a stored row, identical to what the admin
/// device signed and to what every client re-derives to verify.
pub fn signing_body(row: &AttestationRow, server_id: &str) -> Vec<u8> {
    AttestationFields {
        signer: UserIdParts {
            username: &row.signer_username,
            server_id,
        },
        subject: UserIdParts {
            username: &row.subject_username,
            server_id,
        },
        subject_identity_key: &row.subject_identity_key,
        kind: kind_of(row.kind),
        method: method_of(row.method),
        issued_at: row.issued_at,
    }
    .body()
}

/// Rebuilds the wire `Attestation` from a stored row for `Keys.GetAttestations`.
pub fn to_pb(row: &AttestationRow, server_id: &str) -> pb::Attestation {
    pb::Attestation {
        signer_user_id: Some(pb::UserId {
            username: row.signer_username.clone(),
            server_id: server_id.to_owned(),
        }),
        subject_user_id: Some(pb::UserId {
            username: row.subject_username.clone(),
            server_id: server_id.to_owned(),
        }),
        subject_identity_key: row.subject_identity_key.clone(),
        kind: i32::try_from(row.kind).unwrap_or_default(),
        method: i32::try_from(row.method).unwrap_or_default(),
        issued_at: row.issued_at,
        signature: row.signature.clone(),
    }
}
