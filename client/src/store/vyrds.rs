//! vyrds-games: what the core keeps of Vyrds games (change `vyrds-games`): the
//! seat events of each game, the device key last posted in each game group and
//! the game kinds the server's referee plays.

use prost::Message;
use protocol::vyrds_games::{SeatEvent, Seats, VyrdsStart};
use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::events::UserId;
use crate::games::content::{self, DecodedGameEvent, GameAction};
use crate::pb;

impl Store {
    /// Records one `GameEvent` of kind Vyrds for `(chat, event.game_id)` at
    /// `server_seq`, from `sender_user`. Idempotent, like the Pipopipette log.
    pub(super) fn record_vyrds_seat_event(
        &self,
        chat: i64,
        server_seq: u64,
        sender_user: &str,
        event: &DecodedGameEvent,
    ) -> Result<(), StoreError> {
        let bytes = content::encode_game_event(event).encode_to_vec();
        let seq = i64::try_from(server_seq).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_seat_events (chat, game_id, server_seq, sender_user, event)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (chat, game_id, server_seq) DO UPDATE
                 SET sender_user = excluded.sender_user, event = excluded.event",
                params![chat, event.game_id.as_slice(), seq, sender_user, bytes],
            )
        })?;
        Ok(())
    }

    /// vyrds-games: Seats are filled with the game events. The seats of the
    /// Vyrds game `(chat, game_id)`: the fold of its events in `server_seq`
    /// order by the rule the referee uses too. `None` when no valid start is
    /// stored.
    pub fn vyrds_seats(
        &self,
        chat: i64,
        game_id: &[u8],
    ) -> Result<Option<Seats<UserId>>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT sender_user, event FROM vyrds_seat_events
                 WHERE chat = ?1 AND game_id = ?2 ORDER BY server_seq",
            )?;
            let rows = stmt.query_map(params![chat, game_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let events: Vec<(UserId, GameAction)> = rows
            .into_iter()
            .filter_map(|(sender, bytes)| {
                let sender = UserId::parse(&sender)?;
                let event = pb::GameEvent::decode(bytes.as_slice()).ok()?;
                Some((sender, content::decode_game_event(event)?.action))
            })
            .collect();
        Ok(Seats::fold(
            events
                .iter()
                .map(|(sender, action)| (sender, seat_event(action))),
        ))
    }

    /// Every Vyrds `game_id` in `chat`, oldest first.
    pub fn vyrds_games_in_chat(
        &self,
        chat: i64,
    ) -> Result<Vec<[u8; content::GAME_ID_LEN]>, StoreError> {
        let ids = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT game_id FROM vyrds_seat_events WHERE chat = ?1
                 GROUP BY game_id ORDER BY MIN(server_seq)",
            )?;
            let rows = stmt.query_map(params![chat], |row| row.get::<_, Vec<u8>>(0))?;
            rows.collect::<rusqlite::Result<Vec<Vec<u8>>>>()
        })?;
        Ok(ids
            .into_iter()
            .filter_map(|id| <[u8; content::GAME_ID_LEN]>::try_from(id.as_slice()).ok())
            .collect())
    }

    /// vyrds-games: A device announces its Vyrds key. The public key this
    /// device last posted in the game group `group_id`, if any.
    pub fn vyrds_key_posted(&self, group_id: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT public_key FROM vyrds_key_posts WHERE group_id = ?1",
                params![group_id],
                |row| row.get(0),
            )
            .optional()
        })?)
    }

    /// Records that `public_key` was posted in the game group `group_id`.
    pub fn set_vyrds_key_posted(
        &self,
        group_id: &[u8],
        public_key: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_key_posts (group_id, public_key) VALUES (?1, ?2)
                 ON CONFLICT (group_id) DO UPDATE SET public_key = excluded.public_key",
                params![group_id, public_key],
            )
        })?;
        Ok(())
    }

    /// Forgets the key posted in the game group `group_id`: the device was
    /// added to it again, so the key is due there again.
    pub fn clear_vyrds_key_posted(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_key_posts WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(())
    }

    /// vyrds-games: Vyrds is offered only when the referee plays it. The game
    /// kinds `Devices.GetSelf` last listed, in ascending order.
    pub fn offered_game_kinds(&self) -> Result<Vec<u32>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT kind FROM offered_game_kinds ORDER BY kind")?;
            let rows = stmt.query_map([], |row| row.get::<_, u32>(0))?;
            rows.collect::<rusqlite::Result<Vec<u32>>>()
        })?)
    }

    /// Records the game kinds `Devices.GetSelf` listed.
    pub fn set_offered_game_kinds(&self, kinds: &[u32]) -> Result<(), StoreError> {
        self.transaction(|| -> Result<(), StoreError> {
            self.db.with(|conn| {
                conn.execute("DELETE FROM offered_game_kinds", [])?;
                for kind in kinds {
                    conn.execute(
                        "INSERT INTO offered_game_kinds (kind) VALUES (?1)
                         ON CONFLICT (kind) DO NOTHING",
                        params![kind],
                    )?;
                }
                Ok::<_, rusqlite::Error>(())
            })?;
            Ok(())
        })
    }
}

/// The seat event a stored game action folds as.
fn seat_event(action: &GameAction) -> SeatEvent<'_, UserId> {
    match action {
        GameAction::Start {
            box_rows,
            box_cols,
            players,
            open_seats,
            move_timeout_ms,
        } => SeatEvent::Start(VyrdsStart {
            players,
            open_seats: *open_seats,
            box_rows: *box_rows,
            box_cols: *box_cols,
            move_timeout_ms: *move_timeout_ms,
        }),
        GameAction::Join => SeatEvent::Join,
        GameAction::Begin => SeatEvent::Begin,
        GameAction::Resign => SeatEvent::Resign,
        GameAction::Move { .. } => SeatEvent::Move,
        GameAction::Timeout => SeatEvent::Timeout,
    }
}
