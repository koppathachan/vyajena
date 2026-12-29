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

/// A user's removal from a game group, at its commit's `server_seq`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Removal {
    /// The removed user.
    user: UserId,
    /// The removal commit's `server_seq` in the game group.
    server_seq: u64,
}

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
        // vyrds-games: Seats are filled with the game events. A Vyrds event
        // never reaches the Pipopipette log or its fold.
        if event.kind == content::GameKind::Vyrds {
            return self.record_vyrds_seat_event(chat, server_seq, sender_user, event);
        }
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

    /// hidden-game-groups: Removal from a game group never decides a game.
    /// Records `user`'s removal from a game group at its commit's `server_seq`,
    /// under `chat`, the chat that group's games are stored in. The fold voids
    /// any of those games `user` still takes part in at that point.
    pub fn mark_game_removal(
        &self,
        chat: i64,
        user: &str,
        server_seq: u64,
    ) -> Result<(), StoreError> {
        let seq = i64::try_from(server_seq).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_removals (chat, user, server_seq) VALUES (?1, ?2, ?3)
                 ON CONFLICT (chat, user, server_seq) DO NOTHING",
                params![chat, user, seq],
            )
        })?;
        Ok(())
    }

    /// Files the removals recorded under `from` under `to` instead
    /// (hidden-game-groups: A late link loses no game).
    pub fn move_game_removals(&self, from: i64, to: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO game_removals (chat, user, server_seq)
                 SELECT ?2, user, server_seq FROM game_removals WHERE chat = ?1
                 ON CONFLICT (chat, user, server_seq) DO NOTHING",
                params![from, to],
            )?;
            conn.execute("DELETE FROM game_removals WHERE chat = ?1", params![from])
        })?;
        Ok(())
    }

    /// Drops the game log of `chat`, whose events were recorded elsewhere.
    pub fn clear_game_events(&self, chat: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM game_events WHERE chat = ?1", params![chat])?;
            conn.execute("DELETE FROM game_exits WHERE chat = ?1", params![chat])?;
            conn.execute("DELETE FROM vyrds_tables WHERE chat = ?1", params![chat])?;
            conn.execute("DELETE FROM vyrds_behind WHERE chat = ?1", params![chat])?;
            conn.execute("DELETE FROM vyrds_requests WHERE chat = ?1", params![chat])?;
            conn.execute("DELETE FROM vyrds_results WHERE chat = ?1", params![chat])?;
            conn.execute(
                "DELETE FROM vyrds_seat_events WHERE chat = ?1",
                params![chat],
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

    /// The games in `chat` waiting on `you` (local-notifications: One unread
    /// rule): each game whose event log moved past the chat's read mark counts
    /// once while it is unfinished and `you` are on turn or can join it. One
    /// per game, never one per move; reading the chat clears it.
    pub fn games_waiting_in(&self, chat: i64, you: &UserId) -> Result<u32, StoreError> {
        let ids = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT g.game_id FROM game_events g
                 JOIN messages m ON m.server_seq = g.server_seq
                 WHERE g.chat = ?1 AND m.local_id > coalesce(
                     (SELECT read_up_to FROM chat_reads WHERE chat_id = ?1), 0)",
            )?;
            let rows = stmt.query_map(params![chat], |row| row.get::<_, Vec<u8>>(0))?;
            rows.collect::<rusqlite::Result<Vec<Vec<u8>>>>()
        })?;
        let mut waiting: u32 = 0;
        for id in ids {
            let Ok(id) = <[u8; content::GAME_ID_LEN]>::try_from(id.as_slice()) else {
                continue;
            };
            if self.game_exit(chat, &id)?.is_some() {
                continue;
            }
            let Some(game) = self.game(chat, &id)? else {
                continue;
            };
            let view = crate::games::GameView::from_game(id, &game, you);
            if !view.finished && (view.your_turn || view.you_can_join) {
                waiting = waiting.saturating_add(1);
            }
        }
        Ok(waiting)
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
        let in_game_group = self.dm_by_chat(chat)?.is_some_and(|row| row.game);
        let removals = if !in_game_group && !self.is_hidden_game(chat, game_id)? {
            void_at(&stored, u64::MAX)
        } else if let Some(channel) = self.channel_by_chat(chat)? {
            self.channel_game_removals(&channel, &stored)?
        } else {
            self.game_removals(chat)?
        };
        Ok(fold_game(&stored, &dropouts, &removals))
    }

    /// The removals that void games of `channel`: those from the channels game
    /// group, filed under the channels group's own chat for every channel
    /// (hidden-game-groups: Removal from a game group never decides a game), and
    /// the channel's archive, at its directory's place in the log or, until the
    /// server accepted that directory, after every event (channels: Archiving a
    /// channel voids its unfinished games).
    fn channel_game_removals(
        &self,
        channel: &super::ChannelRow,
        stored: &[StoredGameEvent],
    ) -> Result<Vec<Removal>, StoreError> {
        let mut removals = match self.channels_group()? {
            Some(group) => self.game_removals(group.chat)?,
            None => Vec::new(),
        };
        if channel.archived_at.is_some() {
            let at = self.channel_archive_seq(channel.chat)?.unwrap_or(u64::MAX);
            removals.extend(void_at(stored, at));
        }
        Ok(removals)
    }

    /// The channel game the user last played in, whichever channel it is in:
    /// the one whose newest event is the latest among the games they take part
    /// in. A game push names only the game group the channels share (game-push:
    /// A game push opens its game group).
    pub fn latest_channel_game_chat(&self, you: &UserId) -> Result<Option<i64>, StoreError> {
        let mut latest: Option<(u64, i64)> = None;
        for channel in self.channels()? {
            for game_id in self.games_in_chat(channel.chat)? {
                let Some(newest) = self
                    .stored_game_events(channel.chat, &game_id)?
                    .last()
                    .map(|event| event.server_seq)
                else {
                    continue;
                };
                if latest.is_some_and(|(seq, _)| seq >= newest) {
                    continue;
                }
                if self
                    .game(channel.chat, &game_id)?
                    .is_some_and(|game| game.view().players.contains(you))
                {
                    latest = Some((newest, channel.chat));
                }
            }
        }
        Ok(latest.map(|(_, chat)| chat))
    }

    /// Whether this device has an own `GameMove` for `(chat, game_id)` still
    /// sending: not yet accepted and not failed (la-pipopipette: One move in
    /// flight per game).
    pub fn own_game_move_sending(&self, chat: i64, game_id: &[u8]) -> Result<bool, StoreError> {
        self.own_game_action_sending(chat, game_id, |action| {
            matches!(action, GameAction::Move { .. })
        })
    }

    /// Whether this device has an own `GameResign` for `(chat, game_id)` still
    /// sending (no-games: An opted-out device declines invites), so it does not
    /// queue a second one.
    pub fn own_game_resign_sending(&self, chat: i64, game_id: &[u8]) -> Result<bool, StoreError> {
        self.own_game_action_sending(chat, game_id, |action| matches!(action, GameAction::Resign))
    }

    fn own_game_action_sending(
        &self,
        chat: i64,
        game_id: &[u8],
        is_action: impl Fn(&GameAction) -> bool,
    ) -> Result<bool, StoreError> {
        let contents = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT content FROM messages
                 WHERE chat_id = ?1 AND outgoing = 1 AND status = 'sending'",
            )?;
            let rows = stmt.query_map(params![chat], |row| row.get::<_, Vec<u8>>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(contents.iter().any(|content| {
            matches!(
                crate::messaging::decode(content).body,
                crate::messaging::Decoded::GameEvent(DecodedGameEvent {
                    game_id: id,
                    ref action,
                    ..
                }) if id.as_slice() == game_id && is_action(action)
            )
        }))
    }

    /// Whether the stored event at `server_seq` is the one that finished game
    /// `(chat, game_id)`: the board folded up to and including it is finished,
    /// the board folded before it is not (la-pipopipette: A finished game
    /// re-posts its result card). Drop-outs are left out, since they are not
    /// messages and so cannot carry the result card.
    pub fn game_finished_at(
        &self,
        chat: i64,
        game_id: &[u8],
        server_seq: u64,
    ) -> Result<bool, StoreError> {
        let stored = self.stored_game_events(chat, game_id)?;
        let Some(end) = stored
            .iter()
            .position(|event| event.server_seq == server_seq)
        else {
            return Ok(false);
        };
        let finished = |events: &[StoredGameEvent]| {
            fold_game(events, &[], &[]).is_some_and(|game| game.is_finished())
        };
        Ok(finished(&stored[..=end]) && !finished(&stored[..end]))
    }

    fn stored_game_events(
        &self,
        chat: i64,
        game_id: &[u8],
    ) -> Result<Vec<StoredGameEvent>, StoreError> {
        let rows = self.db.with(|conn| {
            // channels: Archiving a channel voids its unfinished games. Events
            // after the archive count for nothing.
            let mut stmt = conn.prepare(
                "SELECT server_seq, sender_user, accepted_at_ms, event FROM game_events
                 WHERE chat = ?1 AND game_id = ?2 AND server_seq <= coalesce(
                     (SELECT server_seq FROM channel_archives WHERE chat = ?1), server_seq)
                 ORDER BY server_seq",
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

    fn game_removals(&self, chat: i64) -> Result<Vec<Removal>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt =
                conn.prepare("SELECT user, server_seq FROM game_removals WHERE chat = ?1")?;
            let rows = stmt.query_map(params![chat], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<(String, i64)>>>()
        })?;
        Ok(rows
            .into_iter()
            .filter_map(|(user, seq)| {
                Some(Removal {
                    user: UserId::parse(&user)?,
                    server_seq: u64::try_from(seq).ok()?,
                })
            })
            .collect())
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
/// (D1b), the removals from a hidden game group at their place in the log, and
/// the membership drop-out overlay (OD5). Returns `None` when neither a valid
/// Start nor a reconstructable snapshot is present.
fn fold_game(
    stored: &[StoredGameEvent],
    dropouts: &[UserId],
    removals: &[Removal],
) -> Option<Game> {
    let sequenced = with_removals(stored, removals);
    let engine_events: Vec<Event> = sequenced.iter().map(|(_, event)| event.clone()).collect();
    let folded = Game::fold(&engine_events);

    // Whether we hold a complete, validated log: a defined game whose stored
    // move numbers are exactly 0..next_move_number with none missing. A repeated
    // move number (a second device or a quick second tap sent before the first
    // was accepted) is not a gap: the fold keeps the first by `server_seq` and
    // ignores the rest, the same on every device. Then the replay is
    // authoritative (anti-cheat), over any snapshot.
    let mut move_numbers: Vec<u32> = stored
        .iter()
        .filter_map(|event| match &event.action {
            GameAction::Move { move_number, .. } => Some(*move_number),
            _ => None,
        })
        .collect();
    move_numbers.sort_unstable();
    move_numbers.dedup();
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
        // Reconstruct from the snapshot just after the last gap (a newly linked
        // or re-added device, or a deleted earlier move superseded by a later
        // one), then fold every event accepted after that move through the
        // rules, so a resign, timeout or later move is never lost and a
        // repeated or out-of-turn move's snapshot is never trusted.
        match snapshot_after_gap(stored, &move_numbers) {
            Some((seq, view, move_number)) => {
                let mut game = Game::from_snapshot(&view, move_number.saturating_add(1));
                for (event_seq, engine_event) in &sequenced {
                    if *event_seq > seq {
                        game.apply(engine_event);
                    }
                }
                game
            }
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

/// Voids a game ("Cancelled") at `server_seq` unless it had already finished:
/// every user who sent one of its events is removed there. Used for a game that
/// started in a chat itself, before hidden game groups (la-pipopipette: Starting
/// a game), and for one in an archived channel (channels: Archiving a channel
/// voids its unfinished games).
fn void_at(stored: &[StoredGameEvent], server_seq: u64) -> Vec<Removal> {
    let mut users: Vec<UserId> = stored.iter().map(|event| event.sender.clone()).collect();
    users.sort();
    users.dedup();
    users
        .into_iter()
        .map(|user| Removal { user, server_seq })
        .collect()
}

/// hidden-game-groups: Removal from a game group never decides a game. The
/// stored events as engine events with their `server_seq`, and each removal
/// placed in the log by its commit's `server_seq` (after the events before it).
fn with_removals(stored: &[StoredGameEvent], removals: &[Removal]) -> Vec<(u64, Event)> {
    let mut out: Vec<(u64, Event)> = stored
        .iter()
        .map(|event| {
            (
                event.server_seq,
                Event {
                    actor: event.sender.clone(),
                    kind: event.action.to_event_kind(),
                    accepted_at_ms: event.accepted_at_ms,
                },
            )
        })
        .collect();
    for removal in removals {
        let at = out.partition_point(|(seq, _)| *seq <= removal.server_seq);
        out.insert(
            at,
            (
                removal.server_seq,
                Event {
                    actor: removal.user.clone(),
                    kind: crate::games::engine::EventKind::Removed,
                    accepted_at_ms: 0,
                },
            ),
        );
    }
    out
}

/// The snapshot a gapped log rebuilds from (la-pipopipette: Late and re-added
/// devices reconstruct from a snapshot): that of the first-accepted move with the
/// lowest move number after the last missing one, falling back to the next move
/// by (move number, `server_seq`) that carries one. Returns that move's
/// `server_seq`, its snapshot and its `move_number`. `move_numbers` is sorted
/// and deduplicated.
fn snapshot_after_gap(
    stored: &[StoredGameEvent],
    move_numbers: &[u32],
) -> Option<(u64, crate::games::engine::BoardView, u32)> {
    let anchor = move_numbers
        .windows(2)
        .rev()
        .find(|pair| pair[1] != pair[0].saturating_add(1))
        .map_or_else(|| move_numbers.first().copied(), |pair| Some(pair[1]))?;
    stored
        .iter()
        .filter_map(|event| match &event.action {
            GameAction::Move {
                move_number,
                snapshot: Some(view),
                ..
            } if *move_number >= anchor => Some((event.server_seq, view.clone(), *move_number)),
            _ => None,
        })
        .min_by_key(|(seq, _, number)| (*number, *seq))
}

/// game-push: one folded game event as the referee's push policy sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTransition {
    /// The event's `server_seq`.
    pub server_seq: u64,
    /// The sending user.
    pub mover: UserId,
    /// Whether it is a move.
    pub is_move: bool,
    /// The game before it.
    pub before: protocol::game_push::GameMoment<UserId>,
    /// The game after it.
    pub after: protocol::game_push::GameMoment<UserId>,
    /// The game's players after it.
    pub players: Vec<UserId>,
}

impl Store {
    /// game-push: The referee pushes only what each player chose. Each stored
    /// event of `(chat, game_id)` after `after_seq`, with the game folded just
    /// before and just after it (drop-outs left out: they are not messages).
    pub fn game_transitions(
        &self,
        chat: i64,
        game_id: &[u8],
        after_seq: u64,
    ) -> Result<Vec<GameTransition>, StoreError> {
        let stored = self.stored_game_events(chat, game_id)?;
        let moment = |game: Option<&Game>| protocol::game_push::GameMoment {
            on_turn: game.and_then(Game::player_on_turn),
            finished: game.is_some_and(Game::is_finished),
        };
        let mut out = Vec::new();
        for (i, event) in stored.iter().enumerate() {
            if event.server_seq <= after_seq {
                continue;
            }
            let (Some(head), Some(upto)) = (stored.get(..i), stored.get(..=i)) else {
                continue;
            };
            let before = fold_game(head, &[], &[]);
            let after = fold_game(upto, &[], &[]);
            out.push(GameTransition {
                server_seq: event.server_seq,
                mover: event.sender.clone(),
                is_move: matches!(event.action, GameAction::Move { .. }),
                before: moment(before.as_ref()),
                after: moment(after.as_ref()),
                players: after.as_ref().map(|g| g.view().players).unwrap_or_default(),
            });
        }
        Ok(out)
    }
}
