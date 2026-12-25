//! vyrds-games: Vyrds payloads are bytes to vyajena. The few things the
//! device core reads from `vyrds.v1` bytes, and the one message it builds:
//! whether a table holds a rack, whether a game has ended, the preview of a
//! move, and a resignation. Everything else passes through untouched.

use vyrds_proto::view::holds_rack;
use vyrds_proto::{Message as _, v1};
use vyrds_table::{GAME_ID_LEN, Table, read_ruleset_bytes};

/// vyrds-games: The public view carries no rack. Whether `view` may be kept
/// as a table for everyone: it reads as a view and holds no rack tile.
pub fn public_view_is_clean(view: &[u8]) -> bool {
    matches!(holds_rack(view), Ok(false))
}

/// Whether the game `view` shows has ended. Bytes that are no view have not.
pub fn has_ended(view: &[u8]) -> bool {
    v1::GameView::decode(view).is_ok_and(|view| view.state() == v1::GameState::Ended)
}

/// vyrds-games: Turning Vyrds off resigns unfinished games. A resignation, as
/// the `vyrds.v1` move a device seals to the referee.
pub fn resignation() -> Vec<u8> {
    v1::Move {
        kind: Some(v1::r#move::Kind::Resign(v1::ResignMove {})),
    }
    .encode_to_vec()
}

/// What `vyrds_move` would score on the game `view` shows, as the bytes of a
/// `vyrds.v1` move preview, by the rules crate the referee judges with. The
/// words are not looked up: the device holds no word list, and the preview
/// says so. `None` when the view or the ruleset cannot be read.
pub fn preview(
    game_id: &[u8; GAME_ID_LEN],
    view: &[u8],
    ruleset: &[u8],
    vyrds_move: &[u8],
) -> Option<Vec<u8>> {
    let ruleset = read_ruleset_bytes(ruleset).ok()?;
    let table = Table::read_bytes(view, game_id, &ruleset, &|_| None).ok()?;
    Some(table.preview_bytes(vyrds_move, None))
}
