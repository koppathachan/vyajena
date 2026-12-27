//! game-exit: the games this device's user cleared from its screen (change
//! `clear-stuck-games`).

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::engine::step::game_exit::{ClearedAs, VyrdsFacts};
use crate::games::content::GAME_ID_LEN;

/// A game the user cleared on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameExitRow {
    /// How it was cleared.
    pub cleared: ClearedAs,
    /// The move number and the referee key id of the last sealed resignation
    /// of a Vyrds game, if one was queued.
    pub resigned: Option<(u32, Vec<u8>)>,
}

impl Store {
    /// Records that the user cleared `(chat, game_id)`. A later way of
    /// clearing it replaces an earlier one.
    pub fn set_game_exit(
        &self,
        chat: i64,
        game_id: &[u8],
        cleared: ClearedAs,
    ) -> Result<(), StoreError> {
        let kind = match cleared {
            ClearedAs::Hidden => 0,
            ClearedAs::LeftUnopened => 1,
            ClearedAs::Left => 2,
        };
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_exits (chat, game_id, kind) VALUES (?1, ?2, ?3)
                 ON CONFLICT (chat, game_id) DO UPDATE SET kind = excluded.kind",
                params![chat, game_id, kind],
            )
        })?;
        Ok(())
    }

    /// How the user cleared `(chat, game_id)`, if they did.
    pub fn game_exit(&self, chat: i64, game_id: &[u8]) -> Result<Option<GameExitRow>, StoreError> {
        let row = self.db.with(|conn| {
            conn.query_row(
                "SELECT kind, resigned_at, resigned_to FROM game_exits
                 WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<u32>>(1)?,
                        row.get::<_, Option<Vec<u8>>>(2)?,
                    ))
                },
            )
            .optional()
        })?;
        Ok(row.map(|(kind, at, to)| GameExitRow {
            cleared: match kind {
                0 => ClearedAs::Hidden,
                1 => ClearedAs::LeftUnopened,
                _ => ClearedAs::Left,
            },
            resigned: at.zip(to),
        }))
    }

    /// The Pipopipette games the user left, in every chat.
    pub fn games_left(&self) -> Result<Vec<(i64, [u8; GAME_ID_LEN])>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT chat, game_id FROM game_exits x WHERE kind = 2 AND EXISTS (
                     SELECT 1 FROM game_events g WHERE g.chat = x.chat AND g.game_id = x.game_id)",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(rows
            .into_iter()
            .filter_map(|(chat, id)| Some((chat, <[u8; GAME_ID_LEN]>::try_from(id).ok()?)))
            .collect())
    }

    /// Records that a sealed resignation of `(chat, game_id)`, made at
    /// `move_number` for the referee key `key_id`, is queued.
    pub fn set_game_resigned(
        &self,
        chat: i64,
        game_id: &[u8],
        move_number: u32,
        key_id: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE game_exits SET resigned_at = ?3, resigned_to = ?4
                 WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id, move_number, key_id],
            )
        })?;
        Ok(())
    }

    /// Puts `(chat, game_id)` back on the screen. Returns whether it had been
    /// cleared.
    pub fn drop_game_exit(&self, chat: i64, game_id: &[u8]) -> Result<bool, StoreError> {
        Ok(self.db.with(|conn| {
            conn.execute(
                "DELETE FROM game_exits WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id],
            )
        })? > 0)
    }

    /// What the exit rules read about the Vyrds game `(chat, game_id)`.
    pub fn vyrds_facts(&self, chat: i64, game_id: &[u8]) -> Result<VyrdsFacts, StoreError> {
        let table = self.vyrds_table(chat, game_id)?;
        Ok(VyrdsFacts {
            opened: table.is_some(),
            ended: table.is_some_and(|table| crate::vyrds::view::has_ended(table.newest_view())),
            cleared: self.game_exit(chat, game_id)?.map(|row| row.cleared),
        })
    }
}
