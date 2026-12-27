//! la-pipopipette: the game state a UI sees (change `la-pipopipette`). A plain,
//! protobuf-free view the bridge wraps unchanged, built from the engine's
//! derived board. The board itself is authority; this is a read model.

use crate::engine::step::game_exit::{ClearedAs, GameExit, pipopipette_exit};
use crate::events::UserId;
use crate::games::engine::{Edge, Game, GameResult};

/// One player's box count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameScore {
    /// The player.
    pub user: UserId,
    /// How many boxes they own.
    pub boxes: u32,
}

/// The last line drawn, and by whom (app-ui: Last move blinks in the mover's
/// colour).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLastMove {
    /// The edge.
    pub edge: Edge,
    /// The player who drew it.
    pub mover: UserId,
    /// Whether the viewing user drew it.
    pub yours: bool,
}

/// The outcome of a finished game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameOutcome {
    /// One player had the most boxes.
    Winner(UserId),
    /// Two or more players shared the top box count.
    Tie(Vec<UserId>),
    /// The game ended before a move was played (cancelled).
    NoContest,
    /// A player's removal from the hidden game group voided it: no winner, no
    /// loser, shown as "Cancelled" (hidden-game-groups: Removal from a game
    /// group never decides a game).
    Void,
}

impl From<GameResult> for GameOutcome {
    fn from(result: GameResult) -> Self {
        match result {
            GameResult::Winner(user) => GameOutcome::Winner(user),
            GameResult::Tie(users) => GameOutcome::Tie(users),
            GameResult::NoContest => GameOutcome::NoContest,
            GameResult::Void => GameOutcome::Void,
        }
    }
}

/// The full state of one game as the UI renders it: the board, the roster and
/// scores, whose turn it is, whether this user is a player and may move now, and
/// the result once finished (la-pipopipette: Non-player members may spectate —
/// `you_are_player` is false for a spectator and `your_turn` is never true).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameView {
    /// The 16-byte game id.
    pub game_id: [u8; 16],
    /// Boxes vertically.
    pub box_rows: u32,
    /// Boxes horizontally.
    pub box_cols: u32,
    /// The resolved turn order.
    pub players: Vec<UserId>,
    /// Every drawn edge.
    pub drawn: Vec<Edge>,
    /// Every claimed box: `(row, col, owner)`.
    pub boxes: Vec<(u32, u32, UserId)>,
    /// Players who resigned or dropped out.
    pub resigned: Vec<UserId>,
    /// Each player's box count, in turn order.
    pub scores: Vec<GameScore>,
    /// Whose turn it is; `None` when finished or not yet active.
    pub player_on_turn: Option<UserId>,
    /// Whether this user is one of the players (false for a spectator).
    pub you_are_player: bool,
    /// Whether it is this user's turn to move now: false while their own move
    /// is still sending (la-pipopipette: One move in flight per game).
    pub your_turn: bool,
    /// Whether this user's own move in this game is still sending.
    pub move_sending: bool,
    /// Whether the game is still gathering its roster (defined, not active, not
    /// finished).
    pub waiting: bool,
    /// Whether this user may still join: a pending named invite, or an open seat.
    pub you_can_join: bool,
    /// Whether this user is the starter and may begin early now (≥2 joined).
    pub you_can_begin: bool,
    /// The starter, once a Start has defined the game.
    pub starter: Option<UserId>,
    /// How many players have joined so far.
    pub joined: u32,
    /// Open seats still unclaimed.
    pub open_seats: u32,
    /// The per-move clock in milliseconds, or `None` for no timeout.
    pub move_timeout_ms: Option<u32>,
    /// The server-accept-time deadline (Unix ms) for the current move when a
    /// clock is set and the game is live; a UI counts down to it and may report a
    /// timeout once past.
    pub turn_deadline_ms: Option<i64>,
    /// Whether the roster is full and play has begun.
    pub active: bool,
    /// Whether the game is over.
    pub finished: bool,
    /// The result, once finished.
    pub outcome: Option<GameOutcome>,
    /// The legal moves for the player on turn (the seam for a future AI, and the
    /// set a board widget may hint); empty when not active or finished.
    pub legal_moves: Vec<Edge>,
    /// The last valid move; `None` before the first move, and on a board
    /// rebuilt from a snapshot until its next move.
    pub last_move: Option<GameLastMove>,
    /// This user's way out of the game (game-exit: Every game has a way out on
    /// this device).
    pub exit: GameExit,
    /// This user cleared the game from this device: it has no place in the
    /// pinned bar.
    pub cleared: bool,
    /// This user gave up their part in the game; the server may not have it yet.
    pub you_left: bool,
}

impl GameView {
    /// Builds the view of `game` for the viewing user `you`.
    pub fn from_game(game_id: [u8; 16], game: &Game, you: &UserId) -> Self {
        let view = game.view();
        let player_on_turn = game.player_on_turn();
        let you_are_player = view.players.iter().any(|p| p == you);
        let your_turn = player_on_turn.as_ref().is_some_and(|p| p == you);
        let scores = game
            .scores()
            .into_iter()
            .map(|(user, boxes)| GameScore { user, boxes })
            .collect();
        GameView {
            game_id,
            box_rows: view.box_rows,
            box_cols: view.box_cols,
            players: view.players,
            drawn: view.drawn,
            boxes: view.boxes,
            resigned: view.resigned,
            scores,
            player_on_turn,
            you_are_player,
            your_turn,
            move_sending: false,
            waiting: game.is_waiting(),
            you_can_join: game.can_join(you),
            you_can_begin: game.can_begin(you),
            starter: game.starter(),
            joined: u32::try_from(game.joined_count()).unwrap_or(u32::MAX),
            open_seats: game.open_seats_remaining(),
            move_timeout_ms: game.move_timeout_ms(),
            turn_deadline_ms: game.turn_deadline_ms(),
            active: game.is_active(),
            finished: view.finished,
            outcome: game.result().map(GameOutcome::from),
            legal_moves: game.legal_moves(),
            last_move: game.last_move().map(|(edge, mover)| GameLastMove {
                edge,
                yours: mover == you,
                mover: mover.clone(),
            }),
            exit: pipopipette_exit(you, game, None),
            cleared: false,
            you_left: false,
        }
    }

    /// Marks the game as cleared from this device: it has no further way out,
    /// and one the user left takes nothing more from them (game-exit: Every
    /// game has a way out on this device). The starter's own cancel shows before
    /// the server has it.
    #[must_use]
    pub fn with_cleared(mut self, cleared: Option<ClearedAs>, you: &UserId) -> Self {
        let Some(cleared) = cleared else {
            return self;
        };
        self.cleared = true;
        self.exit = GameExit::None;
        if cleared.left() {
            self.you_left = true;
            self.your_turn = false;
            self.you_can_join = false;
            self.you_can_begin = false;
            if self.waiting && self.starter.as_ref() == Some(you) {
                self.waiting = false;
                self.finished = true;
                self.outcome = Some(GameOutcome::NoContest);
            }
        }
        self
    }

    /// Marks this user's own move as still sending: the board is not theirs to
    /// move on until it is accepted or fails (la-pipopipette: One move in flight
    /// per game).
    #[must_use]
    pub fn with_move_sending(mut self, sending: bool) -> Self {
        self.move_sending = sending;
        self.your_turn &= !sending;
        self
    }
}
