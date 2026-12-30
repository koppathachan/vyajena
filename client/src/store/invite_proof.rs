//! invite-proof: what this device keeps about invites, newcomers and the
//! identity keys it has a reason of its own to believe (change `invite-proof`).

use std::collections::BTreeMap;
use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use protocol::invite_proof::MAX_PROOF_BYTES;

use super::device_state::seq_to_sql;
use super::{Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};
use crate::events::{DeviceId, WaitingReason};

/// How many announced devices are kept: far more than wait at once, few enough
/// that the server cannot fill the phone.
pub const MAX_NEWCOMERS: u32 = 500;

/// How many bytes of held lobbies' envelopes are kept.
pub const MAX_HELD_BYTES: u32 = 50 * 1024 * 1024;

/// How many lobbies and chats are held at once.
pub const MAX_HELD_LOBBIES: usize = 100;

/// An invite this device made and nobody used yet.
#[derive(Clone, PartialEq, Eq)]
pub struct OpenInviteRow {
    /// The invite code.
    pub code: String,
    /// The user it creates.
    pub user_id: String,
    /// The public half of its invite key.
    pub invite_public_key: Vec<u8>,
    /// The encoded `InvitePayload`, the invite secret included.
    pub payload: Vec<u8>,
    /// When it runs out.
    pub expires_at: SystemTime,
}

impl std::fmt::Debug for OpenInviteRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenInviteRow")
            .field("user_id", &self.user_id)
            .finish_non_exhaustive()
    }
}

/// What this device saw happen to an invite key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviteKeyRow {
    /// The identity key that joined with it.
    pub identity_key: Option<Vec<u8>>,
    /// This device revoked the invite.
    pub revoked: bool,
}

/// A device the server announced for the lobby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewcomerRow {
    /// The device.
    pub device_id: DeviceId,
    /// Its user.
    pub user_id: String,
    /// The signed authorization it came with; empty for none.
    pub authorization: Vec<u8>,
    /// The signed claim it came with; empty for none.
    pub claim: Vec<u8>,
    /// Why it waits for the admin, if it does.
    pub reason: Option<WaitingReason>,
    /// When it was first announced.
    pub since: SystemTime,
}

/// The state of a comparison of safety numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComparisonRow {
    /// The key the user confirmed.
    pub approved_key: Option<Vec<u8>>,
    /// How often typed groups did not match.
    pub wrong_entries: u32,
}

/// A lobby held back until its admin's new key is confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLobbyRow {
    /// The lobby.
    pub group_id: Vec<u8>,
    /// The admin whose key changed.
    pub user_id: String,
    /// The new key.
    pub identity_key: Vec<u8>,
    /// Whether it is a lobby, not another chat.
    pub is_lobby: bool,
    /// The user refused it.
    pub refused: bool,
}

fn device(bytes: Vec<u8>) -> Result<DeviceId, rusqlite::Error> {
    DeviceId::try_from(bytes.as_slice()).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, 0))
}

impl Store {
    /// Keeps an invite this device made, in place of any other for its user.
    pub fn keep_open_invite(&self, invite: &OpenInviteRow) -> Result<(), StoreError> {
        self.transaction(|| {
            self.db.with(|conn| {
                conn.execute(
                    "DELETE FROM open_invites WHERE user_id = ?1",
                    params![invite.user_id],
                )?;
                conn.execute(
                    "INSERT OR REPLACE INTO open_invites
                       (code, user_id, invite_public_key, payload, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        invite.code,
                        invite.user_id,
                        invite.invite_public_key,
                        invite.payload,
                        unix_millis(invite.expires_at)
                    ],
                )
            })?;
            Ok(())
        })
    }

    /// The invites this device made that have not run out at `now`; those that
    /// have are deleted with their secret.
    pub fn open_invites(&self, now: SystemTime) -> Result<Vec<OpenInviteRow>, StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM open_invites WHERE expires_at <= ?1",
                params![unix_millis(now)],
            )?;
            let mut stmt = conn.prepare(
                "SELECT code, user_id, invite_public_key, payload, expires_at FROM open_invites",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(OpenInviteRow {
                    code: row.get(0)?,
                    user_id: row.get(1)?,
                    invite_public_key: row.get(2)?,
                    payload: row.get(3)?,
                    expires_at: from_unix_millis(row.get(4)?),
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// Deletes the open invite `code` and its secret.
    pub fn forget_open_invite(&self, code: &str) -> Result<(), StoreError> {
        self.db
            .with(|conn| conn.execute("DELETE FROM open_invites WHERE code = ?1", params![code]))?;
        Ok(())
    }

    /// Deletes the open invites for `user_id` and their secrets.
    pub fn forget_open_invites_for(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM open_invites WHERE user_id = ?1",
                params![user_id],
            )
        })?;
        Ok(())
    }

    /// Records that this device revoked the invite with this key.
    pub fn revoke_invite_key(&self, invite_public_key: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO invite_keys (invite_public_key, revoked) VALUES (?1, 1)
                 ON CONFLICT (invite_public_key) DO UPDATE SET revoked = 1",
                params![invite_public_key],
            )
        })?;
        Ok(())
    }

    /// Records the identity key that joined with an invite key. The first one
    /// stays.
    pub fn use_invite_key(
        &self,
        invite_public_key: &[u8],
        identity_key: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO invite_keys (invite_public_key, identity_key) VALUES (?1, ?2)
                 ON CONFLICT (invite_public_key)
                 DO UPDATE SET identity_key = COALESCE(identity_key, excluded.identity_key)",
                params![invite_public_key, identity_key],
            )
        })?;
        Ok(())
    }

    /// Whoever joined with `identity_key` is out: the invite keys they used let
    /// nobody in any more.
    pub fn spend_invite_keys_of(&self, identity_key: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE invite_keys SET revoked = 1 WHERE identity_key = ?1",
                params![identity_key],
            )
        })?;
        Ok(())
    }

    /// What this device saw happen to an invite key.
    pub fn invite_key(&self, invite_public_key: &[u8]) -> Result<InviteKeyRow, StoreError> {
        let row = self.db.with(|conn| {
            conn.query_row(
                "SELECT identity_key, revoked FROM invite_keys WHERE invite_public_key = ?1",
                params![invite_public_key],
                |row| {
                    Ok(InviteKeyRow {
                        identity_key: row.get(0)?,
                        revoked: row.get(1)?,
                    })
                },
            )
            .optional()
        })?;
        Ok(row.unwrap_or_default())
    }

    /// Records a device the server announced for the lobby. New records replace
    /// the old ones; an announcement without any keeps those it had. At most
    /// [`MAX_NEWCOMERS`] are kept.
    pub fn note_newcomer(
        &self,
        device_id: &DeviceId,
        user_id: &str,
        authorization: &[u8],
        claim: &[u8],
        now: SystemTime,
    ) -> Result<(), StoreError> {
        let readable = authorization.len() <= MAX_PROOF_BYTES && claim.len() <= MAX_PROOF_BYTES;
        let (authorization, claim): (&[u8], &[u8]) = if readable {
            (authorization, claim)
        } else {
            (&[], &[])
        };
        self.db.with(|conn| {
            // One nobody could decide about makes room for the next.
            conn.execute(
                "DELETE FROM newcomers WHERE device_id IN (
                     SELECT device_id FROM newcomers WHERE reason IS NULL AND device_id != ?1
                     ORDER BY since, device_id LIMIT 1)
                 AND (SELECT count(*) FROM newcomers) >= ?2
                 AND NOT EXISTS (SELECT 1 FROM newcomers WHERE device_id = ?1)",
                params![device_id.as_slice(), MAX_NEWCOMERS],
            )?;
            conn.execute(
                "INSERT INTO newcomers (device_id, user_id, authorization, claim, since)
                 SELECT ?1, ?2, ?3, ?4, ?5
                 WHERE (SELECT count(*) FROM newcomers) < ?6
                    OR EXISTS (SELECT 1 FROM newcomers WHERE device_id = ?1)
                 ON CONFLICT (device_id) DO UPDATE SET
                   user_id = excluded.user_id,
                   authorization = CASE WHEN length(excluded.claim) > 0
                     THEN excluded.authorization ELSE authorization END,
                   claim = CASE WHEN length(excluded.claim) > 0
                     THEN excluded.claim ELSE claim END",
                params![
                    device_id.as_slice(),
                    user_id,
                    authorization,
                    claim,
                    unix_millis(now),
                    MAX_NEWCOMERS
                ],
            )
        })?;
        Ok(())
    }

    /// Every announced device not in the lobby yet, oldest first.
    pub fn newcomers(&self) -> Result<Vec<NewcomerRow>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT device_id, user_id, authorization, claim, reason, since FROM newcomers
                 ORDER BY since, device_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(NewcomerRow {
                    device_id: device(row.get(0)?)?,
                    user_id: row.get(1)?,
                    authorization: row.get(2)?,
                    claim: row.get(3)?,
                    reason: row
                        .get::<_, Option<String>>(4)?
                        .map(|reason| WaitingReason::parse(&reason)),
                    since: from_unix_millis(row.get(5)?),
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// Records why an announced device waits for the admin. Returns whether that
    /// is news.
    pub fn newcomer_waits(
        &self,
        device_id: &DeviceId,
        reason: WaitingReason,
    ) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "UPDATE newcomers SET reason = ?2 WHERE device_id = ?1 AND reason IS NOT ?2",
                params![device_id.as_slice(), reason.as_str()],
            )
        })?;
        Ok(changed == 1)
    }

    /// Drops an announced device: it is in, or gone. Returns whether the admin
    /// saw it waiting.
    pub fn drop_newcomer(&self, device_id: &DeviceId) -> Result<bool, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "DELETE FROM newcomers WHERE device_id = ?1 RETURNING reason IS NOT NULL",
                    params![device_id.as_slice()],
                    |row| row.get(0),
                )
                .optional()
            })?
            .unwrap_or(false))
    }

    /// Forgets the comparison with `user_id`: they are in the lobby, or left it.
    pub fn drop_comparison(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM comparisons WHERE user_id = ?1",
                params![user_id],
            )
        })?;
        Ok(())
    }

    /// Drops every announced device of `user_id` and the comparison with them.
    /// Returns whether there was one.
    pub fn drop_newcomers_of(&self, user_id: &str) -> Result<bool, StoreError> {
        let dropped = self.db.with(|conn| {
            conn.execute(
                "DELETE FROM comparisons WHERE user_id = ?1",
                params![user_id],
            )?;
            conn.execute("DELETE FROM newcomers WHERE user_id = ?1", params![user_id])
        })?;
        Ok(dropped > 0)
    }

    /// The state of the comparison with `user_id`.
    pub fn comparison(&self, user_id: &str) -> Result<ComparisonRow, StoreError> {
        let row = self.db.with(|conn| {
            conn.query_row(
                "SELECT approved_key, wrong_entries FROM comparisons WHERE user_id = ?1",
                params![user_id],
                |row| {
                    Ok(ComparisonRow {
                        approved_key: row.get(0)?,
                        wrong_entries: row.get(1)?,
                    })
                },
            )
            .optional()
        })?;
        Ok(row.unwrap_or_default())
    }

    /// Counts a wrong entry in the comparison with `user_id`.
    pub fn comparison_failed(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO comparisons (user_id, wrong_entries) VALUES (?1, 1)
                 ON CONFLICT (user_id) DO UPDATE SET wrong_entries = wrong_entries + 1",
                params![user_id],
            )
        })?;
        Ok(())
    }

    /// The user confirmed that `key` is `user_id`'s.
    pub fn approve_key(&self, user_id: &str, key: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO comparisons (user_id, approved_key) VALUES (?1, ?2)
                 ON CONFLICT (user_id)
                 DO UPDATE SET approved_key = excluded.approved_key, wrong_entries = 0",
                params![user_id, key],
            )
        })?;
        Ok(())
    }

    /// Records that no invite with which `user_id` came into the lobby was made
    /// after `at` (Unix milliseconds).
    pub fn note_arrival(&self, user_id: &str, at: u64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO arrivals (user_id, invited_until) VALUES (?1, ?2)",
                params![user_id, i64::try_from(at).unwrap_or(i64::MAX)],
            )
        })?;
        Ok(())
    }

    /// What [`Store::note_arrival`] recorded for `user_id`; nothing for somebody
    /// who was in the lobby before invites were signed.
    pub fn arrival(&self, user_id: &str) -> Result<Option<u64>, StoreError> {
        let at: Option<i64> = self.db.with(|conn| {
            conn.query_row(
                "SELECT invited_until FROM arrivals WHERE user_id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .optional()
        })?;
        Ok(at.map(|at| u64::try_from(at).unwrap_or(0)))
    }

    /// `user_id` is out of the lobby.
    pub fn forget_arrival(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM arrivals WHERE user_id = ?1", params![user_id])
        })?;
        Ok(())
    }

    /// Records that invites made for `user_id` up to `at` (Unix milliseconds) let
    /// nobody in any more, and the lobby does not say so yet. A later time replaces
    /// an earlier one.
    pub fn owe_removal(&self, user_id: &str, at: u64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO owed_removals (user_id, removed_at) VALUES (?1, ?2)
                 ON CONFLICT (user_id)
                 DO UPDATE SET removed_at = max(removed_at, excluded.removed_at)",
                params![user_id, i64::try_from(at).unwrap_or(i64::MAX)],
            )
        })?;
        Ok(())
    }

    /// Who left the lobby without the lobby saying so yet, and when (Unix
    /// milliseconds).
    pub fn owed_removals(&self) -> Result<BTreeMap<String, u64>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT user_id, removed_at FROM owed_removals")?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                ))
            })?;
            rows.collect::<Result<BTreeMap<_, _>, _>>()
                .map_err(Into::into)
        })
    }

    /// The lobby says that `user_id` left.
    pub fn removal_recorded(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM owed_removals WHERE user_id = ?1",
                params![user_id],
            )
        })?;
        Ok(())
    }

    /// Records a badge the owner's device has to mint, or to revoke.
    pub fn owe_badge(&self, user_id: &str, revoke: bool) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO due_badges (user_id, revoke) VALUES (?1, ?2)
                 ON CONFLICT (user_id) DO UPDATE SET revoke = excluded.revoke",
                params![user_id, revoke],
            )
        })?;
        Ok(())
    }

    /// The badges the owner's device has to mint (`false`) or to revoke (`true`).
    pub fn due_badges(&self) -> Result<Vec<(String, bool)>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT user_id, revoke FROM due_badges")?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// The badge for `user_id` is settled.
    pub fn badge_done(&self, user_id: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM due_badges WHERE user_id = ?1",
                params![user_id],
            )
        })?;
        Ok(())
    }

    /// Holds the lobby `group_id` back, from its Welcome `envelope` on, until its
    /// admin's new key is confirmed. It takes the place of an older lobby of the
    /// same admin. With `is_lobby` unset it is another chat, held the same way.
    /// Returns whether the group or the key is news.
    pub fn hold_lobby(
        &self,
        group_id: &[u8],
        user_id: &str,
        key: &[u8],
        is_lobby: bool,
        server_seq: u64,
        envelope: &[u8],
    ) -> Result<bool, StoreError> {
        self.transaction(|| {
            let all = self.held_lobbies()?;
            if all.len() >= MAX_HELD_LOBBIES && !all.iter().any(|held| held.group_id == group_id) {
                return Ok(false);
            }
            let known = all.iter().any(|held| {
                held.group_id == group_id && held.user_id == user_id && held.identity_key == key
            });
            self.db.with(|conn| -> Result<(), rusqlite::Error> {
                conn.execute(
                    "DELETE FROM held_envelopes WHERE group_id = ?1 OR group_id IN
                         (SELECT group_id FROM held_lobbies
                          WHERE ?3 AND is_lobby AND user_id = ?2 AND refused = 0)",
                    params![group_id, user_id, is_lobby],
                )?;
                conn.execute(
                    "DELETE FROM held_lobbies
                     WHERE group_id = ?1
                        OR (?3 AND is_lobby AND user_id = ?2 AND refused = 0)",
                    params![group_id, user_id, is_lobby],
                )?;
                conn.execute(
                    "INSERT INTO held_lobbies (group_id, user_id, identity_key, is_lobby)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![group_id, user_id, key, is_lobby],
                )?;
                Ok(())
            })?;
            // The Welcome is kept in any case: nothing after it is of use without.
            self.db.with(|conn| {
                conn.execute(
                    "INSERT OR REPLACE INTO held_envelopes (server_seq, group_id, envelope)
                     VALUES (?1, ?2, ?3)",
                    params![seq_to_sql(server_seq), group_id, envelope],
                )
            })?;
            Ok(!known)
        })
    }

    /// Keeps an envelope of a held lobby, up to [`MAX_HELD_BYTES`] in all.
    /// What is missing after that is recovered like any missed commit.
    pub fn hold_envelope(
        &self,
        group_id: &[u8],
        server_seq: u64,
        envelope: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO held_envelopes (server_seq, group_id, envelope)
                 SELECT ?1, ?2, ?3 WHERE (SELECT coalesce(sum(length(envelope)), 0) FROM held_envelopes) + length(?3) <= ?4
                 ON CONFLICT (server_seq) DO NOTHING",
                params![
                    seq_to_sql(server_seq),
                    group_id,
                    envelope,
                    MAX_HELD_BYTES
                ],
            )
        })?;
        Ok(())
    }

    /// Whether envelopes of the lobby `group_id` are kept.
    pub fn has_held_envelopes(&self, group_id: &[u8]) -> Result<bool, StoreError> {
        self.db.with(|conn| {
            Ok(conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM held_envelopes WHERE group_id = ?1)",
                params![group_id],
                |row| row.get(0),
            )?)
        })
    }

    /// The first kept envelope of a lobby that is no longer held, encoded.
    pub fn next_released_envelope(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT envelope FROM held_envelopes
                     WHERE group_id NOT IN (SELECT group_id FROM held_lobbies)
                     ORDER BY server_seq LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .optional()?)
        })
    }

    /// The envelope was processed, unless its lobby is held again.
    pub fn drop_released_envelope(&self, server_seq: u64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM held_envelopes WHERE server_seq = ?1
                   AND group_id NOT IN (SELECT group_id FROM held_lobbies)",
                params![seq_to_sql(server_seq)],
            )
        })?;
        Ok(())
    }

    /// This device joined the lobby `group_id` from a Welcome it could follow at
    /// once: nothing of it is held any more.
    pub fn end_held_lobby(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| -> Result<(), rusqlite::Error> {
            conn.execute(
                "DELETE FROM held_envelopes WHERE group_id = ?1
                   AND group_id IN (SELECT group_id FROM held_lobbies)",
                params![group_id],
            )?;
            conn.execute(
                "DELETE FROM held_lobbies WHERE group_id = ?1",
                params![group_id],
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// The lobbies and chats held back or refused, lobbies first.
    pub fn held_lobbies(&self) -> Result<Vec<HeldLobbyRow>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, user_id, identity_key, is_lobby, refused FROM held_lobbies
                     ORDER BY is_lobby DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(HeldLobbyRow {
                    group_id: row.get(0)?,
                    user_id: row.get(1)?,
                    identity_key: row.get(2)?,
                    is_lobby: row.get(3)?,
                    refused: row.get(4)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// The kept envelopes of the lobbies held for a new key of `user_id`.
    pub fn held_envelopes_of(&self, user_id: &str) -> Result<Vec<Vec<u8>>, StoreError> {
        self.db.with(|conn| {
            let mut rows = conn.prepare(
                "SELECT envelope FROM held_envelopes WHERE group_id IN
                     (SELECT group_id FROM held_lobbies WHERE user_id = ?1 AND refused = 0)
                 ORDER BY server_seq",
            )?;
            let envelopes = rows.query_map(params![user_id], |row| row.get(0))?;
            Ok(envelopes.collect::<Result<_, _>>()?)
        })
    }

    /// The user refused the new key of `user_id`: its lobbies stay out for good.
    pub fn refuse_held_lobbies(&self, user_id: &str) -> Result<bool, StoreError> {
        self.transaction(|| {
            let changed = self.db.with(|conn| -> Result<usize, rusqlite::Error> {
                conn.execute(
                    "DELETE FROM held_envelopes WHERE group_id IN
                         (SELECT group_id FROM held_lobbies WHERE user_id = ?1)",
                    params![user_id],
                )?;
                conn.execute(
                    "UPDATE held_lobbies SET refused = 1 WHERE user_id = ?1 AND refused = 0",
                    params![user_id],
                )
            })?;
            Ok(changed > 0)
        })
    }

    /// Lets the held lobbies resting on `key` of `user_id` in: the key becomes
    /// the pinned and confirmed one.
    pub fn confirm_held_lobbies(
        &self,
        user_id: &str,
        key: &[u8],
        now: SystemTime,
    ) -> Result<(), StoreError> {
        self.transaction(|| {
            self.confirm_identity_key(user_id, key, now)?;
            self.db.with(|conn| {
                conn.execute(
                    "DELETE FROM held_lobbies WHERE user_id = ?1 AND identity_key = ?2",
                    params![user_id, key],
                )
            })?;
            Ok(())
        })
    }

    /// The user compared `user_id`'s safety number: `key` is pinned, trusted and
    /// confirmed.
    pub fn confirm_identity_key(
        &self,
        user_id: &str,
        key: &[u8],
        now: SystemTime,
    ) -> Result<(), StoreError> {
        self.transaction(|| {
            self.repin_identity_key(user_id, key, now)?;
            self.acknowledge_retrust(user_id, now)?;
            self.approve_key(user_id, key)
        })
    }
}
