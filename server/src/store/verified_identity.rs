//! invite-verified-identity: storage for user-level attestations and the
//! shared-secret challenge (question + key-bound proof). Written by the admin
//! service (`PutAttestation`, the challenge question on `CreateInvite`) and read
//! and written by the keys service (`GetAttestations`, `GetInviteChallenge`,
//! `PutChallengeProof`), so these helpers are shared here (server-core design
//! D1). The integer `kind`/`method` codes match the `AttestationKind` /
//! `AttestationMethod` proto enum values; the handlers map to and from the wire.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::StoreError;

/// A stored attestation, in wire-code form (see the module docs for the code
/// meanings). The signer and subject are usernames on this single server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttestationRow {
    pub signer_username: String,
    pub subject_username: String,
    pub subject_identity_key: Vec<u8>,
    /// 1 = VERIFIED_IDENTITY, 2 = REVOKED.
    pub kind: i64,
    /// 0 = none, 1 = INVITE, 2 = CHALLENGE.
    pub method: i64,
    pub issued_at: i64,
    pub signature: Vec<u8>,
}

/// Stores `attestation` as the latest for its subject, keeping whichever has the
/// greater `issued_at` (invite-verified-identity: Attestations are stored and
/// served self-verifying). A record with an older `issued_at` than the stored
/// one changes nothing.
pub fn put_attestation(
    tx: &Transaction<'_>,
    attestation: &AttestationRow,
) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO attestations
             (subject_username, signer_username, subject_identity_key, kind, method, issued_at, signature)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(subject_username) DO UPDATE SET
             signer_username = excluded.signer_username,
             subject_identity_key = excluded.subject_identity_key,
             kind = excluded.kind,
             method = excluded.method,
             issued_at = excluded.issued_at,
             signature = excluded.signature
         WHERE excluded.issued_at >= attestations.issued_at",
        params![
            attestation.subject_username,
            attestation.signer_username,
            attestation.subject_identity_key,
            attestation.kind,
            attestation.method,
            attestation.issued_at,
            attestation.signature,
        ],
    )?;
    Ok(())
}

/// The stored attestations for the listed usernames (only those that have one),
/// in request order. Used by `Keys.GetAttestations`.
pub fn attestations_for(
    conn: &Connection,
    usernames: &[String],
) -> Result<Vec<AttestationRow>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT signer_username, subject_username, subject_identity_key, kind, method,
                issued_at, signature
         FROM attestations WHERE subject_username = ?1",
    )?;
    let mut out = Vec::new();
    for username in usernames {
        let row = stmt
            .query_row(params![username], |row| {
                Ok(AttestationRow {
                    signer_username: row.get(0)?,
                    subject_username: row.get(1)?,
                    subject_identity_key: row.get(2)?,
                    kind: row.get(3)?,
                    method: row.get(4)?,
                    issued_at: row.get(5)?,
                    signature: row.get(6)?,
                })
            })
            .optional()?;
        if let Some(row) = row {
            out.push(row);
        }
    }
    Ok(out)
}

/// Sets (or clears) the agreed challenge question for `username`
/// (invite-verified-identity: Challenge invite binds a shared-secret answer to
/// the joiner's key). A non-empty question upserts the row and clears any stale
/// proof (a fresh invite starts a fresh challenge); an empty question removes
/// the challenge, so an ordinary (re-)invite leaves no challenge behind.
pub fn set_challenge_question(
    tx: &Transaction<'_>,
    username: &str,
    question: &str,
) -> Result<(), StoreError> {
    if question.is_empty() {
        tx.execute(
            "DELETE FROM invite_challenges WHERE username = ?1",
            params![username],
        )?;
    } else {
        tx.execute(
            "INSERT INTO invite_challenges (username, question, proof)
             VALUES (?1, ?2, NULL)
             ON CONFLICT(username) DO UPDATE SET question = excluded.question, proof = NULL",
            params![username, question],
        )?;
    }
    Ok(())
}

/// The agreed question for `username`, if the user's invite carried one.
pub fn challenge_question(conn: &Connection, username: &str) -> Result<Option<String>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT question FROM invite_challenges WHERE username = ?1",
            params![username],
            |row| row.get(0),
        )
        .optional()?)
}

/// Stores the uploaded key-bound proof for `username`, only if the user has a
/// challenge (a stored question). Returns whether a challenge existed to store
/// it against. The server keeps only the proof, never the answer.
pub fn set_challenge_proof(
    tx: &Transaction<'_>,
    username: &str,
    proof: &[u8],
) -> Result<bool, StoreError> {
    let changed = tx.execute(
        "UPDATE invite_challenges SET proof = ?2 WHERE username = ?1",
        params![username, proof],
    )?;
    Ok(changed > 0)
}

/// The uploaded proof for `username`, if any has been uploaded. Returned only to
/// an admin caller by `Keys.GetInviteChallenge`.
pub fn challenge_proof(conn: &Connection, username: &str) -> Result<Option<Vec<u8>>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT proof FROM invite_challenges WHERE username = ?1",
            params![username],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}
