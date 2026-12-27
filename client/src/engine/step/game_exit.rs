//! game-exit: the pure rules for how a user ends or clears a game on their
//! device (change `clear-stuck-games`): the one way out each game has, what a
//! cleared game looks like, and when a sealed resignation is owed to the
//! referee.

use protocol::vyrds_games::{SeatPhase, Seats};

use crate::events::UserId;
use crate::games::engine::Game;

/// The one way out a game has for a user (game-exit: Every game has a way out
/// on this device).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameExit {
    /// None is needed: the game is over, cancelled or cleared.
    None,
    /// End the game for everyone: the starter of a waiting game, or a player
    /// of a Vyrds game the referee never opened.
    Cancel,
    /// Turn an invitation down.
    Decline,
    /// Give the seat of a waiting game back.
    Leave,
    /// Give a game that is being played up.
    Resign,
    /// Take a game the user holds no seat in off this device's bar.
    Hide,
}

/// How a user cleared a game from this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearedAs {
    /// Hidden only: nothing was sent.
    Hidden,
    /// Left while this device held no answer of the referee about it.
    LeftUnopened,
    /// Left while it was played.
    Left,
}

impl ClearedAs {
    /// Whether the user gave up their part in the game.
    pub fn left(self) -> bool {
        self != ClearedAs::Hidden
    }
}

/// What the exit rules read about one Vyrds game on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VyrdsFacts {
    /// The device holds an answer of the referee about the game.
    pub opened: bool,
    /// The referee's newest answer says the game has ended.
    pub ended: bool,
    /// How the user cleared the game here, if they did.
    pub cleared: Option<ClearedAs>,
}

/// game-exit: A game the referee never opened can be cancelled; An answer of
/// the referee beats a cancel. Where a Vyrds game stands for this device. The
/// starter's own cancel of a waiting game shows before the server has it.
pub fn vyrds_phase(own: &UserId, seats: &Seats<UserId>, facts: VyrdsFacts) -> SeatPhase {
    let left = facts.cleared.is_some_and(ClearedAs::left);
    match seats.phase() {
        SeatPhase::Waiting if left && seats.starter() == Some(own) => SeatPhase::Cancelled,
        SeatPhase::Active if !facts.opened && (seats.called_off() || left) => SeatPhase::Cancelled,
        phase => phase,
    }
}

/// The way out of a Vyrds game for `own`.
pub fn vyrds_exit(own: &UserId, seats: &Seats<UserId>, facts: VyrdsFacts) -> GameExit {
    if facts.cleared.is_some() || facts.ended || seats.declined().contains(own) {
        return GameExit::None;
    }
    match vyrds_phase(own, seats, facts) {
        SeatPhase::Cancelled => GameExit::None,
        SeatPhase::Waiting if seats.starter() == Some(own) => GameExit::Cancel,
        SeatPhase::Waiting if seats.joined().contains(own) => GameExit::Leave,
        SeatPhase::Waiting if seats.can_join(own) => GameExit::Decline,
        SeatPhase::Active if seats.is_player(own) && facts.opened => GameExit::Resign,
        SeatPhase::Active if seats.is_player(own) => GameExit::Cancel,
        SeatPhase::Waiting | SeatPhase::Active => GameExit::Hide,
    }
}

/// The way out of a Pipopipette game for `own`. A member who could only claim
/// an open seat turns nothing down: they hide the game.
pub fn pipopipette_exit(own: &UserId, game: &Game, cleared: Option<ClearedAs>) -> GameExit {
    if cleared.is_some() || game.is_finished() {
        return GameExit::None;
    }
    if game.is_waiting() {
        return if game.starter().as_ref() == Some(own) {
            GameExit::Cancel
        } else if !game.view().players.contains(own) {
            GameExit::Hide
        } else if game.can_join(own) {
            GameExit::Decline
        } else {
            GameExit::Leave
        };
    }
    if crate::games::opt_out::must_resign(own, game) {
        GameExit::Resign
    } else {
        GameExit::Hide
    }
}

/// Whether a Pipopipette game its user left still needs their `GameResign`: it
/// is played with them in it, and none is sending.
pub fn left_game_resigns(own: &UserId, game: &Game, resign_sending: bool) -> bool {
    !resign_sending && game.is_active() && crate::games::opt_out::must_resign(own, game)
}

/// game-exit: An answer of the referee beats a cancel. How the game stays
/// cleared once an answer says it has `move_number` accepted moves. A game the
/// user cancelled that turns out to be played is live again, unless they no
/// longer play Vyrds: then it is one they left, and the referee is owed their
/// resignation.
pub fn cleared_after_answer(
    cleared: ClearedAs,
    move_number: u32,
    plays: bool,
) -> Option<ClearedAs> {
    match cleared {
        ClearedAs::LeftUnopened if move_number > 0 && plays => None,
        ClearedAs::LeftUnopened if move_number > 0 => Some(ClearedAs::Left),
        cleared => Some(cleared),
    }
}

/// game-exit: A played game can be left while the referee is away. Whether a
/// sealed resignation is due: the user holds a seat and left the game, the
/// referee opened it and has not ended it, and none was sealed at this move
/// number to this key of the referee yet.
pub fn resignation_due(
    seated: bool,
    facts: VyrdsFacts,
    move_number: u32,
    referee_key_id: &[u8],
    last: Option<(u32, &[u8])>,
) -> bool {
    seated
        && facts.opened
        && !facts.ended
        && facts.cleared.is_some_and(|cleared| match cleared {
            ClearedAs::Hidden => false,
            ClearedAs::LeftUnopened => move_number == 0,
            ClearedAs::Left => true,
        })
        && last != Some((move_number, referee_key_id))
}
