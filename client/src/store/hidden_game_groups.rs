//! hidden-game-groups on the device (change `service-class-referee`, owner O9):
//! the link from a hidden game group to its chat, the games of a chat played
//! there, and the referee this device's server offers.

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};

/// A hidden game group's id and its chat's group id.
pub type GameGroupLink = (Vec<u8>, Vec<u8>);

impl Store {
    /// Links the hidden game group `group_id` to its chat `parent_group_id`,
    /// once the link checked out or this device created the group. Returns
    /// whether it is linked so now: a parent that already has another game
    /// group, or a game group already linked to another parent, is left as it
    /// was (hidden-game-groups: Each chat has at most one hidden game group).
    pub fn link_game_group(
        &self,
        group_id: &[u8],
        parent_group_id: &[u8],
    ) -> Result<bool, StoreError> {
        self.transaction(|| {
            if let Some(linked) = self.game_group_parent(group_id)? {
                return Ok(linked == parent_group_id);
            }
            if self.game_group_of_parent(parent_group_id)?.is_some() {
                return Ok(false);
            }
            self.db.with(|conn| {
                conn.execute(
                    "INSERT INTO game_group_parent (group_id, parent_group_id) VALUES (?1, ?2)",
                    params![group_id, parent_group_id],
                )
            })?;
            tracing::info!("linked a hidden game group to its chat");
            Ok(true)
        })
    }

    /// The chat (its group id) the hidden game group `group_id` belongs to.
    pub fn game_group_parent(&self, group_id: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT parent_group_id FROM game_group_parent WHERE group_id = ?1",
                params![group_id],
                |row| row.get(0),
            )
            .optional()
        })?)
    }

    /// The hidden game group of the chat whose group id is `parent_group_id`.
    pub fn game_group_of_parent(
        &self,
        parent_group_id: &[u8],
    ) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT group_id FROM game_group_parent WHERE parent_group_id = ?1",
                params![parent_group_id],
                |row| row.get(0),
            )
            .optional()
        })?)
    }

    /// Every linked hidden game group with its chat's group id.
    pub fn game_group_links(&self) -> Result<Vec<GameGroupLink>, StoreError> {
        self.db.with(|conn| {
            let mut stmt =
                conn.prepare("SELECT group_id, parent_group_id FROM game_group_parent")?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// Records that the game `game_id` of chat `chat` is played in the chat's
    /// hidden game group.
    pub fn mark_hidden_game(&self, chat: i64, game_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO hidden_games (chat_id, game_id) VALUES (?1, ?2)",
                params![chat, game_id],
            )
        })?;
        Ok(())
    }

    /// Whether the game `game_id` of chat `chat` is played in the chat's hidden
    /// game group.
    pub fn is_hidden_game(&self, chat: i64, game_id: &[u8]) -> Result<bool, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT 1 FROM hidden_games WHERE chat_id = ?1 AND game_id = ?2",
                    params![chat, game_id],
                    |_| Ok(()),
                )
                .optional()
            })?
            .is_some())
    }

    /// Whether chat `chat` has own messages waiting to go out through its
    /// hidden game group, a resignation left out.
    pub fn has_unsent_via_game_group(&self, chat: i64) -> Result<bool, StoreError> {
        Ok(!self.game_setup_rows(chat, "sending")?.is_empty())
    }

    /// Whether chat `chat` has own game events that failed to go out through
    /// its hidden game group ("Couldn't set up the game"), a resignation left
    /// out.
    pub fn has_failed_via_game_group(&self, chat: i64) -> Result<bool, StoreError> {
        Ok(!self.game_setup_rows(chat, "failed")?.is_empty())
    }

    /// The own messages of `chat` in the state `status` that the server never
    /// got and that go through its hidden game group. A resignation clears a
    /// game and sets none up, so it is not one of them.
    fn game_setup_rows(&self, chat: i64, status: &str) -> Result<Vec<i64>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT local_id, content FROM messages
                 WHERE chat_id = ?1 AND via_game_group = 1 AND outgoing = 1
                   AND status = ?2 AND sent_epoch IS NULL",
            )?;
            let rows = stmt.query_map(params![chat, status], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(rows
            .into_iter()
            .filter(|(_, content)| !crate::messaging::is_game_resign(content))
            .map(|(id, _)| id)
            .collect())
    }

    /// Deletes the own game events of `chat` that wait for its hidden game
    /// group or failed to, resignations left out (hidden-game-groups: Games in a
    /// chat are played in its hidden game group). The server never got them, so
    /// this is local only. Returns how many.
    pub fn drop_unsent_via_game_group(&self, chat: i64) -> Result<usize, StoreError> {
        self.transaction(|| {
            let mut ids = self.game_setup_rows(chat, "sending")?;
            ids.extend(self.game_setup_rows(chat, "failed")?);
            for id in &ids {
                self.delete_unsent_own(crate::events::MessageId(*id))?;
            }
            Ok(ids.len())
        })
    }

    /// Queues the own game events of `chat` that failed to go out through its
    /// hidden game group again, as created at `now` (a fresh setup wait).
    /// Returns how many.
    pub fn retry_failed_via_game_group(
        &self,
        chat: i64,
        now: std::time::SystemTime,
    ) -> Result<usize, StoreError> {
        Ok(self.db.with(|conn| {
            conn.execute(
                "UPDATE messages SET status = 'sending', failure = NULL, created_at = ?2
                 WHERE chat_id = ?1 AND via_game_group = 1 AND outgoing = 1
                   AND status = 'failed'",
                params![chat, crate::clock::unix_millis(now)],
            )
        })?)
    }

    /// Deletes the own game events of `chat` that failed to go out through its
    /// hidden game group. They were never accepted, so this is local only.
    /// Returns how many.
    pub fn drop_failed_via_game_group(&self, chat: i64) -> Result<usize, StoreError> {
        Ok(self.db.with(|conn| {
            conn.execute(
                "DELETE FROM messages
                 WHERE chat_id = ?1 AND via_game_group = 1 AND outgoing = 1
                   AND status = 'failed'",
                params![chat],
            )
        })?)
    }

    /// Whether chat `chat` itself has own messages still sending (a hidden game
    /// group's settings go out before the games that wait for them).
    pub fn has_unsent_in(&self, chat: i64) -> Result<bool, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT 1 FROM messages
                     WHERE chat_id = ?1 AND via_game_group = 0 AND status = 'sending'
                     LIMIT 1",
                    params![chat],
                    |_| Ok(()),
                )
                .optional()
            })?
            .is_some())
    }

    /// The chats with own messages waiting to go out through their hidden game
    /// group.
    pub fn chats_waiting_for_game_group(&self) -> Result<Vec<i64>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT chat_id FROM messages
                 WHERE via_game_group = 1 AND status = 'sending' ORDER BY chat_id",
            )?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    /// service-accounts: The server offers one referee to its clients. The
    /// user id `Devices.GetSelf` last named, if any.
    pub fn offered_referee(&self) -> Result<Option<String>, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT offered_referee FROM account WHERE id = 1",
                    [],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()
            })?
            .flatten())
    }

    /// Records the referee `Devices.GetSelf` named (`None`: none).
    pub fn set_offered_referee(&self, referee: Option<&str>) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE account SET offered_referee = ?1 WHERE id = 1",
                params![referee],
            )
        })?;
        Ok(())
    }
}
