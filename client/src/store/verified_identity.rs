//! invite-verified-identity: the device's cache of admin-signed attestations
//! and (admin devices only) the agreed challenge answers. The badge itself is
//! re-derived from these plus the pinned identity keys at display time
//! (`crate::verified_identity`), so a stale or revoked record confers nothing.

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};

/// A cached attestation in wire-code form (kind: 1 = VERIFIED_IDENTITY,
/// 2 = REVOKED; method: 0 = none, 1 = INVITE, 2 = CHALLENGE). User ids are the
/// textual `username@server_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedAttestation {
    pub signer_user_id: String,
    pub subject_user_id: String,
    pub subject_identity_key: Vec<u8>,
    pub kind: i64,
    pub method: i64,
    pub issued_at: i64,
    pub signature: Vec<u8>,
}

impl Store {
    /// Caches `attestation`, replacing any held for the same subject.
    pub fn cache_attestation(&self, attestation: &CachedAttestation) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO attestations
                     (subject_user_id, signer_user_id, subject_identity_key, kind, method,
                      issued_at, signature)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(subject_user_id) DO UPDATE SET
                     signer_user_id = excluded.signer_user_id,
                     subject_identity_key = excluded.subject_identity_key,
                     kind = excluded.kind,
                     method = excluded.method,
                     issued_at = excluded.issued_at,
                     signature = excluded.signature",
                params![
                    attestation.subject_user_id,
                    attestation.signer_user_id,
                    attestation.subject_identity_key,
                    attestation.kind,
                    attestation.method,
                    attestation.issued_at,
                    attestation.signature,
                ],
            )
        })?;
        Ok(())
    }

    /// The cached attestation for `subject_user_id`, if any.
    pub fn cached_attestation(
        &self,
        subject_user_id: &str,
    ) -> Result<Option<CachedAttestation>, StoreError> {
        let row = self.db.with(|conn| {
            conn.query_row(
                "SELECT signer_user_id, subject_user_id, subject_identity_key, kind, method,
                        issued_at, signature
                 FROM attestations WHERE subject_user_id = ?1",
                params![subject_user_id],
                |row| {
                    Ok(CachedAttestation {
                        signer_user_id: row.get(0)?,
                        subject_user_id: row.get(1)?,
                        subject_identity_key: row.get(2)?,
                        kind: row.get(3)?,
                        method: row.get(4)?,
                        issued_at: row.get(5)?,
                        signature: row.get(6)?,
                    })
                },
            )
            .optional()
        })?;
        Ok(row)
    }

    /// Admin-only: stores the agreed challenge answer for `user_id`, kept
    /// locally to verify the joiner's proof. It never leaves the device.
    pub fn store_challenge_answer(&self, user_id: &str, answer: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO challenge_answers (user_id, answer) VALUES (?1, ?2)
                 ON CONFLICT(user_id) DO UPDATE SET answer = excluded.answer",
                params![user_id, answer],
            )
        })?;
        Ok(())
    }

    /// Admin-only: the agreed challenge answer for `user_id`, if the admin
    /// device created a challenge invite for them.
    pub fn challenge_answer(&self, user_id: &str) -> Result<Option<String>, StoreError> {
        let row = self.db.with(|conn| {
            conn.query_row(
                "SELECT answer FROM challenge_answers WHERE user_id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .optional()
        })?;
        Ok(row)
    }
}
