//! vyrds-games: what the core keeps of Vyrds games (change `vyrds-games`): the
//! seat events of each game, the device key last posted in each game group and
//! the game kinds the server's referee plays.

use prost::Message;
use protocol::vyrds_games::{SeatEvent, Seats, VyrdsStart};
use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::engine::step::vyrds::Table;
use crate::events::UserId;
use crate::games::content::{self, DecodedGameEvent, GameAction};
use crate::pb;
use crate::vyrds::seal::SealedRequest;

/// The Vyrds device key a device last posted in a game group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyrdsKeyPost {
    /// The public key it posted.
    pub public_key: Vec<u8>,
    /// The referee key id the group had then.
    pub referee_key_id: Vec<u8>,
}

impl VyrdsKeyPost {
    /// The posted key and the referee key id, as the key rule reads them.
    pub fn as_parts(&self) -> (&[u8], &[u8]) {
        (&self.public_key, &self.referee_key_id)
    }
}

/// A request this device sent to the referee and has no answer to yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyrdsRequestRow {
    /// The request's random id.
    pub request_id: Vec<u8>,
    /// The number of accepted moves the game had when it was sent.
    pub move_number: u32,
    /// A move, as opposed to a sync request.
    pub is_move: bool,
}

/// What a row of a referee's Vyrds inbox holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VyrdsInboxBody {
    /// A `VyrdsDeviceKey`: the sender's HPKE public key.
    DeviceKey(Vec<u8>),
    /// A `VyrdsToReferee`.
    Request(SealedRequest),
}

/// A Vyrds body a referee's core received, with its MLS sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyrdsInboxItem {
    /// The row id, to take it.
    pub id: i64,
    /// The game group's MLS group id.
    pub group_id: Vec<u8>,
    /// The MLS sender's user.
    pub sender_user: String,
    /// The MLS sender's device.
    pub sender_device: Vec<u8>,
    /// What was sent.
    pub body: VyrdsInboxBody,
}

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
    /// device last posted in the game group `group_id` and the referee key id
    /// the group had then, if any.
    pub fn vyrds_key_posted(&self, group_id: &[u8]) -> Result<Option<VyrdsKeyPost>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT public_key, referee_key_id FROM vyrds_key_posts WHERE group_id = ?1",
                params![group_id],
                |row| {
                    Ok(VyrdsKeyPost {
                        public_key: row.get(0)?,
                        referee_key_id: row.get(1)?,
                    })
                },
            )
            .optional()
        })?)
    }

    /// Records that `public_key` was posted in the game group `group_id` while
    /// its referee key was `referee_key_id`.
    pub fn set_vyrds_key_posted(
        &self,
        group_id: &[u8],
        public_key: &[u8],
        referee_key_id: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_key_posts (group_id, public_key, referee_key_id)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (group_id) DO UPDATE SET public_key = excluded.public_key,
                     referee_key_id = excluded.referee_key_id",
                params![group_id, public_key, referee_key_id],
            )
        })?;
        Ok(())
    }

    /// This device is in the game group `group_id` again. Its Vyrds key is due
    /// there, and the referee may have answered meanwhile: every table of the
    /// group's chat is behind, and a request still waiting is asked anew.
    pub fn vyrds_returned(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.clear_vyrds_key_posted(group_id)?;
        let Some(parent) = self.game_group_parent(group_id)? else {
            return Ok(());
        };
        let chat = self.chat_of(&parent)?;
        self.clear_vyrds_requests(chat)?;
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO vyrds_behind (chat, game_id)
                 SELECT chat, game_id FROM vyrds_tables WHERE chat = ?1",
                params![chat],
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

    /// The hidden game group of `chat` (the lobby or a DM), if this device is
    /// in one.
    pub fn joined_game_group_of_chat(&self, chat: i64) -> Result<Option<Vec<u8>>, StoreError> {
        let parent = if chat == super::MAIN_CHAT {
            self.group()?.map(|group| group.group_id)
        } else {
            self.dm_by_chat(chat)?.map(|row| row.group_id)
        };
        let Some(game_group) = parent
            .map(|parent| self.game_group_of_parent(&parent))
            .transpose()?
            .flatten()
        else {
            return Ok(None);
        };
        Ok(self
            .dm_by_group(&game_group)?
            .is_some_and(|row| row.joined)
            .then_some(game_group))
    }

    /// vyrds-games: The referee is the judge of a Vyrds game. What the referee
    /// last said about the game `(chat, game_id)`, if anything.
    pub fn vyrds_table(&self, chat: i64, game_id: &[u8]) -> Result<Option<Table>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT move_number, public_view, own_view, own_move_number, ruleset, refusal,
                        EXISTS (SELECT 1 FROM vyrds_behind AS b
                                WHERE b.chat = t.chat AND b.game_id = t.game_id)
                 FROM vyrds_tables AS t WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id],
                |row| {
                    Ok(Table {
                        move_number: row.get(0)?,
                        public_view: row.get(1)?,
                        own_view: row.get(2)?,
                        own_move_number: row.get(3)?,
                        ruleset: row.get(4)?,
                        refusal: row.get(5)?,
                        behind: row.get(6)?,
                    })
                },
            )
            .optional()
        })?)
    }

    /// Keeps `table` as what the referee last said about `(chat, game_id)`.
    pub fn set_vyrds_table(
        &self,
        chat: i64,
        game_id: &[u8],
        table: &Table,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_tables (chat, game_id, move_number, public_view, own_view,
                     own_move_number, ruleset, refusal)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (chat, game_id) DO UPDATE SET move_number = excluded.move_number,
                     public_view = excluded.public_view, own_view = excluded.own_view,
                     own_move_number = excluded.own_move_number, ruleset = excluded.ruleset,
                     refusal = excluded.refusal",
                params![
                    chat,
                    game_id,
                    table.move_number,
                    table.public_view,
                    table.own_view,
                    table.own_move_number,
                    table.ruleset,
                    table.refusal
                ],
            )?;
            conn.execute(
                if table.behind {
                    "INSERT OR IGNORE INTO vyrds_behind (chat, game_id) VALUES (?1, ?2)"
                } else {
                    "DELETE FROM vyrds_behind WHERE chat = ?1 AND game_id = ?2"
                },
                params![chat, game_id],
            )
        })?;
        Ok(())
    }

    /// vyrds-games: A Vyrds game shows like any game and opens its own board.
    /// The `server_seq` of the referee's answer that ended `(chat, game_id)` on
    /// this device: where its result stands in the chat's history.
    pub fn vyrds_result_seq(&self, chat: i64, game_id: &[u8]) -> Result<Option<u64>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT server_seq FROM vyrds_results WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id],
                |row| row.get(0),
            )
            .optional()
        })?)
    }

    /// Keeps the stored answer `message`, accepted at `server_seq`, as the
    /// place of the result of `(chat, game_id)`: files that row under `chat`,
    /// as a game event of a hidden game group is, and shows it again as a row
    /// that never counts as unread. Returns false, changing nothing, when the
    /// game has its place already.
    pub fn place_vyrds_result(
        &self,
        chat: i64,
        game_id: &[u8],
        server_seq: u64,
        message: crate::events::MessageId,
    ) -> Result<bool, StoreError> {
        Ok(self.db.with(|conn| {
            let placed = conn.execute(
                "INSERT OR IGNORE INTO vyrds_results (chat, game_id, server_seq)
                 VALUES (?1, ?2, ?3)",
                params![chat, game_id, server_seq],
            )? == 1;
            if placed {
                conn.execute(
                    "UPDATE messages SET hidden = 0, quiet = 1, chat_id = ?2
                     WHERE local_id = ?1",
                    params![message.0, chat],
                )?;
            }
            Ok::<_, rusqlite::Error>(placed)
        })?)
    }

    /// Forgets the refusal kept for `(chat, game_id)`: the player moves again.
    pub fn clear_vyrds_refusal(&self, chat: i64, game_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE vyrds_tables SET refusal = x'' WHERE chat = ?1 AND game_id = ?2",
                params![chat, game_id],
            )
        })?;
        Ok(())
    }

    /// vyrds-games: The game waits for the referee. The requests of this
    /// device for `(chat, game_id)` the referee has not answered.
    pub fn vyrds_requests(
        &self,
        chat: i64,
        game_id: &[u8],
    ) -> Result<Vec<VyrdsRequestRow>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT request_id, move_number, is_move FROM vyrds_requests
                 WHERE chat = ?1 AND game_id = ?2",
            )?;
            let rows = stmt.query_map(params![chat, game_id], |row| {
                Ok(VyrdsRequestRow {
                    request_id: row.get(0)?,
                    move_number: row.get(1)?,
                    is_move: row.get(2)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// Records a request this device sent for `(chat, game_id)`.
    pub fn add_vyrds_request(
        &self,
        chat: i64,
        game_id: &[u8],
        request: &VyrdsRequestRow,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_requests (chat, game_id, request_id, move_number, is_move)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (chat, game_id, request_id) DO NOTHING",
                params![
                    chat,
                    game_id,
                    request.request_id,
                    request.move_number,
                    request.is_move
                ],
            )
        })?;
        Ok(())
    }

    /// The referee answered: forgets the request `answered`, if any, and every
    /// move made before the game had `move_number` accepted moves.
    pub fn settle_vyrds_requests(
        &self,
        chat: i64,
        game_id: &[u8],
        answered: &[u8],
        move_number: u32,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_requests WHERE chat = ?1 AND game_id = ?2
                 AND (request_id = ?3 OR (is_move = 1 AND move_number < ?4))",
                params![chat, game_id, answered, move_number],
            )
        })?;
        Ok(())
    }

    /// Forgets the sync requests of `(chat, game_id)`: the referee answered a
    /// device whose user holds no seat with the table.
    pub fn settle_vyrds_syncs(&self, chat: i64, game_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_requests WHERE chat = ?1 AND game_id = ?2 AND is_move = 0",
                params![chat, game_id],
            )
        })?;
        Ok(())
    }

    /// Forgets every unanswered request of `chat`: the referee's key changed,
    /// so it cannot open them.
    pub fn clear_vyrds_requests(&self, chat: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM vyrds_requests WHERE chat = ?1", params![chat])
        })?;
        Ok(())
    }

    /// On a referee's core: keeps a device key or a sealed request for the
    /// referee daemon.
    pub fn push_vyrds_inbox(&self, item: &VyrdsInboxItem) -> Result<(), StoreError> {
        let empty = SealedRequest {
            key_id: Vec::new(),
            game_id: Vec::new(),
            enc: Vec::new(),
            ciphertext: Vec::new(),
        };
        let (device_key, request) = match &item.body {
            VyrdsInboxBody::DeviceKey(key) => (key.as_slice(), &empty),
            VyrdsInboxBody::Request(request) => (&[][..], request),
        };
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_referee_inbox
                     (group_id, sender_user, sender_device, device_key, key_id, game_id, enc,
                      ciphertext)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    item.group_id,
                    item.sender_user,
                    item.sender_device,
                    device_key,
                    request.key_id,
                    request.game_id,
                    request.enc,
                    request.ciphertext
                ],
            )
        })?;
        Ok(())
    }

    /// On a referee's core: the oldest `limit` rows of the Vyrds inbox.
    pub fn vyrds_inbox(&self, limit: usize) -> Result<Vec<VyrdsInboxItem>, StoreError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, group_id, sender_user, sender_device, device_key, key_id, game_id,
                        enc, ciphertext
                 FROM vyrds_referee_inbox ORDER BY id LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], |row| {
                let device_key: Vec<u8> = row.get(4)?;
                let body = if device_key.is_empty() {
                    VyrdsInboxBody::Request(SealedRequest {
                        key_id: row.get(5)?,
                        game_id: row.get(6)?,
                        enc: row.get(7)?,
                        ciphertext: row.get(8)?,
                    })
                } else {
                    VyrdsInboxBody::DeviceKey(device_key)
                };
                Ok(VyrdsInboxItem {
                    id: row.get(0)?,
                    group_id: row.get(1)?,
                    sender_user: row.get(2)?,
                    sender_device: row.get(3)?,
                    body,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// On a referee's core: the oldest `limit` device keys of the Vyrds inbox,
    /// leaving the sealed requests where they are.
    pub fn vyrds_key_inbox(&self, limit: usize) -> Result<Vec<VyrdsInboxItem>, StoreError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, group_id, sender_user, sender_device, device_key
                 FROM vyrds_referee_inbox WHERE length(device_key) > 0 ORDER BY id LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], |row| {
                Ok(VyrdsInboxItem {
                    id: row.get(0)?,
                    group_id: row.get(1)?,
                    sender_user: row.get(2)?,
                    sender_device: row.get(3)?,
                    body: VyrdsInboxBody::DeviceKey(row.get(4)?),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// Removes the Vyrds inbox rows `ids`, and no other.
    pub fn drop_vyrds_inbox(&self, ids: &[i64]) -> Result<(), StoreError> {
        self.transaction(|| -> Result<(), StoreError> {
            self.db.with(|conn| {
                for id in ids {
                    conn.execute("DELETE FROM vyrds_referee_inbox WHERE id = ?1", params![id])?;
                }
                Ok::<_, rusqlite::Error>(())
            })?;
            Ok(())
        })
    }

    /// Removes the Vyrds inbox rows up to and including `up_to`.
    pub fn take_vyrds_inbox(&self, up_to: i64) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_referee_inbox WHERE id <= ?1",
                params![up_to],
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
