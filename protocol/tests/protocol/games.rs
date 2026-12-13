use protocol::games::{
    GAME_ID_LEN, MAX_BOX_SIDE, MAX_PLAYERS, MIN_BOX_SIDE, box_grid_in_bounds, box_side_in_bounds,
    clamp_box_side_max, player_count_in_bounds,
};

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn the_game_bounds_are_the_owners() {
    // A game_id is 16 random bytes (la-pipopipette: A game is its encrypted event log).
    assert_eq!(GAME_ID_LEN, 16);
    // Each side 2 .. 25 (hard ceiling); players 2 ..= 8 (owner, 2026-12-13).
    assert_eq!(MIN_BOX_SIDE, 2);
    assert_eq!(MAX_BOX_SIDE, 25);
    assert_eq!(MAX_PLAYERS, 8);
}

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn box_grid_bounds_reject_out_of_range() {
    assert!(box_grid_in_bounds(2, 2));
    assert!(box_grid_in_bounds(5, 7));
    assert!(box_grid_in_bounds(25, 25));
    assert!(!box_grid_in_bounds(1, 2));
    assert!(!box_grid_in_bounds(2, 1));
    assert!(!box_grid_in_bounds(26, 25));
    assert!(!box_grid_in_bounds(25, 26));
    // The per-side helper agrees with the grid helper.
    assert!(box_side_in_bounds(2) && box_side_in_bounds(25));
    assert!(!box_side_in_bounds(1) && !box_side_in_bounds(26));
}

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn a_config_box_max_is_clamped_into_the_hard_bounds() {
    // Below the floor clamps up, above the ceiling clamps down, in range is kept.
    assert_eq!(clamp_box_side_max(0), MIN_BOX_SIDE);
    assert_eq!(clamp_box_side_max(1), MIN_BOX_SIDE);
    assert_eq!(clamp_box_side_max(2), 2);
    assert_eq!(clamp_box_side_max(10), 10);
    assert_eq!(clamp_box_side_max(25), 25);
    assert_eq!(clamp_box_side_max(26), MAX_BOX_SIDE);
    assert_eq!(clamp_box_side_max(1000), MAX_BOX_SIDE);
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
