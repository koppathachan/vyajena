//! la-pipopipette: the per-conversation game log and the board fold (change
//! `la-pipopipette`). Games are stored as their events, keyed by
//! `(chat, game_id)` and ordered by `server_seq` — a strict total order, no
//! tiebreak. The board is the deterministic fold of those events (the pure
//! engine), with two robustness rules from the design:
//!
//! * **Snapshot reconstruction (D1b).** A device that does not hold a game's
//!   `GameStart` or a contiguous move log rebuilds and continues from the most
//!   recent `GameMove`'s snapshot alone. A device that holds a complete,
//!   validated log trusts its own replay over any peer's snapshot.
//! * **Membership drop-out (OD5).** A user removed from the conversation or a
//!   closed DM is treated as resigning from their games there, overlaid at fold
//!   time from `game_dropouts`, with no message sent.

use prost::Message;
use rusqlite::params;

use super::{Store, StoreError};
use crate::events::UserId;
use crate::games::content::{self, DecodedGameEvent, GameAction};
use crate::games::engine::{Event, Game};
use crate::pb;

/// One stored game event, decoded, in `server_seq` order.
struct StoredGameEvent {
    server_seq: u64,
    sender: UserId,
    accepted_at_ms: i64,
    action: GameAction,
}

impl Store {
    /// Records one received or own-sent `GameEvent` for `(chat, event.game_id)`
    /// at `server_seq`, from `sender_user`. Idempotent: a redelivery at the same
    /// `(chat, game_id, server_seq)` replaces the identical row.
    pub fn record_game_event(
        &self,
        chat: i64,
        server_seq: u64,
        sender_user: &str,
        accepted_at_ms: i64,
        event: &DecodedGameEvent,
    ) -> Result<(), StoreError> {
        let bytes = content::encode_game_event(event).encode_to_vec();
        let seq = i64::try_from(server_seq).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_events (chat, game_id, server_seq, sender_user, accepted_at_ms, event)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (chat, game_id, server_seq) DO UPDATE
                 SET sender_user = excluded.sender_user,
                     accepted_at_ms = excluded.accepted_at_ms,
                     event = excluded.event",
                params![chat, event.game_id.as_slice(), seq, sender_user, accepted_at_ms, bytes],
            )
        })?;
        Ok(())
    }

    /// Marks `user` as dropped from every game in `chat` (an admin Remove or a
    /// DM close), so the fold treats them as resigned (la-pipopipette: Resigning,
    /// removal and closed conversations). No game message is sent.
    pub fn mark_game_dropout(&self, chat: i64, user: &str) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_dropouts (chat, user) VALUES (?1, ?2)
                 ON CONFLICT (chat, user) DO NOTHING",
                params![chat, user],
            )
        })?;
        Ok(())
    }

    /// Every distinct `game_id` in `chat`, oldest first (by the game's first
    /// `server_seq`), for the chat view to list its game cards.
    pub fn games_in_chat(&self, chat: i64) -> Result<Vec<[u8; content::GAME_ID_LEN]>, StoreError> {
        let ids = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT game_id FROM game_events WHERE chat = ?1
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

    /// Marks `(chat, game_id)`'s game-over as surfaced, so the notification
    /// summary leaves it out from then on (local-notifications: Game over raises
    /// a first-person notification). Idempotent.
    pub fn mark_game_notified(&self, chat: i64, game_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_notified (chat, game_id) VALUES (?1, ?2)
                 ON CONFLICT (chat, game_id) DO NOTHING",
                params![chat, game_id],
            )
        })?;
        Ok(())
    }

    /// The `game_id`s in `chat` whose game-over has already been surfaced, so the
    /// summary scan can skip them.
    pub fn games_notified_in_chat(
        &self,
        chat: i64,
    ) -> Result<Vec<[u8; content::GAME_ID_LEN]>, StoreError> {
        let ids = self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT game_id FROM game_notified WHERE chat = ?1")?;
            let rows = stmt.query_map(params![chat], |row| row.get::<_, Vec<u8>>(0))?;
            rows.collect::<rusqlite::Result<Vec<Vec<u8>>>>()
        })?;
        Ok(ids
            .into_iter()
            .filter_map(|id| <[u8; content::GAME_ID_LEN]>::try_from(id.as_slice()).ok())
            .collect())
    }

    /// The current board of `(chat, game_id)` as the engine computes it, or
    /// `None` when no game is known or it cannot be reconstructed. Applies the
    /// snapshot-reconstruction and membership-drop-out rules.
    pub fn game(&self, chat: i64, game_id: &[u8]) -> Result<Option<Game>, StoreError> {
        let stored = self.stored_game_events(chat, game_id)?;
        if stored.is_empty() {
            return Ok(None);
        }
        let dropouts = self.game_dropouts(chat)?;
        Ok(fold_game(&stored, &dropouts))
    }

    fn stored_game_events(
        &self,
        chat: i64,
        game_id: &[u8],
    ) -> Result<Vec<StoredGameEvent>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT server_seq, sender_user, accepted_at_ms, event FROM game_events
                 WHERE chat = ?1 AND game_id = ?2 ORDER BY server_seq",
            )?;
            let rows = stmt.query_map(params![chat, game_id], |row| {
                let seq: i64 = row.get(0)?;
                let sender: String = row.get(1)?;
                let accepted_at_ms: i64 = row.get(2)?;
                let event: Vec<u8> = row.get(3)?;
                Ok((seq, sender, accepted_at_ms, event))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut events = Vec::with_capacity(rows.len());
        for (seq, sender, accepted_at_ms, bytes) in rows {
            let Some(sender) = UserId::parse(&sender) else {
                continue;
            };
            let Ok(pb_event) = pb::GameEvent::decode(bytes.as_slice()) else {
                continue;
            };
            let Some(decoded) = content::decode_game_event(pb_event) else {
                continue;
            };
            events.push(StoredGameEvent {
                server_seq: u64::try_from(seq).unwrap_or(0),
                sender,
                accepted_at_ms,
                action: decoded.action,
            });
        }
        Ok(events)
    }

    fn game_dropouts(&self, chat: i64) -> Result<Vec<UserId>, StoreError> {
        let users = self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT user FROM game_dropouts WHERE chat = ?1")?;
            let rows = stmt.query_map(params![chat], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()
        })?;
        Ok(users.iter().filter_map(|u| UserId::parse(u)).collect())
    }
}

/// Folds stored events into the current board, applying snapshot reconstruction
/// (D1b) and the membership drop-out overlay (OD5). Returns `None` when neither a
/// valid Start nor a reconstructable snapshot is present.
fn fold_game(stored: &[StoredGameEvent], dropouts: &[UserId]) -> Option<Game> {
    let engine_events: Vec<Event> = stored
        .iter()
        .map(|event| Event {
            actor: event.sender.clone(),
            kind: event.action.to_event_kind(),
            accepted_at_ms: event.accepted_at_ms,
        })
        .collect();
    let folded = Game::fold(&engine_events);

    // Whether we hold a complete, validated log: a defined game whose stored
    // moves are a contiguous run 0..next_move_number with none dropped from the
    // fold. Then the replay is authoritative (anti-cheat), over any snapshot.
    let move_numbers: Vec<u32> = stored
        .iter()
        .filter_map(|event| match &event.action {
            GameAction::Move { move_number, .. } => Some(*move_number),
            _ => None,
        })
        .collect();
    let contiguous = move_numbers
        .iter()
        .enumerate()
        .all(|(i, number)| u32::try_from(i).map(|i| i == *number).unwrap_or(false));
    let complete_log = folded.is_defined()
        && contiguous
        && folded.next_move_number() as usize == move_numbers.len();

    let mut game = if complete_log {
        folded
    } else {
        // Reconstruct from the latest move's snapshot alone (a newly linked or
        // re-added device, or a deleted earlier move superseded by a later one).
        match latest_snapshot(stored) {
            Some((view, move_number)) => Game::from_snapshot(&view, move_number.saturating_add(1)),
            None if folded.is_defined() => folded,
            None => return None,
        }
    };

    for user in dropouts {
        game.apply(&Event {
            actor: user.clone(),
            kind: crate::games::engine::EventKind::Resign,
            // A synthetic drop-out carries no accept time; it never drives the
            // move clock (it is a resignation, not a timeout).
            accepted_at_ms: 0,
        });
    }
    Some(game)
}

/// The board snapshot of the stored move with the greatest `server_seq` that
/// carries one, and that move's `move_number`.
fn latest_snapshot(stored: &[StoredGameEvent]) -> Option<(crate::games::engine::BoardView, u32)> {
    stored
        .iter()
        .filter_map(|event| match &event.action {
            GameAction::Move {
                move_number,
                snapshot: Some(view),
                ..
            } => Some((event.server_seq, view.clone(), *move_number)),
            _ => None,
        })
        .max_by_key(|(seq, _, _)| *seq)
        .map(|(_, view, number)| (view, number))
}
