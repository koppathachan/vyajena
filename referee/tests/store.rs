//! The referee store: round-trip, restart durability and idempotent recording.

use games_engine::{Event, EventKind, Game, GameResult};
use referee::{FinishedGame, Outcome, PlayerResult, Store};

const DOTS_AND_BOXES: i64 = 1;

fn finished_game(game_id: &[u8]) -> FinishedGame {
    FinishedGame {
        game_id: game_id.to_vec(),
        kind: DOTS_AND_BOXES,
        players: vec![
            PlayerResult {
                player: "alice".to_owned(),
                score: 5,
                outcome: Outcome::Win,
            },
            PlayerResult {
                player: "bob".to_owned(),
                score: 4,
                outcome: Outcome::Loss,
            },
        ],
    }
}

#[test]
fn records_result_and_stats_and_reopens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("referee.sqlite");

    {
        let store = Store::open(&path).expect("open");
        assert!(
            store
                .record_finished_game(&finished_game(b"game-0000000000a"))
                .expect("record")
        );
    }

    // Reopen the same file: the derived result and stats survive the restart.
    let store = Store::open(&path).expect("reopen");

    let result = store.result_for_game(b"game-0000000000a").expect("result");
    assert_eq!(result.len(), 2);
    let alice = result
        .iter()
        .find(|r| r.player == "alice")
        .expect("alice row");
    assert_eq!(alice.score, 5);
    assert_eq!(alice.outcome, Outcome::Win);

    let stats = store
        .player_stats("alice", DOTS_AND_BOXES)
        .expect("stats")
        .expect("alice stats");
    assert_eq!((stats.wins, stats.losses, stats.ties), (1, 0, 0));
    assert_eq!(stats.rating, 0);

    let board = store.leaderboard(DOTS_AND_BOXES).expect("leaderboard");
    assert_eq!(board.first().map(|s| s.player.as_str()), Some("alice"));
}

#[test]
fn re_recording_the_same_game_does_not_double_count() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("referee.sqlite")).expect("open");

    let game = finished_game(b"game-0000000000b");
    assert!(store.record_finished_game(&game).expect("first"));
    assert!(!store.record_finished_game(&game).expect("second"));
    assert!(!store.record_finished_game(&game).expect("third"));

    let stats = store
        .player_stats("bob", DOTS_AND_BOXES)
        .expect("stats")
        .expect("bob stats");
    assert_eq!((stats.wins, stats.losses, stats.ties), (0, 1, 0));

    // A second, distinct game does count.
    assert!(
        store
            .record_finished_game(&finished_game(b"game-0000000000c"))
            .expect("other game")
    );
    let stats = store
        .player_stats("bob", DOTS_AND_BOXES)
        .expect("stats")
        .expect("bob stats");
    assert_eq!(stats.losses, 2);
}

#[test]
fn from_engine_derives_outcomes() {
    let scores = [("alice", 7u32), ("bob", 2u32)];
    let result = GameResult::Winner("alice");
    let finished = FinishedGame::from_engine(
        b"game-0000000000d".to_vec(),
        DOTS_AND_BOXES,
        &scores,
        &result,
    );

    let alice = finished
        .players
        .iter()
        .find(|p| p.player == "alice")
        .expect("alice");
    assert_eq!(alice.outcome, Outcome::Win);
    assert_eq!(alice.score, 7);

    let tie = GameResult::Tie(vec!["alice", "bob"]);
    let finished =
        FinishedGame::from_engine(b"game-0000000000e".to_vec(), DOTS_AND_BOXES, &scores, &tie);
    assert!(finished.players.iter().all(|p| p.outcome == Outcome::Tie));
}

#[test]
fn from_game_records_a_folded_engine_game() {
    fn event(actor: &'static str, kind: EventKind<&'static str>) -> Event<&'static str> {
        Event {
            actor,
            kind,
            accepted_at_ms: 0,
        }
    }
    // A 2×2 game that "b" resigns once active: "a" wins outright by attrition, so
    // the referee reads a decisive result straight off the fold.
    let log = [
        event(
            "a",
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec!["a", "b"],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        event("b", EventKind::Join),
        event("b", EventKind::Resign),
    ];
    let game = Game::fold(&log);
    assert!(game.is_finished());

    let finished = FinishedGame::from_game(b"folded-00000000a".to_vec(), DOTS_AND_BOXES, &game)
        .expect("a finished game yields a result");

    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("referee.sqlite")).expect("open");
    assert!(store.record_finished_game(&finished).expect("record"));

    let rows = store.result_for_game(b"folded-00000000a").expect("rows");
    let winner = rows.iter().find(|r| r.player == "a").expect("a row");
    assert_eq!(winner.outcome, Outcome::Win);
    let loser = rows.iter().find(|r| r.player == "b").expect("b row");
    assert_eq!(loser.outcome, Outcome::Loss);

    assert!(
        FinishedGame::from_game(
            b"unfinished-00000".to_vec(),
            DOTS_AND_BOXES,
            &Game::fold(&log[..2])
        )
        .is_none(),
        "an unfinished game has no result to persist",
    );
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[test]
fn a_void_game_records_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("referee.sqlite")).expect("open");
    let void = FinishedGame::from_engine(
        vec![9; 16],
        1,
        &[("alice@chat", 2), ("bob@chat", 1)],
        &GameResult::Void,
    );
    assert!(void.players.is_empty(), "no standing for anyone");
    assert!(!store.record_finished_game(&void).expect("record"));
    assert!(store.result_for_game(&[9; 16]).expect("rows").is_empty());
    assert_eq!(store.player_stats("alice@chat", 1).expect("stats"), None);
    assert_eq!(store.player_stats("bob@chat", 1).expect("stats"), None);
}
