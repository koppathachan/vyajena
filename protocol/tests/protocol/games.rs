use protocol::games::{
    GAME_ID_LEN, MAX_BOX_COLS, MAX_BOX_ROWS, MAX_PLAYERS, MIN_BOX_COLS, MIN_BOX_ROWS,
    box_grid_in_bounds, player_count_in_bounds,
};

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn the_game_bounds_are_the_owners() {
    // A game_id is 16 random bytes (la-pipopipette: A game is its encrypted event log).
    assert_eq!(GAME_ID_LEN, 16);
    // Boxes 2×2 .. 16×16; players 2 ..= 8 (owner OD6, 2026-12-13).
    assert_eq!((MIN_BOX_ROWS, MIN_BOX_COLS), (2, 2));
    assert_eq!((MAX_BOX_ROWS, MAX_BOX_COLS), (16, 16));
    assert_eq!(MAX_PLAYERS, 8);
}

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn box_grid_bounds_reject_out_of_range() {
    assert!(box_grid_in_bounds(2, 2));
    assert!(box_grid_in_bounds(5, 7));
    assert!(box_grid_in_bounds(16, 16));
    assert!(!box_grid_in_bounds(1, 2));
    assert!(!box_grid_in_bounds(2, 1));
    assert!(!box_grid_in_bounds(17, 16));
    assert!(!box_grid_in_bounds(16, 17));
}

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn player_count_bounds_require_two_to_max() {
    assert!(!player_count_in_bounds(0));
    assert!(!player_count_in_bounds(1));
    assert!(player_count_in_bounds(2));
    assert!(player_count_in_bounds(MAX_PLAYERS));
    assert!(!player_count_in_bounds(MAX_PLAYERS + 1));
}
