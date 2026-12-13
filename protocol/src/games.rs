//! la-pipopipette: shared bounds for in-conversation games (change
//! `la-pipopipette`). The game-id length, the box-grid bounds and the maximum
//! player count live here once, so the core enforces the same limits when it
//! composes a `GameStart` and when it folds a received one (la-pipopipette:
//! Board-size and player-count bounds). No game logic lives here — only the
//! numbers both a composing and a receiving client must agree on; the pure
//! engine itself is in the core.

/// The length of a `game_id`, in bytes: 16 random bytes, client-generated,
/// unique per game (la-pipopipette: A game is its encrypted event log).
pub const GAME_ID_LEN: usize = 16;

/// The fewest boxes a board may have on each axis (owner, 2026-12-13): a 2×2
/// box grid, the smallest game worth playing.
pub const MIN_BOX_ROWS: u32 = 2;
/// The fewest boxes on the horizontal axis; see [`MIN_BOX_ROWS`].
pub const MIN_BOX_COLS: u32 = 2;

/// The most boxes a board may have on each axis (owner OD6, 2026-12-13): 16, so
/// anything from 2×2 up to 16×16 (256 boxes). 16 is the cap, not a fixed size;
/// the Flutter board pans and zooms so a large grid stays navigable on a phone.
pub const MAX_BOX_ROWS: u32 = 16;
/// The most boxes on the horizontal axis; see [`MAX_BOX_ROWS`].
pub const MAX_BOX_COLS: u32 = 16;

/// The most players a single game may have (owner, 2026-12-13): 8. The fewest is
/// always 2 (a game needs an opponent); the named-player count plus the open-seat
/// count must fall in `2 ..= MAX_PLAYERS`.
pub const MAX_PLAYERS: u32 = 8;

/// Whether a box-grid size is within bounds (la-pipopipette: Board-size and
/// player-count bounds). Both axes must be in `[MIN, MAX]` inclusive.
pub fn box_grid_in_bounds(box_rows: u32, box_cols: u32) -> bool {
    (MIN_BOX_ROWS..=MAX_BOX_ROWS).contains(&box_rows)
        && (MIN_BOX_COLS..=MAX_BOX_COLS).contains(&box_cols)
}

/// Whether a resolved player count is within bounds (la-pipopipette: Board-size
/// and player-count bounds): at least 2, at most [`MAX_PLAYERS`].
pub fn player_count_in_bounds(players: u32) -> bool {
    (2..=MAX_PLAYERS).contains(&players)
}
