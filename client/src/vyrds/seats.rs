//! vyrds-games: Seats are filled with the game events. What the UI reads of
//! the seats of one Vyrds game.

pub use protocol::vyrds_games::SeatPhase;
use protocol::vyrds_games::Seats;

use crate::events::UserId;

/// The seats of one Vyrds game, for the viewer `you`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyrdsSeatsView {
    /// The 16-byte game id.
    pub game_id: [u8; 16],
    /// Where the seats stand: waiting for answers, active or cancelled.
    pub phase: SeatPhase,
    /// The user who started the game.
    pub starter: Option<UserId>,
    /// The players who have joined so far, in start order.
    pub joined: Vec<UserId>,
    /// The invitees who have not answered yet, in start order.
    pub waiting_for: Vec<UserId>,
    /// The invitees who declined, in the order they did.
    pub declined: Vec<UserId>,
    /// The order of play once the game is active; empty until then.
    pub order: Vec<UserId>,
    /// You are an invitee who has not answered.
    pub you_can_join: bool,
    /// You started the game and enough players have joined to begin it early.
    pub you_can_begin: bool,
    /// You hold a seat of the active game.
    pub you_are_player: bool,
}

impl VyrdsSeatsView {
    /// The view of `seats` for `you`.
    pub fn from_seats(game_id: [u8; 16], seats: &Seats<UserId>, you: &UserId) -> Self {
        Self {
            game_id,
            phase: seats.phase(),
            starter: seats.starter().cloned(),
            joined: seats.joined(),
            waiting_for: seats.waiting_for(),
            declined: seats.declined().to_vec(),
            order: seats.order(),
            you_can_join: seats.can_join(you),
            you_can_begin: seats.can_begin(you),
            you_are_player: seats.is_player(you),
        }
    }
}
