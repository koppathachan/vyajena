//! no-games: the rules of a user's "no games for me" switch (change
//! `no-games-switch`). Pure: the engine and the client read the facts from the
//! store and act on the verdict.

use super::content::{DecodedGameEvent, GameAction};
use super::engine::Game;
use crate::events::UserId;

/// Whether an opted-out device declines `game` (no-games: An opted-out device
/// declines invites): its user has games off, is a named invitee other than the
/// starter, can still join (no `GameJoin` or `GameResign` of theirs is folded),
/// and no resign of theirs is already sending.
pub fn declines(games_off: bool, own: &UserId, game: &Game, resign_sending: bool) -> bool {
    games_off && !resign_sending && game.is_named_invitee(own) && game.can_join(own)
}

/// Whether a device may send `content` into a conversation (no-games: An
/// opted-out device stays silent in a game group). With games off it sends
/// nothing into a game group, and no game event anywhere but a resign.
pub fn may_send(
    games_off: bool,
    in_game_group: bool,
    game_event: Option<&DecodedGameEvent>,
) -> bool {
    if !games_off {
        return true;
    }
    if in_game_group {
        return false;
    }
    game_event.is_none_or(|event| matches!(event.action, GameAction::Resign))
}

/// Whether the user must resign `game` before turning games off (no-games:
/// Turning games off resigns unfinished games): it is not finished, and they
/// are in its roster (a player, the starter, a named invitee who has not
/// declined, or a seat claimer) and have not resigned.
pub fn must_resign(own: &UserId, game: &Game) -> bool {
    if game.is_finished() {
        return false;
    }
    let view = game.view();
    view.players.contains(own) && !view.resigned.contains(own)
}
