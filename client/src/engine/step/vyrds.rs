//! vyrds-games: the device's pure rules for the seats of a Vyrds game and for
//! its device key (change `vyrds-games`). The seats themselves are folded by
//! `protocol::vyrds_games::Seats`, the rule the referee uses too.

use protocol::vyrds_games::{SeatPhase, Seats};

/// vyrds-games: Only Vyrds players are offered and invited. Whether a device
/// answers a Vyrds game with one `GameResign`: its user has Vyrds off, is an
/// invitee who has not answered, and no resign of theirs is already sending.
pub fn declines<U: Clone + PartialEq>(
    plays_vyrds: bool,
    own: &U,
    seats: &Seats<U>,
    resign_sending: bool,
) -> bool {
    !plays_vyrds && !resign_sending && seats.can_join(own)
}

/// Whether `own` takes part in a Vyrds game that is waiting or being played:
/// the starter or a joined invitee while seats fill, a player once active.
pub fn takes_part<U: Clone + PartialEq>(own: &U, seats: &Seats<U>) -> bool {
    match seats.phase() {
        SeatPhase::Waiting => seats.joined().contains(own),
        SeatPhase::Active => seats.is_player(own),
        SeatPhase::Cancelled => false,
    }
}

/// vyrds-games: A device announces its Vyrds key. Whether the key is due in a
/// game group: the device never posted there since it was last added, or it
/// posted another key.
pub fn key_post_due(posted: Option<&[u8]>, current: &[u8]) -> bool {
    posted != Some(current)
}

/// Whether `own` may resign a Vyrds game with a `GameResign`: only while the
/// seats fill, as an invitee who declines or leaves, or as the starter who
/// cancels. After activation a resignation is a sealed move to the referee.
pub fn can_decline<U: Clone + PartialEq>(own: &U, seats: &Seats<U>) -> bool {
    seats.phase() == SeatPhase::Waiting && (seats.can_join(own) || seats.joined().contains(own))
}
