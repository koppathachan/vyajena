//! Store-and-fold tests for La Pipopipette (change `la-pipopipette`). These
//! drive `client::store::Store`'s game log through its public API: recording
//! events, folding to a board, snapshot reconstruction and membership drop-out.

use client::UserId;
use client::games::content::{DecodedGameEvent, GameAction, GameKind};
use client::games::engine::{Edge, Event, EventKind, Game, GameResult};
use client::keystore::MemoryKeyStore;

const CHAT: i64 = 0; // the lobby, treated as a conversation like any other.
const GAME: [u8; 16] = [7; 16];

fn u(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn start(players: &[&str], open_seats: u32) -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Start {
            box_rows: 2,
            box_cols: 2,
            players: players.iter().map(|p| u(p)).collect(),
            open_seats,
            move_timeout_ms: 0,
        },
    }
}

fn start_timed(players: &[&str], open_seats: u32, move_timeout_ms: u32) -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Start {
            box_rows: 2,
            box_cols: 2,
            players: players.iter().map(|p| u(p)).collect(),
            open_seats,
            move_timeout_ms,
        },
    }
}

fn join() -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Join,
    }
}

fn timeout() -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Timeout,
    }
}

fn mv(
    move_number: u32,
    edge: Edge,
    snapshot: Option<client::games::BoardView>,
) -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Move {
            move_number,
            edge,
            snapshot,
        },
    }
}

// Builds the engine board after folding resolved events, to produce realistic
// move snapshots for the reconstruction tests.
fn board_after(events: &[(&str, EventKind)]) -> Game {
    let folded: Vec<Event> = events
        .iter()
        .map(|(actor, kind)| Event {
            actor: u(actor),
            kind: kind.clone(),
            accepted_at_ms: 0,
        })
        .collect();
    Game::fold(&folded)
}

// The fixture game is played in the chat's hidden game group, where every game
// runs; a game started in the chat itself is void (see below).
fn open(dir: &std::path::Path, keys: &MemoryKeyStore) -> client::store::Store {
    let store = crate::support::open_store(dir, keys);
    store.mark_hidden_game(CHAT, &GAME).expect("mark hidden");
    store
}

// spec: la-pipopipette/starting-a-game
#[test]
fn a_game_started_in_the_chat_itself_is_cancelled() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(game.result(), Some(GameResult::Void));
}

// spec: la-pipopipette/joining-and-activation
#[test]
fn a_game_activates_only_after_all_joins() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    let before = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(!before.is_active(), "not active until B joins");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    let after = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(after.is_active());
    assert_eq!(after.player_on_turn(), Some(u("a")));
}

// spec: la-pipopipette/a-game-is-its-encrypted-event-log
#[test]
fn start_join_and_moves_fold_from_the_log() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    store
        .record_game_event(CHAT, 3, "a@s", 0, &mv(0, Edge::horizontal(0, 0), None))
        .expect("m0");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(
        game.player_on_turn(),
        Some(u("b")),
        "non-capturing move passed turn"
    );
    assert_eq!(game.next_move_number(), 1);
}

// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[test]
fn a_dropped_member_ends_the_game() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    // B is removed from the conversation: derived drop-out, no message.
    store.mark_game_dropout(CHAT, "b@s").expect("dropout");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(game.is_finished());
    assert_eq!(game.result(), Some(GameResult::Winner(u("a"))));
}

// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot
#[test]
fn a_device_rebuilds_from_the_latest_snapshot_without_the_start() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    // A board after two moves, as the snapshot a late device would receive.
    let snap = board_after(&[
        (
            "a",
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![u("a"), u("b")],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        ("b", EventKind::Join),
        (
            "a",
            EventKind::Move {
                move_number: 0,
                edge: Edge::horizontal(0, 0),
            },
        ),
        (
            "b",
            EventKind::Move {
                move_number: 1,
                edge: Edge::vertical(0, 0),
            },
        ),
    ]);
    // The device holds only the latest move (number 1) and its snapshot; no Start.
    store
        .record_game_event(
            CHAT,
            50,
            "b@s",
            0,
            &mv(1, Edge::vertical(0, 0), Some(snap.view())),
        )
        .expect("move");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(
        game.view(),
        snap.view(),
        "reconstructed board equals the snapshot"
    );
    assert_eq!(game.player_on_turn(), snap.player_on_turn());
    assert_eq!(
        game.next_move_number(),
        2,
        "continues after the snapshot move"
    );
}

// spec: la-pipopipette/a-deleted-move-is-superseded-by-a-later-snapshot
#[test]
fn a_deleted_middle_move_is_superseded_by_a_later_snapshot() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    let snap = board_after(&[
        (
            "a",
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![u("a"), u("b")],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        ("b", EventKind::Join),
        (
            "a",
            EventKind::Move {
                move_number: 0,
                edge: Edge::horizontal(0, 0),
            },
        ),
        (
            "b",
            EventKind::Move {
                move_number: 1,
                edge: Edge::vertical(0, 0),
            },
        ),
        (
            "a",
            EventKind::Move {
                move_number: 2,
                edge: Edge::horizontal(2, 0),
            },
        ),
    ]);
    // We hold the Start and join, move 0, and move 2 (its snapshot) — move 1 was
    // deleted. The delta fold stalls at the gap, so the latest snapshot wins.
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    store
        .record_game_event(CHAT, 3, "a@s", 0, &mv(0, Edge::horizontal(0, 0), None))
        .expect("m0");
    store
        .record_game_event(
            CHAT,
            5,
            "a@s",
            0,
            &mv(2, Edge::horizontal(2, 0), Some(snap.view())),
        )
        .expect("m2");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(game.view(), snap.view());
    assert_eq!(game.next_move_number(), 3);
}

// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
#[test]
fn a_zero_move_game_without_its_start_does_not_appear() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    // Only a join survived the history window; no Start, no move with a snapshot.
    store
        .record_game_event(CHAT, 9, "b@s", 0, &join())
        .expect("join");
    assert!(store.game(CHAT, &GAME).expect("read").is_none());
}

// spec: la-pipopipette/a-game-is-its-encrypted-event-log
#[test]
fn games_in_chat_lists_each_game_once() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    let other = DecodedGameEvent {
        game_id: [9; 16],
        kind: GameKind::Pipopipette,
        action: GameAction::Start {
            box_rows: 2,
            box_cols: 2,
            players: vec![u("a"), u("b")],
            open_seats: 0,
            move_timeout_ms: 0,
        },
    };
    store
        .record_game_event(CHAT, 3, "a@s", 0, &other)
        .expect("other start");
    let ids = store.games_in_chat(CHAT).expect("list");
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&GAME));
    assert!(ids.contains(&[9; 16]));
}

// spec: la-pipopipette/optional-per-move-clock
#[test]
fn stored_accept_times_drive_a_move_timeout() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    // A three-player game with a 1000 ms clock, activated at accept time 1000.
    store
        .record_game_event(CHAT, 1, "a@s", 500, &start_timed(&["a", "b", "c"], 0, 1000))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 800, &join())
        .expect("join b");
    store
        .record_game_event(CHAT, 3, "c@s", 1000, &join())
        .expect("join c");
    // A premature timeout (accept time 1500, only 500 ms after activation) is
    // dropped by the fold.
    store
        .record_game_event(CHAT, 4, "b@s", 1500, &timeout())
        .expect("early timeout");
    let early = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(early.player_on_turn(), Some(u("a")), "A not yet timed out");
    // At accept time 2000 (1000 ms after activation) the on-turn player resigns.
    store
        .record_game_event(CHAT, 5, "b@s", 2000, &timeout())
        .expect("timeout");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(game.view().resigned.contains(&u("a")), "A auto-resigned");
    assert_eq!(game.player_on_turn(), Some(u("b")), "turn passed to B");
}

fn resign() -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Resign,
    }
}

// spec: la-pipopipette/a-resign-applies-however-the-board-was-built
#[test]
fn a_repeated_move_number_does_not_lose_a_later_resign() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    let first = board_after(&[
        (
            "a",
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![u("a"), u("b")],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        ("b", EventKind::Join),
        (
            "a",
            EventKind::Move {
                move_number: 0,
                edge: Edge::horizontal(0, 0),
            },
        ),
    ]);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    store
        .record_game_event(
            CHAT,
            3,
            "a@s",
            0,
            &mv(0, Edge::horizontal(0, 0), Some(first.view())),
        )
        .expect("m0");
    // A second tap sent before the first was accepted: the same move number
    // again, which the fold ignores.
    store
        .record_game_event(
            CHAT,
            4,
            "a@s",
            0,
            &mv(0, Edge::horizontal(1, 0), Some(first.view())),
        )
        .expect("repeat");
    store
        .record_game_event(CHAT, 5, "b@s", 0, &resign())
        .expect("resign");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(game.is_finished(), "the resign ends the game");
    assert_eq!(game.result(), Some(GameResult::Winner(u("a"))));
    assert_eq!(
        game.view().drawn,
        vec![Edge::horizontal(0, 0)],
        "the first move stands"
    );
}

// spec: la-pipopipette/a-resign-applies-however-the-board-was-built
#[test]
fn a_resign_after_the_snapshot_applies_on_a_rebuilt_board() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    let snap = board_after(&[
        (
            "a",
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![u("a"), u("b")],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        ("b", EventKind::Join),
        (
            "a",
            EventKind::Move {
                move_number: 0,
                edge: Edge::horizontal(0, 0),
            },
        ),
    ]);
    // A late device holds only the latest move and its snapshot, then a resign.
    store
        .record_game_event(
            CHAT,
            50,
            "a@s",
            0,
            &mv(0, Edge::horizontal(0, 0), Some(snap.view())),
        )
        .expect("move");
    store
        .record_game_event(CHAT, 51, "a@s", 0, &resign())
        .expect("resign");
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert!(
        game.is_finished(),
        "the resign after the snapshot is folded"
    );
    assert_eq!(game.result(), Some(GameResult::Winner(u("b"))));
}

// spec: la-pipopipette/a-finished-game-re-posts-its-result-card
#[test]
fn only_the_finishing_event_is_the_result() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    store
        .record_game_event(CHAT, 1, "a@s", 0, &start(&["a", "b"], 0))
        .expect("start");
    store
        .record_game_event(CHAT, 2, "b@s", 0, &join())
        .expect("join");
    store
        .record_game_event(CHAT, 3, "a@s", 0, &mv(0, Edge::horizontal(0, 0), None))
        .expect("m0");
    store
        .record_game_event(CHAT, 4, "b@s", 0, &resign())
        .expect("resign");
    store
        .record_game_event(CHAT, 5, "a@s", 0, &resign())
        .expect("late resign");
    let at = |seq| store.game_finished_at(CHAT, &GAME, seq).expect("fold");
    assert!(!at(1) && !at(2) && !at(3), "no earlier event finished it");
    assert!(at(4), "the resign that ended it is the result");
    assert!(!at(5), "an event after the end is not");
    assert!(!at(99), "an unknown event is not");
}

fn two_player_start() -> (&'static str, EventKind) {
    (
        "a",
        EventKind::Start {
            box_rows: 2,
            box_cols: 2,
            players: vec![u("a"), u("b")],
            open_seats: 0,
            move_timeout_ms: 0,
        },
    )
}

fn move_kind(move_number: u32, edge: Edge) -> EventKind {
    EventKind::Move { move_number, edge }
}

// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot
// spec: la-pipopipette/making-a-move-and-capturing-boxes
#[test]
fn a_repeated_moves_stale_snapshot_does_not_hand_over_the_extra_turn() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    let mut log = vec![two_player_start(), ("b", EventKind::Join)];
    log.push(("a", move_kind(0, Edge::horizontal(0, 0))));
    log.push(("b", move_kind(1, Edge::vertical(0, 0))));
    log.push(("a", move_kind(2, Edge::horizontal(1, 0))));
    let after_two = board_after(&log);
    // Bob's move 3 closes box (0, 0): he moves again.
    let mut with_box = log.clone();
    with_box.push(("b", move_kind(3, Edge::vertical(0, 1))));
    let after_box = board_after(&with_box);
    assert_eq!(after_box.player_on_turn(), Some(u("b")));
    // Bob's quick second tap, sent before move 3 was accepted: another move 3,
    // built on his board before the box, so its snapshot names Alice on turn.
    let mut stale = log.clone();
    stale.push(("b", move_kind(3, Edge::horizontal(2, 0))));
    let stale = board_after(&stale);
    assert_eq!(stale.player_on_turn(), Some(u("a")));

    // A device that missed move 1 (re-added) holds the rest.
    let events = [
        (1, "a@s", start(&["a", "b"], 0)),
        (2, "b@s", join()),
        (3, "a@s", mv(0, Edge::horizontal(0, 0), None)),
        (
            5,
            "a@s",
            mv(2, Edge::horizontal(1, 0), Some(after_two.view())),
        ),
        (
            6,
            "b@s",
            mv(3, Edge::vertical(0, 1), Some(after_box.view())),
        ),
        (7, "b@s", mv(3, Edge::horizontal(2, 0), Some(stale.view()))),
    ];
    for (seq, sender, event) in &events {
        store
            .record_game_event(CHAT, *seq, sender, 0, event)
            .expect("record");
    }
    let game = store.game(CHAT, &GAME).expect("read").expect("game");
    assert_eq!(
        game.player_on_turn(),
        Some(u("b")),
        "Bob keeps the extra turn he earned"
    );
    assert_eq!(game.view(), after_box.view(), "the repeat is ignored");
    assert_eq!(game.next_move_number(), 4);
}

fn queue_own(store: &client::store::Store, event: &DecodedGameEvent) -> client::MessageId {
    let content =
        client::messaging::encode_game(event, std::time::SystemTime::now()).expect("encode");
    store
        .insert_outgoing_in(
            CHAT,
            &client::store::OutgoingMessage {
                msg_id: rand_id(),
                sender_user: "a@s",
                sender_device: [9; 16],
                content: &content,
                created_at: std::time::SystemTime::now(),
            },
        )
        .expect("queue")
}

fn rand_id() -> [u8; 16] {
    static NEXT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);
    [NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed); 16]
}

// spec: la-pipopipette/one-move-in-flight-per-game
#[test]
fn an_own_move_is_in_flight_until_accepted_or_failed() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = open(dir.path(), &keys);
    assert!(!store.own_game_move_sending(CHAT, &GAME).expect("read"));

    queue_own(&store, &join());
    assert!(
        !store.own_game_move_sending(CHAT, &GAME).expect("read"),
        "only a move counts"
    );

    let first = queue_own(&store, &mv(0, Edge::horizontal(0, 0), None));
    assert!(store.own_game_move_sending(CHAT, &GAME).expect("read"));
    assert!(
        !store.own_game_move_sending(CHAT, &[8; 16]).expect("read"),
        "another game is not blocked"
    );
    assert!(
        !store.own_game_move_sending(CHAT + 1, &GAME).expect("read"),
        "another chat is not blocked"
    );
    store
        .mark_accepted(first, 10, std::time::SystemTime::now())
        .expect("accept");
    assert!(!store.own_game_move_sending(CHAT, &GAME).expect("read"));

    let second = queue_own(&store, &mv(1, Edge::horizontal(1, 0), None));
    assert!(store.own_game_move_sending(CHAT, &GAME).expect("read"));
    store.mark_failed(second, "rejected").expect("fail");
    assert!(
        !store.own_game_move_sending(CHAT, &GAME).expect("read"),
        "a failed move unlocks the board"
    );
}
