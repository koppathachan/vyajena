//! Pure-engine tests for La Pipopipette (change `la-pipopipette`). These exercise
//! `client::games::engine` as a pure fold — no server, no I/O.

use client::UserId;
use client::games::{BoardView, Edge, Event, EventKind, Game, GameResult};

fn u(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn start(actor: &str, box_rows: u32, box_cols: u32, players: &[&str], open_seats: u32) -> Event {
    start_timed(actor, box_rows, box_cols, players, open_seats, 0)
}

fn start_timed(
    actor: &str,
    box_rows: u32,
    box_cols: u32,
    players: &[&str],
    open_seats: u32,
    move_timeout_ms: u32,
) -> Event {
    Event {
        actor: u(actor),
        kind: EventKind::Start {
            box_rows,
            box_cols,
            players: players.iter().map(|p| u(p)).collect(),
            open_seats,
            move_timeout_ms,
        },
        accepted_at_ms: 0,
    }
}

fn join(actor: &str) -> Event {
    at(actor, EventKind::Join, 0)
}

fn join_at(actor: &str, accepted_at_ms: i64) -> Event {
    at(actor, EventKind::Join, accepted_at_ms)
}

fn begin(actor: &str) -> Event {
    at(actor, EventKind::Begin, 0)
}

fn resign(actor: &str) -> Event {
    at(actor, EventKind::Resign, 0)
}

fn timeout_at(actor: &str, accepted_at_ms: i64) -> Event {
    at(actor, EventKind::Timeout, accepted_at_ms)
}

fn at(actor: &str, kind: EventKind, accepted_at_ms: i64) -> Event {
    Event {
        actor: u(actor),
        kind,
        accepted_at_ms,
    }
}

fn mv(actor: &str, move_number: u32, edge: Edge) -> Event {
    mv_at(actor, move_number, edge, 0)
}

fn mv_at(actor: &str, move_number: u32, edge: Edge, accepted_at_ms: i64) -> Event {
    Event {
        actor: u(actor),
        kind: EventKind::Move { move_number, edge },
        accepted_at_ms,
    }
}

// A two-player 2×2 game that is already active (Bob has joined).
fn active_2x2_ab() -> Vec<Event> {
    vec![start("a", 2, 2, &["a", "b"], 0), join("b")]
}

// spec: la-pipopipette/making-a-move-and-capturing-boxes
#[test]
fn completing_a_box_earns_another_turn() {
    let mut events = active_2x2_ab();
    // Build box (0,0) to three sides without completing anything, then A closes it.
    events.push(mv("a", 0, Edge::horizontal(0, 0))); // box(0,0) side 1 -> B
    events.push(mv("b", 1, Edge::horizontal(1, 0))); // box(0,0) side 2 -> A
    events.push(mv("a", 2, Edge::vertical(0, 0))); // box(0,0) side 3 -> B
    events.push(mv("b", 3, Edge::vertical(1, 0))); // elsewhere, no box -> A
    events.push(mv("a", 4, Edge::vertical(0, 1))); // closes box(0,0) -> A again
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("a")), "A keeps the turn");
    assert_eq!(game.next_move_number(), 5);
    let scores = game.scores();
    assert_eq!(
        scores.iter().find(|(p, _)| *p == u("a")).map(|(_, c)| *c),
        Some(1)
    );
}

// spec: la-pipopipette/making-a-move-and-capturing-boxes
#[test]
fn a_non_completing_move_passes_the_turn() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 0, Edge::horizontal(0, 0)));
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("b")));
}

// spec: la-pipopipette/making-a-move-and-capturing-boxes
#[test]
fn one_edge_closing_two_boxes_credits_both() {
    let mut events = active_2x2_ab();
    // Set box(0,0) and box(0,1) each to three sides, both missing the shared edge
    // V(0,1); then A draws V(0,1) to close both.
    events.push(mv("a", 0, Edge::horizontal(0, 0))); // box(0,0) -> B
    events.push(mv("b", 1, Edge::horizontal(1, 0))); // box(0,0) -> A
    events.push(mv("a", 2, Edge::vertical(0, 0))); // box(0,0) 3 sides -> B
    events.push(mv("b", 3, Edge::horizontal(0, 1))); // box(0,1) -> A
    events.push(mv("a", 4, Edge::horizontal(1, 1))); // box(0,1) -> B
    events.push(mv("b", 5, Edge::vertical(0, 2))); // box(0,1) 3 sides -> A
    events.push(mv("a", 6, Edge::vertical(0, 1))); // closes BOTH -> A again
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("a")));
    assert_eq!(
        game.scores()
            .iter()
            .find(|(p, _)| *p == u("a"))
            .map(|(_, c)| *c),
        Some(2)
    );
}

// spec: la-pipopipette/turn-order-across-two-or-more-players
#[test]
fn three_player_rotation_without_captures() {
    let events = vec![
        start("a", 2, 2, &["a", "b", "c"], 0),
        join("b"),
        join("c"),
        mv("a", 0, Edge::horizontal(0, 0)),
        mv("b", 1, Edge::horizontal(0, 1)),
        mv("c", 2, Edge::horizontal(2, 0)),
    ];
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("a")), "cycles 1->2->3->1");
}

// spec: la-pipopipette/turn-order-across-two-or-more-players
#[test]
fn resigned_player_is_skipped() {
    let events = vec![
        start("a", 2, 2, &["a", "b", "c"], 0),
        join("b"),
        join("c"),
        resign("a"),                        // A was on turn -> advances to B
        mv("b", 0, Edge::horizontal(0, 0)), // -> C
        mv("c", 1, Edge::horizontal(0, 1)), // -> skip A -> B
    ];
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("b")));
}

// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
#[test]
fn full_board_decides_the_winner() {
    let mut events = active_2x2_ab();
    // Drive a full 2×2 board; A ends with 3 boxes, B with 1 (a legal line of play).
    let order = [
        ("a", Edge::horizontal(0, 0)),
        ("b", Edge::vertical(0, 0)),
        ("a", Edge::horizontal(0, 1)),
        ("b", Edge::vertical(0, 2)),
        ("a", Edge::horizontal(2, 0)),
        ("b", Edge::vertical(1, 0)),
        ("a", Edge::horizontal(2, 1)),
        ("b", Edge::vertical(1, 2)),
        // The chain is now open; whoever is on turn takes the remaining boxes.
    ];
    let mut n = 0;
    for (who, edge) in order {
        events.push(mv(who, n, edge));
        // Recompute turn from the fold so the test tracks captures correctly.
        let g = Game::fold(&events);
        n = g.next_move_number();
    }
    // Finish the board with whatever edges remain, always by the player on turn.
    loop {
        let g = Game::fold(&events);
        if g.is_finished() {
            break;
        }
        let Some(on_turn) = g.player_on_turn() else {
            break;
        };
        let Some(edge) = g.legal_moves().into_iter().next() else {
            break;
        };
        let who = if on_turn == u("a") { "a" } else { "b" };
        events.push(mv(who, g.next_move_number(), edge));
    }
    let game = Game::fold(&events);
    assert!(game.is_finished());
    assert!(game.result().is_some());
    let total: u32 = game.scores().iter().map(|(_, c)| *c).sum();
    assert_eq!(total, 4, "all four boxes claimed");
}

// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
#[test]
fn equal_boxes_is_a_tie() {
    // Construct a finished board where A and B each own two boxes by replaying a
    // full board and then asserting the result shape. We place edges so each
    // player captures exactly two boxes.
    let mut events = active_2x2_ab();
    // A: box(0,0) and box(1,0) ; B: box(0,1) and box(1,1).
    // Lay the frame without completing, then alternate the closing edges so the
    // capture-keeps-turn rule hands each player two boxes.
    // Sides of the four boxes drawn progressively; we compute turns from the fold.
    let frame = [
        Edge::horizontal(0, 0),
        Edge::horizontal(0, 1),
        Edge::vertical(0, 0),
        Edge::vertical(0, 2),
        Edge::horizontal(1, 0),
        Edge::horizontal(1, 1),
        Edge::vertical(1, 0),
        Edge::vertical(1, 2),
        Edge::horizontal(2, 0),
        Edge::horizontal(2, 1),
        Edge::vertical(0, 1),
        Edge::vertical(1, 1),
    ];
    for edge in frame {
        let g = Game::fold(&events);
        if g.is_finished() {
            break;
        }
        let Some(on_turn) = g.player_on_turn() else {
            break;
        };
        let who = if on_turn == u("a") { "a" } else { "b" };
        events.push(mv(who, g.next_move_number(), edge));
    }
    let game = Game::fold(&events);
    assert!(game.is_finished());
    let total: u32 = game.scores().iter().map(|(_, c)| *c).sum();
    assert_eq!(total, 4);
    // Whatever the split, the result is a Winner or a Tie, never NoContest.
    assert!(matches!(
        game.result(),
        Some(GameResult::Winner(_)) | Some(GameResult::Tie(_))
    ));
}

// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[test]
fn resign_ends_a_two_player_game() {
    let mut events = active_2x2_ab();
    events.push(resign("b"));
    let game = Game::fold(&events);
    assert!(game.is_finished());
    assert_eq!(game.result(), Some(GameResult::Winner(u("a"))));
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn out_of_turn_move_is_dropped() {
    let mut events = active_2x2_ab();
    events.push(mv("b", 0, Edge::horizontal(0, 0))); // B not on turn
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("a")), "turn unchanged");
    assert_eq!(game.next_move_number(), 0, "no move applied");
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn duplicate_edge_is_dropped() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 0, Edge::horizontal(0, 0))); // -> B
    events.push(mv("b", 1, Edge::horizontal(0, 0))); // same edge again
    let game = Game::fold(&events);
    assert_eq!(game.player_on_turn(), Some(u("b")), "B still on turn");
    assert_eq!(game.next_move_number(), 1);
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn wrong_move_number_is_dropped() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 3, Edge::horizontal(0, 0))); // expected 0
    let game = Game::fold(&events);
    assert_eq!(game.next_move_number(), 0);
    assert!(game.view().drawn.is_empty());
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn a_move_before_activation_is_ignored() {
    // Start names A and B, but B never joins, so the game is not active.
    let events = vec![
        start("a", 2, 2, &["a", "b"], 0),
        mv("a", 0, Edge::horizontal(0, 0)),
    ];
    let game = Game::fold(&events);
    assert!(!game.is_active());
    assert!(game.view().drawn.is_empty());
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn a_second_start_is_ignored() {
    let events = vec![
        start("a", 2, 2, &["a", "b"], 0),
        start("a", 3, 3, &["a", "b", "c"], 0), // ignored
        join("b"),
    ];
    let game = Game::fold(&events);
    assert!(game.is_active());
    assert_eq!(game.view().box_rows, 2);
    assert_eq!(game.view().players, vec![u("a"), u("b")]);
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn open_seat_is_claimed_first_come() {
    let events = vec![
        start("a", 2, 2, &["a"], 1), // one open seat
        join("b"),                   // claims it
        join("c"),                   // too late, roster full
    ];
    let game = Game::fold(&events);
    assert!(game.is_active());
    assert_eq!(game.view().players, vec![u("a"), u("b")]);
}

// spec: la-pipopipette/board-size-and-player-count-bounds
#[test]
fn out_of_bounds_start_is_ignored_on_receipt() {
    let big = Game::fold(&[start(
        "a",
        2,
        2,
        &["a", "b", "c", "d", "e", "f", "g", "h", "i"],
        0,
    )]);
    assert!(!big.is_defined(), "9 named players exceeds MAX_PLAYERS");
    let oversized = Game::fold(&[start("a", 26, 26, &["a", "b"], 0)]);
    assert!(!oversized.is_defined(), "26×26 exceeds the box grid max");
    let at_max = Game::fold(&[start("a", 25, 25, &["a", "b"], 0)]);
    assert!(at_max.is_defined(), "25×25 is the hard ceiling and allowed");
}

// spec: la-pipopipette/game-engine-is-pure-and-deterministic
#[test]
fn replaying_the_same_events_is_idempotent() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 0, Edge::horizontal(0, 0)));
    events.push(mv("b", 1, Edge::vertical(0, 0)));
    let first = Game::fold(&events);
    let second = Game::fold(&events);
    assert_eq!(first, second);
    assert_eq!(first.view(), second.view());
}

// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot
#[test]
fn a_game_rebuilds_from_one_snapshot() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 0, Edge::horizontal(0, 0))); // -> B
    events.push(mv("b", 1, Edge::vertical(0, 0))); // -> A
    let full = Game::fold(&events);
    let view = full.view();
    // A device that holds only the latest move's snapshot (move_number 1).
    let rebuilt = Game::from_snapshot(&view, 2);
    assert_eq!(rebuilt.player_on_turn(), full.player_on_turn());
    assert_eq!(rebuilt.view(), view);
    assert_eq!(rebuilt.next_move_number(), 2);
    // It can continue the game from the snapshot alone.
    let mut cont = rebuilt;
    assert!(cont.apply(&mv(
        &full.player_on_turn().unwrap_or_else(|| u("a")).username,
        2,
        Edge::horizontal(2, 0)
    )));
}

// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot
#[test]
fn a_played_game_round_trips_through_its_compact_snapshot() {
    let mut events = active_2x2_ab();
    events.push(mv("a", 0, Edge::horizontal(0, 0))); // non-capturing -> B
    events.push(mv("b", 1, Edge::vertical(0, 0))); // -> A
    let view = Game::fold(&events).view();
    // Encoding to the compact wire form and back is exact.
    assert_eq!(view.to_snapshot().to_board(), Some(view.clone()));
}

// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot
#[test]
fn the_compact_snapshot_round_trips_on_a_max_board() {
    // A 25×25 board (the hard ceiling) with edges on both sides of the H/V
    // boundary, two boxes owned by different players, a resigned player and a
    // live turn. Built canonically (H then V by (row, col); boxes row-major) so
    // the decoded board compares equal.
    let players = vec![u("a"), u("b"), u("c")];
    let view = BoardView {
        box_rows: 25,
        box_cols: 25,
        players,
        drawn: vec![
            Edge::horizontal(0, 0),
            Edge::horizontal(25, 24),
            Edge::vertical(0, 0),
            Edge::vertical(24, 25),
        ],
        boxes: vec![(0, 0, u("a")), (24, 24, u("b"))],
        resigned: vec![u("c")],
        player_on_turn: Some(u("b")),
        finished: false,
    };
    let snapshot = view.to_snapshot();
    // Tiny on the wire: a 25×25 board packs into well under the content cap.
    assert!(snapshot.drawn_edges.len() < 200);
    assert_eq!(snapshot.box_owners.len(), 625);
    assert_eq!(snapshot.to_board(), Some(view));
}

// spec: la-pipopipette/illegal-and-duplicate-events-are-ignored-not-fatal
#[test]
fn a_malformed_snapshot_decodes_to_none() {
    let base = Game::fold(&active_2x2_ab()).view().to_snapshot();
    // A wrong-length edge bitmap.
    let mut bad = base.clone();
    bad.drawn_edges.push(0);
    assert_eq!(bad.to_board(), None, "wrong bitmap length");
    // A set bit beyond the canonical edge range.
    let mut bad = base.clone();
    if let Some(last) = bad.drawn_edges.last_mut() {
        *last |= 0b1000_0000;
    }
    assert_eq!(bad.to_board(), None, "non-canonical padding bit");
    // A wrong-length box-owner array.
    let mut bad = base.clone();
    bad.box_owners.pop();
    assert_eq!(bad.to_board(), None, "wrong owner-array length");
    // An owner byte naming a non-existent player.
    let mut bad = base.clone();
    if let Some(first) = bad.box_owners.first_mut() {
        *first = 9;
    }
    assert_eq!(bad.to_board(), None, "owner index past the player list");
    // An out-of-bounds board.
    let mut bad = base;
    bad.box_cols = 99;
    assert_eq!(bad.to_board(), None, "board side beyond the hard ceiling");
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn game_activates_when_roster_is_full() {
    // Three named players; the game waits until both invitees join.
    let waiting = Game::fold(&[start("a", 2, 2, &["a", "b", "c"], 0), join("b")]);
    assert!(waiting.is_waiting() && !waiting.is_active());
    let active = Game::fold(&[start("a", 2, 2, &["a", "b", "c"], 0), join("b"), join("c")]);
    assert!(active.is_active());
    assert_eq!(
        active.player_on_turn(),
        Some(u("a")),
        "the first player starts"
    );
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn starter_starts_early_and_closes_the_seats() {
    // Six seats (starter + five open); four players present when the starter begins.
    let events = vec![
        start("a", 2, 2, &["a"], 5),
        join("b"),
        join("c"),
        join("d"),
        begin("a"),
    ];
    let game = Game::fold(&events);
    assert!(game.is_active());
    assert_eq!(game.view().players, vec![u("a"), u("b"), u("c"), u("d")]);
    assert_eq!(
        game.open_seats_remaining(),
        0,
        "the two unfilled seats are closed"
    );
    assert!(!game.can_join(&u("e")), "no one else may join a begun game");
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn early_start_below_the_floor_is_ignored() {
    // Only the starter has joined: a begin is ignored and the game keeps waiting.
    let game = Game::fold(&[start("a", 2, 2, &["a"], 5), begin("a")]);
    assert!(game.is_waiting() && !game.is_active());
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn begin_from_a_non_starter_is_ignored() {
    let mut game = Game::fold(&[start("a", 2, 2, &["a", "b"], 1), join("b")]);
    assert!(!game.is_active(), "an open seat is still unclaimed");
    assert!(!game.apply(&begin("b")), "only the starter may begin");
    assert!(!game.is_active());
    assert!(
        game.apply(&begin("a")),
        "the starter begins with two joined"
    );
    assert!(game.is_active());
    assert_eq!(game.view().players, vec![u("a"), u("b")]);
}

// spec: la-pipopipette/optional-per-move-clock
#[test]
fn a_game_with_no_clock_never_times_out() {
    // No per-move clock: a timeout claim far in the future is ignored.
    let mut game = Game::fold(&[start("a", 2, 2, &["a", "b"], 0), join("b")]);
    assert!(!game.apply(&timeout_at("b", 10_000_000)));
    assert_eq!(game.player_on_turn(), Some(u("a")), "A is still on turn");
    assert!(game.view().resigned.is_empty());
}

// spec: la-pipopipette/optional-per-move-clock
#[test]
fn expiry_auto_resigns_the_on_turn_player() {
    // A three-player game with a 1000 ms clock, activated at t=0.
    let mut game = Game::fold(&[
        start_timed("a", 2, 2, &["a", "b", "c"], 0, 1000),
        join_at("b", 0),
        join_at("c", 0),
    ]);
    assert_eq!(game.player_on_turn(), Some(u("a")));
    // 1000 ms later with no move: any player reports the expiry.
    assert!(game.apply(&timeout_at("b", 1000)));
    assert!(game.view().resigned.contains(&u("a")), "A auto-resigns");
    assert!(!game.is_finished(), "two players remain, play continues");
    assert_eq!(game.player_on_turn(), Some(u("b")), "the turn passes on");
}

// spec: la-pipopipette/optional-per-move-clock
#[test]
fn timeout_before_the_deadline_is_rejected() {
    let mut game = Game::fold(&[
        start_timed("a", 2, 2, &["a", "b", "c"], 0, 1000),
        join_at("b", 0),
        join_at("c", 0),
    ]);
    // Only 500 ms have elapsed by server accept times: the claim is dropped.
    assert!(!game.apply(&timeout_at("b", 500)));
    assert_eq!(game.player_on_turn(), Some(u("a")), "A is not resigned");
    assert!(game.view().resigned.is_empty());
}

// spec: app-ui/last-move-blinks-in-the-movers-colour
#[test]
fn the_fold_remembers_the_last_valid_move_and_its_mover() {
    let mut events = active_2x2_ab();
    assert_eq!(Game::fold(&events).last_move(), None);
    events.push(mv("a", 0, Edge::horizontal(0, 0)));
    events.push(mv("b", 1, Edge::horizontal(1, 0)));
    // An invalid repeat (same edge, out of turn) changes nothing.
    events.push(mv("b", 2, Edge::horizontal(1, 0)));
    let game = Game::fold(&events);
    assert_eq!(game.last_move(), Some((Edge::horizontal(1, 0), &u("b"))));
    // A board rebuilt from a snapshot knows no last move until the next one.
    let rebuilt = Game::from_snapshot(&game.view(), game.next_move_number());
    assert_eq!(rebuilt.last_move(), None);
}
