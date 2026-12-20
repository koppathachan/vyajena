//! la-pipopipette: A named invitee declines before activation.

use games_engine::{Event, EventKind, Game, GameResult};

fn event(actor: &'static str, kind: EventKind<&'static str>) -> Event<&'static str> {
    Event {
        actor,
        kind,
        accepted_at_ms: 0,
    }
}

fn start(players: &[&'static str], open_seats: u32) -> Event<&'static str> {
    event(
        players[0],
        EventKind::Start {
            box_rows: 3,
            box_cols: 3,
            players: players.to_vec(),
            open_seats,
            move_timeout_ms: 0,
        },
    )
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn a_declined_dm_invite_cancels_the_game() {
    let game = Game::fold(&[start(&["alice", "bob"], 0), event("bob", EventKind::Resign)]);
    assert!(game.is_finished());
    assert!(!game.is_active());
    assert_eq!(game.result(), Some(GameResult::NoContest));
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn a_group_game_activates_without_the_decliner() {
    let game = Game::fold(&[
        start(&["alice", "bob", "carol"], 0),
        event("bob", EventKind::Resign),
        event("carol", EventKind::Join),
    ]);
    assert!(game.is_active());
    assert_eq!(game.player_on_turn(), Some("alice"));
    assert_eq!(game.joined_count(), 2);
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn a_declined_invitee_cannot_join_later_or_claim_a_seat() {
    let mut game = Game::fold(&[
        start(&["alice", "bob", "carol"], 1),
        event("bob", EventKind::Resign),
    ]);
    assert!(!game.can_join(&"bob"));
    assert!(!game.apply(&event("bob", EventKind::Join)));
    assert!(game.is_waiting());
    assert!(game.apply(&event("dave", EventKind::Join)));
    assert!(game.apply(&event("carol", EventKind::Join)));
    assert!(game.is_active());
    assert_eq!(game.joined_count(), 3);
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn an_open_seat_keeps_a_declined_two_player_game_alive() {
    let game = Game::fold(&[start(&["alice", "bob"], 1), event("bob", EventKind::Resign)]);
    assert!(game.is_waiting());
    assert!(!game.is_finished());
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn a_joined_invitee_withdraws_before_activation() {
    let mut game = Game::fold(&[
        start(&["alice", "bob", "carol"], 0),
        event("bob", EventKind::Join),
    ]);
    assert!(game.apply(&event("bob", EventKind::Resign)));
    assert!(!game.can_join(&"bob"));
    assert!(!game.view().players.contains(&"bob"));
    assert!(!game.apply(&event("bob", EventKind::Join)));
    assert!(game.apply(&event("carol", EventKind::Join)));
    assert!(game.is_active());
    assert_eq!(game.view().players, vec!["alice", "carol"]);
}

// spec: la-pipopipette/a-named-invitee-declines-before-activation
#[test]
fn the_game_cancels_once_too_few_invitees_remain() {
    let game = Game::fold(&[
        start(&["alice", "bob", "carol"], 0),
        event("bob", EventKind::Join),
        event("bob", EventKind::Resign),
        event("carol", EventKind::Resign),
    ]);
    assert!(game.is_finished());
    assert_eq!(game.result(), Some(GameResult::NoContest));
}
