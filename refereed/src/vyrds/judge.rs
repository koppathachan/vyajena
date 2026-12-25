//! vyrds-games: The referee is the judge of a Vyrds game. Every decision
//! about one game, with no I/O: a stored game and a request give what to
//! store, what to answer and to whom, and what a push needs to know. The
//! caller stores, seals and sends.
//!
//! The rules of play are the Vyrds referee library's. This module makes one
//! Ed25519 key per seat when it opens a game and signs each request for the
//! seat of the user MLS named as its sender; a device holds no seat key.
//!
//! Nothing here is logged, and no type prints a view, a move or a key.

use ed25519_dalek::{Signer as _, SigningKey};
use referee::{VyrdsGameRow, VyrdsMoveRow, VyrdsSeatRow};
use vyrds_lexicon::ListId;
use vyrds_proto::signing::{Call, signed_payload};
use vyrds_proto::view::without_rack;
use vyrds_proto::{Message as _, v1};
use vyrds_referee::{
    Change, GameId, GameRecord, OpeningBytes, RefereeError, SeatRecord, StoredGame, StoredMove,
};
use vyrds_rules::Seed;

use super::rules::Rules;

/// Why the judge cannot decide.
#[derive(Debug, thiserror::Error)]
pub enum JudgeError {
    /// The Vyrds referee library refused: the stored game does not replay, its
    /// word list is no longer held, or a number does not fit.
    #[error(transparent)]
    Referee(#[from] RefereeError),
    /// A stored value has the wrong size.
    #[error("the stored Vyrds game cannot be read: {0}")]
    Stored(&'static str),
}

/// The random bytes a new game is made of. The caller draws them.
pub struct Drawn {
    /// The secret the seats are taken with; only its hash is kept.
    pub join_secret: [u8; 32],
    /// The seed of the bag and the racks.
    pub seed: [u8; 32],
    /// One Ed25519 secret key per seat, in the order of play.
    pub seat_keys: Vec<[u8; 32]>,
}

impl std::fmt::Debug for Drawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawn")
            .field("seats", &self.seat_keys.len())
            .finish_non_exhaustive()
    }
}

struct Seat {
    user: String,
    key: SigningKey,
}

/// One Vyrds game as the judge holds it: the users in the order of play, the
/// key of each seat and the stored game.
pub struct Game {
    seats: Vec<Seat>,
    stored: StoredGame,
}

impl std::fmt::Debug for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Game")
            .field("seats", &self.seats.len())
            .field("moves", &self.stored.record.moves.len())
            .finish_non_exhaustive()
    }
}

/// Which devices of a user a part is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// Every device of the user.
    AllDevices,
    /// One device.
    Device(Vec<u8>),
}

/// What one player's devices are told: the plaintext of a `VyrdsReply`.
#[derive(Clone, PartialEq, Eq)]
pub struct Part {
    /// The player the part is for.
    pub user: String,
    /// Which of the player's devices get it.
    pub to: To,
    /// The request it answers, or empty.
    pub request_id: Vec<u8>,
    /// The player's view, with the rack.
    pub view: Vec<u8>,
    /// The refusal of the player's move, or empty.
    pub refusal: Vec<u8>,
    /// The game's ruleset, or empty.
    pub ruleset: Vec<u8>,
}

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Part")
            .field("to", &self.to)
            .field("view_bytes", &self.view.len())
            .field("refused", &!self.refusal.is_empty())
            .finish_non_exhaustive()
    }
}

/// What the referee sends into the game group for one decision.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    /// The number of accepted moves the game has.
    pub move_number: u32,
    /// The table with no rack, or empty when the table did not change.
    pub public_view: Vec<u8>,
    /// The game's ruleset for devices that get no part, or empty.
    pub ruleset: Vec<u8>,
    /// What each player's devices are told.
    pub parts: Vec<Part>,
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Answer")
            .field("move_number", &self.move_number)
            .field("public_view_bytes", &self.public_view.len())
            .field("parts", &self.parts.len())
            .finish_non_exhaustive()
    }
}

/// Where a game stands, for the push policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// The player on turn, while the game is being played.
    pub on_turn: Option<String>,
    /// Whether the game has ended.
    pub finished: bool,
}

/// An accepted move as the push policy sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// The game before the move.
    pub before: Moment,
    /// The game after it.
    pub after: Moment,
    /// The player who moved.
    pub mover: String,
    /// The players, in the order of play.
    pub players: Vec<String>,
}

/// How a finished game ended for one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The player alone won.
    Won,
    /// The player shares the win.
    Tied,
    /// The player did not win.
    Lost,
}

/// One player's final standing. It holds no tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The player.
    pub user: String,
    /// The final score.
    pub score: i32,
    /// Won, tied or lost.
    pub ending: Ending,
}

/// What the judge decided for one request.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Verdict {
    /// The move to store, when one was accepted.
    pub accepted: Option<VyrdsMoveRow>,
    /// The zero-based number of the accepted move.
    pub number: u32,
    /// The `vyrds.v1` refusal of a move that was refused now.
    pub refusal: Option<Vec<u8>>,
    /// What to send, if anything.
    pub answer: Option<Answer>,
    /// The accepted move as the push policy sees it.
    pub turn: Option<Turn>,
    /// The final standings, when the accepted move ended the game.
    pub standings: Vec<Standing>,
}

/// What a request asks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ask<'a> {
    /// The sender's view.
    Sync,
    /// A `vyrds.v1` move.
    Move(&'a [u8]),
}

/// One opened request with the sender MLS named.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    /// The sending user.
    pub user: &'a str,
    /// The sending device.
    pub device: &'a [u8],
    /// The request id.
    pub request_id: &'a [u8],
    /// The number of accepted moves the sender had seen.
    pub move_number: u32,
    /// What is asked.
    pub ask: Ask<'a>,
}

/// Opens a game for `users`, in the order of play, pinned to the ruleset and
/// the newest word list of `rules`: the bag is filled from the seed and every
/// seat is taken with the key drawn for it.
pub fn open(
    rules: &Rules,
    game_id: [u8; 16],
    users: &[String],
    drawn: &Drawn,
) -> Result<Game, JudgeError> {
    if drawn.seat_keys.len() != users.len() {
        return Err(JudgeError::Stored("one seat key per player"));
    }
    let players = u32::try_from(users.len()).map_err(|_| JudgeError::Stored("too many players"))?;
    let opened = vyrds_referee::open(
        players,
        0,
        u64::MAX,
        &OpeningBytes {
            game_id,
            join_secret: drawn.join_secret,
            seed: drawn.seed,
        },
        vyrds_referee::sha256(rules.ruleset()),
        rules.word_list(),
    )?;
    let mut stored = StoredGame {
        record: opened.record,
        ruleset: rules.ruleset().to_vec(),
    };
    let mut seats = Vec::with_capacity(users.len());
    for (user, secret) in users.iter().zip(&drawn.seat_keys) {
        let key = SigningKey::from_bytes(secret);
        let body = v1::JoinGameBody {
            game_id: game_id.to_vec(),
            join_secret: drawn.join_secret.to_vec(),
            public_key: key.verifying_key().to_bytes().to_vec(),
            name: user.as_bytes().to_vec(),
        };
        let signed = signed_payload(Call::JoinGame, &body, |bytes| key.sign(bytes).to_bytes());
        let request = vyrds_referee::read_join(Some(&signed))?;
        let decision = vyrds_referee::join(Some(stored.clone()), rules.library(), &request)?;
        if let Some(change) = &decision.change {
            change.apply_to(&mut stored.record);
        }
        seats.push(Seat {
            user: user.clone(),
            key,
        });
    }
    Ok(Game { seats, stored })
}

impl Game {
    /// The game a stored row holds.
    pub fn from_row(row: &VyrdsGameRow) -> Result<Self, JudgeError> {
        let id = <[u8; 16]>::try_from(row.game_id.as_slice())
            .map_err(|_| JudgeError::Stored("game id"))?;
        let seed =
            <[u8; 32]>::try_from(row.seed.as_slice()).map_err(|_| JudgeError::Stored("seed"))?;
        let join_secret_hash = <[u8; 32]>::try_from(row.join_secret_hash.as_slice())
            .map_err(|_| JudgeError::Stored("join secret hash"))?;
        let word_list_hash = <[u8; 32]>::try_from(row.word_list_hash.as_slice())
            .map_err(|_| JudgeError::Stored("word list hash"))?;
        let mut seats = Vec::with_capacity(row.seats.len());
        let mut records = Vec::with_capacity(row.seats.len());
        for seat in &row.seats {
            let secret = <[u8; 32]>::try_from(seat.secret_key.as_slice())
                .map_err(|_| JudgeError::Stored("seat key"))?;
            let key = SigningKey::from_bytes(&secret);
            records.push(SeatRecord {
                public_key: key.verifying_key().to_bytes(),
                name: seat.user.as_bytes().to_vec(),
                knock_handle: Vec::new(),
            });
            seats.push(Seat {
                user: seat.user.clone(),
                key,
            });
        }
        let mut moves = Vec::with_capacity(row.moves.len());
        for mv in &row.moves {
            moves.push(StoredMove {
                seat: usize::try_from(mv.seat).map_err(|_| JudgeError::Stored("seat"))?,
                message: mv.message.clone(),
            });
        }
        Ok(Self {
            seats,
            stored: StoredGame {
                record: GameRecord {
                    id: GameId(id),
                    players: row.seats.len(),
                    seed: Seed(seed),
                    join_secret_hash,
                    ruleset_hash: vyrds_referee::sha256(&row.ruleset),
                    word_list: ListId {
                        version: row.word_list_version,
                        hash: word_list_hash,
                    },
                    seats: records,
                    moves,
                },
                ruleset: row.ruleset.clone(),
            },
        })
    }

    /// The row to store for the game, played in `group_id`.
    pub fn to_row(&self, group_id: &[u8], created_at_ms: i64) -> VyrdsGameRow {
        let record = &self.stored.record;
        VyrdsGameRow {
            game_id: record.id.0.to_vec(),
            group_id: group_id.to_vec(),
            seed: record.seed.0.to_vec(),
            join_secret_hash: record.join_secret_hash.to_vec(),
            ruleset: self.stored.ruleset.clone(),
            word_list_version: record.word_list.version,
            word_list_hash: record.word_list.hash.to_vec(),
            seats: self
                .seats
                .iter()
                .map(|seat| VyrdsSeatRow {
                    user: seat.user.clone(),
                    public_key: seat.key.verifying_key().to_bytes().to_vec(),
                    secret_key: seat.key.to_bytes().to_vec(),
                })
                .collect(),
            moves: record
                .moves
                .iter()
                .map(|mv| VyrdsMoveRow {
                    seat: u32::try_from(mv.seat).unwrap_or(u32::MAX),
                    message: mv.message.clone(),
                })
                .collect(),
            dealt: false,
            created_at_ms,
        }
    }

    /// The game id.
    pub fn id(&self) -> [u8; 16] {
        self.stored.record.id.0
    }

    /// The players, in the order of play.
    pub fn players(&self) -> Vec<String> {
        self.seats.iter().map(|seat| seat.user.clone()).collect()
    }

    /// The seat `user` holds, if any.
    pub fn seat_of(&self, user: &str) -> Option<usize> {
        self.seats.iter().position(|seat| seat.user == user)
    }

    fn view(&self, rules: &Rules, seat: usize) -> Result<v1::GameView, JudgeError> {
        Ok(vyrds_referee::view(
            Some(self.stored.clone()),
            rules.library(),
            seat,
        )?)
    }

    fn moment(&self, view: &v1::GameView) -> Moment {
        let state = view.state();
        Moment {
            on_turn: (state == v1::GameState::Active)
                .then(|| usize::try_from(view.to_move).ok())
                .flatten()
                .and_then(|seat| self.seats.get(seat))
                .map(|seat| seat.user.clone()),
            finished: state == v1::GameState::Ended,
        }
    }

    fn standings(&self, view: &v1::GameView) -> Vec<Standing> {
        let Some(result) = &view.result else {
            return Vec::new();
        };
        let shared = result.winners.len() > 1;
        self.seats
            .iter()
            .enumerate()
            .map(|(seat, held)| {
                let won = u32::try_from(seat).is_ok_and(|seat| result.winners.contains(&seat));
                Standing {
                    user: held.user.clone(),
                    score: result.final_scores.get(seat).copied().unwrap_or_default(),
                    ending: match (won, shared) {
                        (true, false) => Ending::Won,
                        (true, true) => Ending::Tied,
                        (false, _) => Ending::Lost,
                    },
                }
            })
            .collect()
    }

    /// The table and every player's view. `asked` is the seat whose request
    /// this answers and the request's id.
    fn broadcast(
        &self,
        rules: &Rules,
        asked: Option<(usize, &[u8])>,
        with_ruleset: bool,
    ) -> Result<Answer, JudgeError> {
        let ruleset = |wanted: bool| {
            if wanted {
                self.stored.ruleset.clone()
            } else {
                Vec::new()
            }
        };
        let mut parts = Vec::with_capacity(self.seats.len());
        let mut table = None;
        for (seat, held) in self.seats.iter().enumerate() {
            let view = self.view(rules, seat)?;
            parts.push(Part {
                user: held.user.clone(),
                to: To::AllDevices,
                request_id: match asked {
                    Some((asking, id)) if asking == seat => id.to_vec(),
                    _ => Vec::new(),
                },
                view: view.encode_to_vec(),
                refusal: Vec::new(),
                ruleset: ruleset(with_ruleset),
            });
            table.get_or_insert(view);
        }
        let table = table.ok_or(JudgeError::Stored("a game with no seat"))?;
        Ok(Answer {
            move_number: table.move_number,
            public_view: without_rack(table).encode_to_vec(),
            ruleset: ruleset(with_ruleset),
            parts,
        })
    }

    /// An answer for the devices of the player in `seat` alone, with no table.
    fn private(
        &self,
        seat: usize,
        to: To,
        request_id: &[u8],
        view: &v1::GameView,
        refusal: Vec<u8>,
        with_ruleset: bool,
    ) -> Result<Answer, JudgeError> {
        let held = self
            .seats
            .get(seat)
            .ok_or(JudgeError::Stored("no such seat"))?;
        Ok(Answer {
            move_number: view.move_number,
            public_view: Vec::new(),
            ruleset: Vec::new(),
            parts: vec![Part {
                user: held.user.clone(),
                to,
                request_id: request_id.to_vec(),
                view: view.encode_to_vec(),
                refusal,
                ruleset: if with_ruleset {
                    self.stored.ruleset.clone()
                } else {
                    Vec::new()
                },
            }],
        })
    }
}

/// vyrds-games: A rack reaches only its player's devices. The first answer of
/// a game: the table and the ruleset for everyone, and for each player a part
/// with the rack that was dealt.
pub fn deal(rules: &Rules, game: &Game) -> Result<Answer, JudgeError> {
    game.broadcast(rules, None, true)
}

/// Decides one request.
///
/// - A sync request of a player's device is answered to that device alone; of
///   anyone else, with the table and the ruleset and no part.
/// - A move of someone who holds no seat is not answered.
/// - A move that was answered before (`earlier` holds the refusal it got,
///   empty when it was accepted) is answered again and changes nothing.
/// - A new move is judged by the Vyrds referee library: accepted, it goes to
///   everyone; refused, the refusal goes to its player's devices alone.
pub fn judge(
    rules: &Rules,
    game: &mut Game,
    asked: &Asked<'_>,
    earlier: Option<&[u8]>,
) -> Result<Verdict, JudgeError> {
    let seat = game.seat_of(asked.user);
    let sent = match (asked.ask, seat) {
        (Ask::Sync, Some(seat)) => {
            let view = game.view(rules, seat)?;
            let answer = game.private(
                seat,
                To::Device(asked.device.to_vec()),
                asked.request_id,
                &view,
                Vec::new(),
                true,
            )?;
            return Ok(answered(answer));
        }
        (Ask::Sync, None) => {
            let table = game.view(rules, 0)?;
            return Ok(answered(Answer {
                move_number: table.move_number,
                public_view: without_rack(table).encode_to_vec(),
                ruleset: game.stored.ruleset.clone(),
                parts: Vec::new(),
            }));
        }
        (Ask::Move(_), None) => return Ok(Verdict::default()),
        (Ask::Move(sent), Some(_)) => sent,
    };
    let seat = seat.ok_or(JudgeError::Stored("no such seat"))?;
    if let Some(refusal) = earlier {
        let answer = if refusal.is_empty() {
            game.broadcast(rules, Some((seat, asked.request_id)), false)?
        } else {
            let view = game.view(rules, seat)?;
            game.private(
                seat,
                To::AllDevices,
                asked.request_id,
                &view,
                refusal.to_vec(),
                false,
            )?
        };
        return Ok(answered(answer));
    }
    let Ok(mv) = v1::Move::decode(sent) else {
        let view = game.view(rules, seat)?;
        let refusal = v1::MoveRefusal {
            reason: v1::MoveRefusalReason::Malformed.into(),
            detail: "the move cannot be read".to_owned(),
            ..Default::default()
        }
        .encode_to_vec();
        return refused(game, seat, asked, &view, refusal);
    };
    let before = game.moment(&game.view(rules, seat)?);
    let body = v1::MakeMoveBody {
        game_id: game.id().to_vec(),
        seat: u32::try_from(seat).map_err(|_| JudgeError::Stored("seat"))?,
        move_number: asked.move_number,
        r#move: Some(mv),
    };
    let held = game
        .seats
        .get(seat)
        .ok_or(JudgeError::Stored("no such seat"))?;
    let signed = signed_payload(Call::MakeMove, &body, |bytes| {
        held.key.sign(bytes).to_bytes()
    });
    let request = vyrds_referee::read_seat_request::<v1::MakeMoveBody>(Some(&signed))?;
    let decision = vyrds_referee::make_move(Some(game.stored.clone()), rules.library(), &request)?;
    let own_view = decision
        .answer
        .view
        .ok_or(JudgeError::Stored("an answer with no view"))?;
    let Some(change) = decision.change else {
        return match decision.answer.refusal {
            Some(refusal) => refused(game, seat, asked, &own_view, refusal.encode_to_vec()),
            None => Ok(answered(game.private(
                seat,
                To::AllDevices,
                asked.request_id,
                &own_view,
                Vec::new(),
                false,
            )?)),
        };
    };
    let Change::AppendMove {
        number,
        seat: mover,
        message,
    } = &change
    else {
        return Err(JudgeError::Stored("a move that stores no move"));
    };
    let accepted = VyrdsMoveRow {
        seat: u32::try_from(*mover).map_err(|_| JudgeError::Stored("seat"))?,
        message: message.clone(),
    };
    let number = u32::try_from(*number).map_err(|_| JudgeError::Stored("move number"))?;
    change.apply_to(&mut game.stored.record);
    let after = game.moment(&own_view);
    Ok(Verdict {
        accepted: Some(accepted),
        number,
        refusal: None,
        answer: Some(game.broadcast(rules, Some((seat, asked.request_id)), false)?),
        turn: Some(Turn {
            before,
            mover: asked.user.to_owned(),
            players: game.players(),
            after,
        }),
        standings: game.standings(&own_view),
    })
}

fn answered(answer: Answer) -> Verdict {
    Verdict {
        answer: Some(answer),
        ..Verdict::default()
    }
}

/// vyrds-games: A refused move stays between the player and the referee.
fn refused(
    game: &Game,
    seat: usize,
    asked: &Asked<'_>,
    view: &v1::GameView,
    refusal: Vec<u8>,
) -> Result<Verdict, JudgeError> {
    Ok(Verdict {
        refusal: Some(refusal.clone()),
        answer: Some(game.private(seat, To::AllDevices, asked.request_id, view, refusal, false)?),
        ..Verdict::default()
    })
}
