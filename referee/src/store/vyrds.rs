//! game-referee: Referee keeps Vyrds games private. The Vyrds device keys the
//! referee seals views to and the games it judges (change `vyrds-games`): per
//! game the seed, the seat keys, the accepted moves and the requests already
//! answered, in the same 0600 file as the rest of its store. The store reads
//! none of the `vyrds.v1` bytes, and no key, seed or move is ever logged.

use rusqlite::params;

use super::{Store, StoreError};

/// The Vyrds key one device announced in one game group.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsDeviceKey {
    /// The game group.
    pub group_id: Vec<u8>,
    /// The announcing user (the MLS sender).
    pub user: String,
    /// The announcing device (the MLS sender).
    pub device: Vec<u8>,
    /// The device's X25519 public key.
    pub public_key: Vec<u8>,
    /// When the referee took it (Unix ms).
    pub updated_at_ms: i64,
}

impl std::fmt::Debug for VyrdsDeviceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsDeviceKey")
            .field("updated_at_ms", &self.updated_at_ms)
            .finish_non_exhaustive()
    }
}

/// One seat of a Vyrds game: the user who holds it and the Ed25519 key pair
/// the referee made for it.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsSeatRow {
    /// The user who holds the seat.
    pub user: String,
    /// The seat key's public half.
    pub public_key: Vec<u8>,
    /// The seat key's secret half.
    pub secret_key: Vec<u8>,
}

impl std::fmt::Debug for VyrdsSeatRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsSeatRow").finish_non_exhaustive()
    }
}

/// One accepted move: the seat that made it and the bytes of its `vyrds.v1`
/// move.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsMoveRow {
    /// The seat that made the move.
    pub seat: u32,
    /// The move.
    pub message: Vec<u8>,
}

impl std::fmt::Debug for VyrdsMoveRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsMoveRow")
            .field("seat", &self.seat)
            .field("message_bytes", &self.message.len())
            .finish()
    }
}

/// A Vyrds game as the referee stores it: everything it is rebuilt from.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsGameRow {
    /// The game (16 bytes).
    pub game_id: Vec<u8>,
    /// The game group it is played in.
    pub group_id: Vec<u8>,
    /// The seed of its bag and racks.
    pub seed: Vec<u8>,
    /// The hash of the join secret its seats were taken with.
    pub join_secret_hash: Vec<u8>,
    /// The `vyrds.v1` ruleset it is pinned to.
    pub ruleset: Vec<u8>,
    /// The version of the word list it is pinned to.
    pub word_list_version: u32,
    /// The hash of that word list.
    pub word_list_hash: Vec<u8>,
    /// The seats, in the order of play.
    pub seats: Vec<VyrdsSeatRow>,
    /// The accepted moves, in order.
    pub moves: Vec<VyrdsMoveRow>,
    /// Whether the first views went out.
    pub dealt: bool,
    /// When the referee opened it (Unix ms).
    pub created_at_ms: i64,
}

impl std::fmt::Debug for VyrdsGameRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsGameRow")
            .field("seats", &self.seats.len())
            .field("moves", &self.moves.len())
            .field("dealt", &self.dealt)
            .finish_non_exhaustive()
    }
}

/// A request the referee has answered.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsAnswered {
    /// The request (16 bytes).
    pub request_id: Vec<u8>,
    /// The user whose device sent it.
    pub user: String,
    /// The `vyrds.v1` refusal it got; empty when the move was accepted.
    pub refusal: Vec<u8>,
    /// When it was answered (Unix ms).
    pub answered_at_ms: i64,
}

impl std::fmt::Debug for VyrdsAnswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsAnswered")
            .field("refused", &!self.refusal.is_empty())
            .field("answered_at_ms", &self.answered_at_ms)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// vyrds-games: The referee is the judge of a Vyrds game. Stores a newly
    /// opened game with its seats and no move. Returns false, changing
    /// nothing, when the game is already stored.
    pub fn open_vyrds_game(&self, game: &VyrdsGameRow) -> Result<bool, StoreError> {
        self.db.transaction(|| {
            let added = self.db.with(|conn| {
                conn.execute(
                    "INSERT INTO vyrds_games (game_id, group_id, seed, join_secret_hash, ruleset,
                         word_list_version, word_list_hash, dealt, created_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT (game_id) DO NOTHING",
                    params![
                        game.game_id,
                        game.group_id,
                        game.seed,
                        game.join_secret_hash,
                        game.ruleset,
                        game.word_list_version,
                        game.word_list_hash,
                        game.dealt,
                        game.created_at_ms
                    ],
                )
            })?;
            if added == 0 {
                return Ok(false);
            }
            for (seat, row) in game.seats.iter().enumerate() {
                self.db.with(|conn| {
                    conn.execute(
                        "INSERT INTO vyrds_seats (game_id, seat, user, public_key, secret_key)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            game.game_id,
                            i64::try_from(seat).unwrap_or(i64::MAX),
                            row.user,
                            row.public_key,
                            row.secret_key
                        ],
                    )
                })?;
            }
            Ok(true)
        })
    }

    /// The stored game `game_id` with its seats and moves in order, or `None`.
    pub fn vyrds_game(&self, game_id: &[u8]) -> Result<Option<VyrdsGameRow>, StoreError> {
        use rusqlite::OptionalExtension as _;
        let Some(mut game) = self.db.with(|conn| {
            conn.query_row(
                "SELECT game_id, group_id, seed, join_secret_hash, ruleset, word_list_version,
                     word_list_hash, dealt, created_at_ms
                 FROM vyrds_games WHERE game_id = ?1",
                params![game_id],
                |row| {
                    Ok(VyrdsGameRow {
                        game_id: row.get(0)?,
                        group_id: row.get(1)?,
                        seed: row.get(2)?,
                        join_secret_hash: row.get(3)?,
                        ruleset: row.get(4)?,
                        word_list_version: row.get(5)?,
                        word_list_hash: row.get(6)?,
                        seats: Vec::new(),
                        moves: Vec::new(),
                        dealt: row.get(7)?,
                        created_at_ms: row.get(8)?,
                    })
                },
            )
            .optional()
        })?
        else {
            return Ok(None);
        };
        game.seats = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT user, public_key, secret_key FROM vyrds_seats
                 WHERE game_id = ?1 ORDER BY seat",
            )?;
            let rows = stmt.query_map(params![game_id], |row| {
                Ok(VyrdsSeatRow {
                    user: row.get(0)?,
                    public_key: row.get(1)?,
                    secret_key: row.get(2)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        game.moves = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT seat, message FROM vyrds_moves WHERE game_id = ?1 ORDER BY number",
            )?;
            let rows = stmt.query_map(params![game_id], |row| {
                Ok(VyrdsMoveRow {
                    seat: row.get(0)?,
                    message: row.get(1)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(Some(game))
    }

    /// The ids of the stored games whose first views have not gone out.
    pub fn vyrds_games_not_dealt(&self) -> Result<Vec<Vec<u8>>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT game_id FROM vyrds_games WHERE dealt = 0 ORDER BY created_at_ms",
            )?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// Marks the first views of `game_id` as sent.
    pub fn set_vyrds_dealt(&self, game_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE vyrds_games SET dealt = 1 WHERE game_id = ?1",
                params![game_id],
            )
        })?;
        Ok(())
    }

    /// vyrds-games: The referee is the judge of a Vyrds game. Stores an
    /// accepted move as the move `number` (zero-based) of its game, with the
    /// request it answers, as one unit. A move with a number the game already
    /// has is refused by the store and changes nothing.
    pub fn append_vyrds_move(
        &self,
        game_id: &[u8],
        number: u32,
        mv: &VyrdsMoveRow,
        answered: &VyrdsAnswered,
    ) -> Result<(), StoreError> {
        self.db.transaction(|| {
            self.db.with(|conn| {
                conn.execute(
                    "INSERT INTO vyrds_moves (game_id, number, seat, message)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![game_id, number, mv.seat, mv.message],
                )
            })?;
            self.put_vyrds_answered(game_id, answered)
        })
    }

    /// Keeps `answered` as a request of `game_id` the referee has answered.
    pub fn put_vyrds_answered(
        &self,
        game_id: &[u8],
        answered: &VyrdsAnswered,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_answered (game_id, request_id, user, refusal, answered_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (game_id, request_id) DO NOTHING",
                params![
                    game_id,
                    answered.request_id,
                    answered.user,
                    answered.refusal,
                    answered.answered_at_ms
                ],
            )
        })?;
        Ok(())
    }

    /// The answer already given to the request `request_id` of `game_id`.
    pub fn vyrds_answered(
        &self,
        game_id: &[u8],
        request_id: &[u8],
    ) -> Result<Option<VyrdsAnswered>, StoreError> {
        use rusqlite::OptionalExtension as _;
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT request_id, user, refusal, answered_at_ms FROM vyrds_answered
                 WHERE game_id = ?1 AND request_id = ?2",
                params![game_id, request_id],
                |row| {
                    Ok(VyrdsAnswered {
                        request_id: row.get(0)?,
                        user: row.get(1)?,
                        refusal: row.get(2)?,
                        answered_at_ms: row.get(3)?,
                    })
                },
            )
            .optional()
        })?)
    }

    /// vyrds-games: A device announces its Vyrds key. Keeps `key` as its
    /// device's key in its game group; the newest replaces any earlier one.
    pub fn put_vyrds_device_key(&self, key: &VyrdsDeviceKey) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_device_keys (group_id, user, device, public_key, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (group_id, user, device) DO UPDATE SET
                     public_key = excluded.public_key,
                     updated_at_ms = excluded.updated_at_ms",
                params![
                    key.group_id,
                    key.user,
                    key.device,
                    key.public_key,
                    key.updated_at_ms
                ],
            )
        })?;
        Ok(())
    }

    /// Notes that a device asked for its view at `now_ms` while no key of it
    /// is held: a row with an empty key, which the device's key replaces.
    /// Changes nothing when a key is held.
    pub fn note_vyrds_key_missing(
        &self,
        group_id: &[u8],
        user: &str,
        device: &[u8],
        now_ms: i64,
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_device_keys (group_id, user, device, public_key, updated_at_ms)
                 VALUES (?1, ?2, ?3, x'', ?4)
                 ON CONFLICT (group_id, user, device) DO UPDATE SET
                     updated_at_ms = excluded.updated_at_ms
                 WHERE length(public_key) = 0",
                params![group_id, user, device, now_ms],
            )
        })?;
        Ok(())
    }

    /// When a device of the game group whose key is not held last asked for
    /// its view (Unix ms), if one did.
    pub fn vyrds_key_missing_at(&self, group_id: &[u8]) -> Result<Option<i64>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT max(updated_at_ms) FROM vyrds_device_keys
                 WHERE group_id = ?1 AND length(public_key) = 0",
                params![group_id],
                |row| row.get(0),
            )
        })?)
    }

    /// The device keys held for a game group, by user and device.
    pub fn vyrds_device_keys_in(&self, group_id: &[u8]) -> Result<Vec<VyrdsDeviceKey>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, user, device, public_key, updated_at_ms
                 FROM vyrds_device_keys WHERE group_id = ?1 AND length(public_key) > 0
                 ORDER BY user, device",
            )?;
            let rows = stmt.query_map(params![group_id], |row| {
                Ok(VyrdsDeviceKey {
                    group_id: row.get(0)?,
                    user: row.get(1)?,
                    device: row.get(2)?,
                    public_key: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// Forgets the key of a device that left its game group.
    pub fn delete_vyrds_device_key(
        &self,
        group_id: &[u8],
        user: &str,
        device: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_device_keys WHERE group_id = ?1 AND user = ?2 AND device = ?3",
                params![group_id, user, device],
            )
        })?;
        Ok(())
    }

    /// Forgets every device key of a game group this referee no longer serves.
    pub fn forget_vyrds_group(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_device_keys WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(())
    }
}
