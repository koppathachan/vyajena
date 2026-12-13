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

/// The fewest boxes a board may have on each side (owner, 2026-12-13): a 2×2 box
/// grid, the smallest game worth playing.
pub const MIN_BOX_SIDE: u32 = 2;

/// The absolute hard ceiling on each box side (owner, 2026-12-13): 25, so at most
/// a 25×25 board (625 boxes). The *effective* per-side maximum is whatever the
/// server advertises in `ServerInfo.Limits.max_game_box_rows` / `_cols`, always
/// clamped into `[MIN_BOX_SIDE, MAX_BOX_SIDE]` (see [`clamp_box_side_max`]); a
/// receiving client rejects any board beyond this hard ceiling regardless. The
/// Flutter board pans and zooms so even a 25×25 grid stays navigable on a phone.
pub const MAX_BOX_SIDE: u32 = 25;

/// The most players a single game may have (owner, 2026-12-13): 8. The fewest is
/// always 2 (a game needs an opponent); the named-player count plus the open-seat
/// count must fall in `2 ..= MAX_PLAYERS`.
pub const MAX_PLAYERS: u32 = 8;

/// Clamp a config-supplied per-side maximum into `[MIN_BOX_SIDE, MAX_BOX_SIDE]`
/// (la-pipopipette: Board-size and player-count bounds). The server reads its
/// configured board max at startup and advertises the clamped value; a client
/// that reads it never offers a side outside the hard bounds.
pub fn clamp_box_side_max(side: u32) -> u32 {
    side.clamp(MIN_BOX_SIDE, MAX_BOX_SIDE)
}

/// Whether a single box side is within the absolute hard bounds
/// `[MIN_BOX_SIDE, MAX_BOX_SIDE]` inclusive.
pub fn box_side_in_bounds(side: u32) -> bool {
    (MIN_BOX_SIDE..=MAX_BOX_SIDE).contains(&side)
}

/// Whether a box-grid size is within the absolute hard bounds (la-pipopipette:
/// Board-size and player-count bounds). Both sides must be in
/// `[MIN_BOX_SIDE, MAX_BOX_SIDE]` inclusive. The server-advertised per-side max
/// (never above `MAX_BOX_SIDE`) is enforced separately, by the composing client.
pub fn box_grid_in_bounds(box_rows: u32, box_cols: u32) -> bool {
    box_side_in_bounds(box_rows) && box_side_in_bounds(box_cols)
}

/// Whether a resolved player count is within bounds (la-pipopipette: Board-size
/// and player-count bounds): at least 2, at most [`MAX_PLAYERS`].
pub fn player_count_in_bounds(players: u32) -> bool {
    (2..=MAX_PLAYERS).contains(&players)
}
