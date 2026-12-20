//! game-push: what this device keeps to register with game referees (change
//! `referee-game-push`): its push token and setting, each game group's referee
//! and accepted push key, its key ids per referee, and, on a referee's core, the
//! sealed registrations waiting for the referee daemon. No key bytes: the game
//! push keys live only in the OS key store.

use rusqlite::{OptionalExtension as _, params};

use super::{Store, StoreError};

/// This device's push token and the user's setting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GamePushState {
    /// `vyajena.v1.PushPlatform` (0 when no token is known).
    pub platform: i32,
    /// The push token ("" when none).
    pub token: String,
    /// `vyajena.v1.GamePushSetting` (0 is the default, my turn).
    pub setting: i32,
    /// When the user chose the setting, Unix milliseconds (0 never).
    pub setting_set_at_ms: i64,
}

/// One game group's game push state on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GamePushGroupRow {
    /// The group's MLS group id.
    pub group_id: Vec<u8>,
    /// Its referee's user id ("" when none).
    pub referee: String,
    /// The referee's accepted public key and key id.
    pub hello: Option<(Vec<u8>, Vec<u8>)>,
    /// The fingerprint of the last registration sent there.
    pub sent_fingerprint: Option<Vec<u8>>,
}

/// A sealed registration a referee's core received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefereeInboxItem {
    /// The row id, to take it.
    pub id: i64,
    /// The game group's MLS group id.
    pub group_id: Vec<u8>,
    /// The MLS sender's user.
    pub sender_user: String,
    /// The MLS sender's device.
    pub sender_device: Vec<u8>,
    /// The referee key it names.
    pub key_id: Vec<u8>,
    /// The HPKE encapsulated key.
    pub enc: Vec<u8>,
    /// The HPKE ciphertext.
    pub ciphertext: Vec<u8>,
}

impl Store {
    /// This device's push token and setting.
    pub fn game_push_state(&self) -> Result<GamePushState, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT platform, token, setting, setting_set_at_ms FROM game_push_state
                     WHERE id = 1",
                    [],
                    |row| {
                        Ok(GamePushState {
                            platform: row.get(0)?,
                            token: row.get(1)?,
                            setting: row.get(2)?,
                            setting_set_at_ms: row.get(3)?,
                        })
                    },
                )
                .optional()?
                .unwrap_or_default())
        })
    }

    /// Records this device's push token. Returns whether it changed.
    pub fn set_game_push_token(&self, platform: i32, token: &str) -> Result<bool, StoreError> {
        let before = self.game_push_state()?;
        if before.platform == platform && before.token == token {
            return Ok(false);
        }
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_push_state (id, platform, token) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET platform = ?1, token = ?2",
                params![platform, token],
            )?;
            Ok(true)
        })
    }

    /// Records the user's game push setting and when it was chosen.
    pub fn set_game_push_setting(&self, setting: i32, at_ms: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_push_state (id, setting, setting_set_at_ms) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET setting = ?1, setting_set_at_ms = ?2",
                params![setting, at_ms],
            )?;
            Ok(())
        })
    }

    /// One game group's game push state, if any is kept.
    pub fn game_push_group(&self, group_id: &[u8]) -> Result<Option<GamePushGroupRow>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT group_id, referee, hello_public_key, hello_key_id, sent_fingerprint
                     FROM game_push_groups WHERE group_id = ?1",
                    params![group_id],
                    group_row,
                )
                .optional()?)
        })
    }

    /// Every game group with game push state.
    pub fn game_push_groups(&self) -> Result<Vec<GamePushGroupRow>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, referee, hello_public_key, hello_key_id, sent_fingerprint
                 FROM game_push_groups ORDER BY group_id",
            )?;
            let rows = stmt.query_map([], group_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Sets a game group's referee (an admin's `GroupSettings`). A changed
    /// referee forgets the accepted key and the last registration. Returns
    /// whether it changed.
    pub fn set_group_referee(&self, group_id: &[u8], referee: &str) -> Result<bool, StoreError> {
        let before = self.game_push_group(group_id)?.unwrap_or_default();
        if before.referee == referee {
            return Ok(false);
        }
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_push_groups (group_id, referee) VALUES (?1, ?2)
                 ON CONFLICT (group_id) DO UPDATE SET referee = ?2, hello_public_key = NULL,
                     hello_key_id = NULL, sent_fingerprint = NULL",
                params![group_id, referee],
            )?;
            Ok(true)
        })
    }

    /// Records the referee's accepted push key for a group. Returns whether it
    /// changed.
    pub fn set_group_referee_key(
        &self,
        group_id: &[u8],
        public_key: &[u8],
        key_id: &[u8],
    ) -> Result<bool, StoreError> {
        let before = self.game_push_group(group_id)?.unwrap_or_default();
        if before
            .hello
            .as_ref()
            .is_some_and(|(pk, id)| pk == public_key && id == key_id)
        {
            return Ok(false);
        }
        self.db.with(|conn| {
            conn.execute(
                "UPDATE game_push_groups SET hello_public_key = ?2, hello_key_id = ?3
                 WHERE group_id = ?1",
                params![group_id, public_key, key_id],
            )?;
            Ok(true)
        })
    }

    /// Records the fingerprint of the registration just queued for a group
    /// (`None` after an unregister).
    pub fn set_game_push_sent(
        &self,
        group_id: &[u8],
        fingerprint: Option<&[u8]>,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE game_push_groups SET sent_fingerprint = ?2 WHERE group_id = ?1",
                params![group_id, fingerprint],
            )?;
            Ok(())
        })
    }

    /// This device's game push key id for `referee`, if it has one.
    pub fn game_push_kid(&self, referee: &str) -> Result<Option<Vec<u8>>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT kid FROM game_push_keys WHERE referee = ?1",
                    params![referee],
                    |row| row.get(0),
                )
                .optional()?)
        })
    }

    /// Every (referee, key id) this device holds.
    pub fn game_push_kids(&self) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
        self.db.with(|conn| {
            let mut stmt =
                conn.prepare("SELECT referee, kid FROM game_push_keys ORDER BY referee")?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Records this device's key id for `referee`.
    pub fn set_game_push_kid(&self, referee: &str, kid: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_push_keys (referee, kid) VALUES (?1, ?2)
                 ON CONFLICT (referee) DO UPDATE SET kid = ?2",
                params![referee, kid],
            )?;
            Ok(())
        })
    }

    /// Forgets every key id (after a rotation or at logout).
    pub fn clear_game_push_kids(&self) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM game_push_keys", [])?;
            Ok(())
        })
    }

    /// Keeps a sealed registration for the referee daemon.
    pub fn push_referee_inbox(&self, item: &RefereeInboxItem) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO referee_inbox
                     (group_id, sender_user, sender_device, key_id, enc, ciphertext)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    item.group_id,
                    item.sender_user,
                    item.sender_device,
                    item.key_id,
                    item.enc,
                    item.ciphertext
                ],
            )?;
            Ok(())
        })
    }

    /// The oldest `limit` sealed registrations waiting for the referee daemon.
    pub fn referee_inbox(&self, limit: usize) -> Result<Vec<RefereeInboxItem>, StoreError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, group_id, sender_user, sender_device, key_id, enc, ciphertext
                 FROM referee_inbox ORDER BY id LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], |row| {
                Ok(RefereeInboxItem {
                    id: row.get(0)?,
                    group_id: row.get(1)?,
                    sender_user: row.get(2)?,
                    sender_device: row.get(3)?,
                    key_id: row.get(4)?,
                    enc: row.get(5)?,
                    ciphertext: row.get(6)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Removes the inbox rows up to and including `id`.
    pub fn take_referee_inbox(&self, up_to: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM referee_inbox WHERE id <= ?1", params![up_to])?;
            Ok(())
        })
    }
}

fn group_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GamePushGroupRow> {
    let public_key: Option<Vec<u8>> = row.get(2)?;
    let key_id: Option<Vec<u8>> = row.get(3)?;
    Ok(GamePushGroupRow {
        group_id: row.get(0)?,
        referee: row.get(1)?,
        hello: public_key.zip(key_id),
        sent_fingerprint: row.get(4)?,
    })
}
