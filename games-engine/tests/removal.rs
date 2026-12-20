//! hidden-game-groups: Removal from a game group never decides a game. A
//! player's removal from the hidden game group voids the game: no winner, no
//! loser, nobody resigned, and no timeout across it.

use games_engine::{Edge, Event, EventKind, Game, GameResult};

fn at(actor: &'static str, kind: EventKind<&'static str>, ms: i64) -> Event<&'static str> {
    Event {
        actor,
        kind,
        accepted_at_ms: ms,
    }
}

fn start(players: &[&'static str], move_timeout_ms: u32) -> Event<&'static str> {
    at(
        players[0],
        EventKind::Start {
            box_rows: 2,
            box_cols: 2,
            players: players.to_vec(),
            open_seats: 0,
            move_timeout_ms,
        },
        0,
    )
}

fn active(players: &[&'static str], move_timeout_ms: u32) -> Vec<Event<&'static str>> {
    let mut events = vec![start(players, move_timeout_ms)];
    for player in &players[1..] {
        events.push(at(player, EventKind::Join, 0));
    }
    events
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[test]
fn a_removed_player_voids_the_game_with_no_winner() {
    let mut events = active(&["alice", "bob"], 0);
    events.push(at(
        "alice",
        EventKind::Move {
            move_number: 0,
            edge: Edge::horizontal(0, 0),
        },
        10,
    ));
    events.push(at("bob", EventKind::Removed, 20));
    let game = Game::fold(&events);
    assert!(game.is_finished());
    assert_eq!(game.result(), Some(GameResult::Void));
    assert!(
        game.view().resigned.is_empty(),
        "nobody is resigned by a removal"
    );
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[test]
fn a_three_player_game_is_void_too() {
    let mut events = active(&["alice", "bob", "carol"], 0);
    events.push(at("carol", EventKind::Removed, 5));
    assert_eq!(Game::fold(&events).result(), Some(GameResult::Void));
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[test]
fn a_waiting_game_of_the_removed_invitee_is_void() {
    let game = Game::fold(&[
        start(&["alice", "bob"], 0),
        at("bob", EventKind::Removed, 5),
    ]);
    assert_eq!(game.result(), Some(GameResult::Void));
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[test]
fn removing_a_spectator_or_after_the_end_changes_nothing() {
    let mut events = active(&["alice", "bob"], 0);
    events.push(at("carol", EventKind::Removed, 5));
    let game = Game::fold(&events);
    assert!(
        game.is_active() && !game.is_finished(),
        "carol never played"
    );

    let mut resigned = active(&["alice", "bob"], 0);
    resigned.push(at("bob", EventKind::Resign, 5));
    resigned.push(at("bob", EventKind::Removed, 6));
    assert_eq!(
        Game::fold(&resigned).result(),
        Some(GameResult::Winner("alice")),
        "the leaver resigned first: Alice's win stands"
    );
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[test]
fn no_timeout_is_claimed_across_the_removal() {
    let mut events = active(&["alice", "bob"], 1_000);
    events.push(at(
        "alice",
        EventKind::Move {
            move_number: 0,
            edge: Edge::horizontal(0, 0),
        },
        100,
    ));
    events.push(at("bob", EventKind::Removed, 500));
    events.push(at("alice", EventKind::Timeout, 5_000));
    let game = Game::fold(&events);
    assert_eq!(game.result(), Some(GameResult::Void));
    assert!(game.view().resigned.is_empty(), "Bob is never resigned");
}
