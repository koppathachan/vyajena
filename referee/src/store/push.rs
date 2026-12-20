//! game-referee: Referee keeps push registrations private. The referee's push
//! store (change `referee-game-push`, design D14): its HPKE key pairs, each
//! device's registration per game group, each user's setting and mute bits, the
//! hellos sent and each game's push cursor. All in the same 0600 file; nothing
//! here is ever logged.

use rusqlite::{OptionalExtension as _, params};

use super::{Store, StoreError};

/// The hello last sent to a game group: the referee key it named and the
/// digest of the member devices it went to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentHello {
    /// The referee key id the hello named.
    pub key_id: Vec<u8>,
    /// The member-device digest at the time.
    pub members: Vec<u8>,
}

/// One of the referee's HPKE key pairs.
#[derive(Clone, PartialEq, Eq)]
pub struct RefereeKeyRow {
    /// Its id.
    pub key_id: Vec<u8>,
    /// The X25519 public key.
    pub public_key: Vec<u8>,
    /// The X25519 private key.
    pub private_key: Vec<u8>,
    /// When it was made (Unix ms).
    pub created_at_ms: i64,
    /// When a newer key replaced it (Unix ms).
    pub retired_at_ms: Option<i64>,
}

impl std::fmt::Debug for RefereeKeyRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefereeKeyRow")
            .field("created_at_ms", &self.created_at_ms)
            .field("retired_at_ms", &self.retired_at_ms)
            .finish_non_exhaustive()
    }
}

/// One device's registration in one game group.
#[derive(Clone, PartialEq, Eq)]
pub struct PushRegistration {
    /// The game group.
    pub group_id: Vec<u8>,
    /// The registering user (the MLS sender).
    pub user: String,
    /// The registering device (the MLS sender).
    pub device: Vec<u8>,
    /// `vyajena.v1.PushPlatform`.
    pub platform: i32,
    /// The push token.
    pub token: String,
    /// The APNs topic or Android package.
    pub app_id: String,
    /// The device's game push key id.
    pub kid: Vec<u8>,
    /// The device's game push key.
    pub key: Vec<u8>,
    /// When it was stored (Unix ms).
    pub updated_at_ms: i64,
}

impl std::fmt::Debug for PushRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushRegistration")
            .field("platform", &self.platform)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// The current (not retired) key pair, if any.
    pub fn current_referee_key(&self) -> Result<Option<RefereeKeyRow>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT key_id, public_key, private_key, created_at_ms, retired_at_ms
                     FROM push_referee_keys WHERE retired_at_ms IS NULL
                     ORDER BY created_at_ms DESC LIMIT 1",
                    [],
                    key_row,
                )
                .optional()?)
        })
    }

    /// The key pair with `key_id`, current or retired.
    pub fn referee_key(&self, key_id: &[u8]) -> Result<Option<RefereeKeyRow>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT key_id, public_key, private_key, created_at_ms, retired_at_ms
                     FROM push_referee_keys WHERE key_id = ?1",
                    params![key_id],
                    key_row,
                )
                .optional()?)
        })
    }

    /// Makes `key` the current key pair: the previous one is retired at
    /// `now_ms`, and retired keys older than `grace_ms` are deleted.
    pub fn rotate_referee_key(
        &self,
        key: &RefereeKeyRow,
        now_ms: i64,
        grace_ms: i64,
    ) -> Result<(), StoreError> {
        self.db.transaction(|| {
            self.db.with(|conn| -> Result<(), StoreError> {
                conn.execute(
                    "UPDATE push_referee_keys SET retired_at_ms = ?1 WHERE retired_at_ms IS NULL",
                    params![now_ms],
                )?;
                conn.execute(
                    "DELETE FROM push_referee_keys WHERE retired_at_ms IS NOT NULL
                         AND retired_at_ms < ?1",
                    params![now_ms.saturating_sub(grace_ms)],
                )?;
                conn.execute(
                    "INSERT INTO push_referee_keys
                         (key_id, public_key, private_key, created_at_ms, retired_at_ms)
                     VALUES (?1, ?2, ?3, ?4, NULL)",
                    params![
                        key.key_id,
                        key.public_key,
                        key.private_key,
                        key.created_at_ms
                    ],
                )?;
                Ok(())
            })
        })
    }

    /// Stores (or replaces) a device's registration in a game group.
    pub fn put_registration(&self, reg: &PushRegistration) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO push_registrations
                     (group_id, user, device, platform, token, app_id, kid, key, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (group_id, user, device) DO UPDATE SET platform = ?4,
                     token = ?5, app_id = ?6, kid = ?7, key = ?8, updated_at_ms = ?9",
                params![
                    reg.group_id,
                    reg.user,
                    reg.device,
                    reg.platform,
                    reg.token,
                    reg.app_id,
                    reg.kid,
                    reg.key,
                    reg.updated_at_ms
                ],
            )?;
            Ok(())
        })
    }

    /// Every registration in a game group.
    pub fn registrations_in(&self, group_id: &[u8]) -> Result<Vec<PushRegistration>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, user, device, platform, token, app_id, kid, key, updated_at_ms
                 FROM push_registrations WHERE group_id = ?1 ORDER BY user, device",
            )?;
            let rows = stmt.query_map(params![group_id], reg_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// The game groups with at least one registration.
    pub fn registered_groups(&self) -> Result<Vec<Vec<u8>>, StoreError> {
        self.db.with(|conn| {
            let mut stmt =
                conn.prepare("SELECT DISTINCT group_id FROM push_registrations ORDER BY group_id")?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Deletes one device's registration in a game group.
    pub fn delete_registration(
        &self,
        group_id: &[u8],
        user: &str,
        device: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM push_registrations WHERE group_id = ?1 AND user = ?2 AND device = ?3",
                params![group_id, user, device],
            )?;
            Ok(())
        })
    }

    /// Deletes every registration of a device key id (a dead token), in every
    /// group.
    pub fn delete_registrations_by_kid(&self, kid: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM push_registrations WHERE kid = ?1",
                params![kid],
            )?;
            Ok(())
        })
    }

    /// Forgets a game group: its registrations, mutes, hello and cursors.
    pub fn forget_push_group(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            for table in [
                "push_registrations",
                "push_mutes",
                "push_hellos",
                "push_game_cursors",
            ] {
                conn.execute(
                    &format!("DELETE FROM {table} WHERE group_id = ?1"),
                    params![group_id],
                )?;
            }
            Ok(())
        })
    }

    /// Keeps `setting` for `user` if `set_at_ms` is newer than the stored one.
    pub fn merge_push_setting(
        &self,
        user: &str,
        setting: i32,
        set_at_ms: i64,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO push_settings (user, setting, set_at_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT (user) DO UPDATE SET setting = ?2, set_at_ms = ?3
                 WHERE ?3 > push_settings.set_at_ms",
                params![user, setting, set_at_ms],
            )?;
            Ok(())
        })
    }

    /// `user`'s setting (`vyajena.v1.GamePushSetting`), if one was registered.
    pub fn push_setting(&self, user: &str) -> Result<Option<i32>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT setting FROM push_settings WHERE user = ?1",
                    params![user],
                    |row| row.get(0),
                )
                .optional()?)
        })
    }

    /// Records whether `user` muted the game group.
    pub fn set_push_mute(
        &self,
        group_id: &[u8],
        user: &str,
        muted: bool,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO push_mutes (group_id, user, muted) VALUES (?1, ?2, ?3)
                 ON CONFLICT (group_id, user) DO UPDATE SET muted = ?3",
                params![group_id, user, muted],
            )?;
            Ok(())
        })
    }

    /// Whether `user` muted the game group.
    pub fn push_muted(&self, group_id: &[u8], user: &str) -> Result<bool, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT muted FROM push_mutes WHERE group_id = ?1 AND user = ?2",
                    params![group_id, user],
                    |row| row.get::<_, bool>(0),
                )
                .optional()?
                .unwrap_or(false))
        })
    }

    /// The hello last sent to a game group.
    pub fn push_hello(&self, group_id: &[u8]) -> Result<Option<SentHello>, StoreError> {
        self.db.with(|conn| {
            Ok(conn
                .query_row(
                    "SELECT key_id, members FROM push_hellos WHERE group_id = ?1",
                    params![group_id],
                    |row| {
                        Ok(SentHello {
                            key_id: row.get(0)?,
                            members: row.get(1)?,
                        })
                    },
                )
                .optional()?)
        })
    }

    /// Records a hello sent to a game group.
    pub fn set_push_hello(
        &self,
        group_id: &[u8],
        key_id: &[u8],
        members: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO push_hellos (group_id, key_id, members) VALUES (?1, ?2, ?3)
                 ON CONFLICT (group_id) DO UPDATE SET key_id = ?2, members = ?3",
                params![group_id, key_id, members],
            )?;
            Ok(())
        })
    }

    /// Forgets the hello sent to a game group, so the next sweep sends another.
    pub fn clear_push_hello(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM push_hellos WHERE group_id = ?1",
                params![group_id],
            )?;
            Ok(())
        })
    }

    /// The last event of a game the push policy handled, if any.
    pub fn push_cursor(&self, group_id: &[u8], game_id: &[u8]) -> Result<Option<u64>, StoreError> {
        self.db.with(|conn| {
            let seq: Option<i64> = conn
                .query_row(
                    "SELECT last_seq FROM push_game_cursors WHERE group_id = ?1 AND game_id = ?2",
                    params![group_id, game_id],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(seq.map(|s| u64::try_from(s).unwrap_or(0)))
        })
    }

    /// Records the last event of a game the push policy handled.
    pub fn set_push_cursor(
        &self,
        group_id: &[u8],
        game_id: &[u8],
        last_seq: u64,
    ) -> Result<(), StoreError> {
        let seq = i64::try_from(last_seq).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO push_game_cursors (group_id, game_id, last_seq) VALUES (?1, ?2, ?3)
                 ON CONFLICT (group_id, game_id) DO UPDATE SET last_seq = ?3",
                params![group_id, game_id, seq],
            )?;
            Ok(())
        })
    }
}

fn key_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RefereeKeyRow> {
    Ok(RefereeKeyRow {
        key_id: row.get(0)?,
        public_key: row.get(1)?,
        private_key: row.get(2)?,
        created_at_ms: row.get(3)?,
        retired_at_ms: row.get(4)?,
    })
}

fn reg_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PushRegistration> {
    Ok(PushRegistration {
        group_id: row.get(0)?,
        user: row.get(1)?,
        device: row.get(2)?,
        platform: row.get(3)?,
        token: row.get(4)?,
        app_id: row.get(5)?,
        kid: row.get(6)?,
        key: row.get(7)?,
        updated_at_ms: row.get(8)?,
    })
}
