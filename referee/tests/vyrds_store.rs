//! game-referee / vyrds-games: the referee's Vyrds device keys and games,
//! fast.

use referee::{
    FinishedGame, Outcome, PlayerResult, Store, VyrdsAnswered, VyrdsDeviceKey, VyrdsGameRow,
    VyrdsMoveRow, VyrdsSeatRow,
};

fn store() -> (tempfile::TempDir, std::path::PathBuf, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("referee.sqlite");
    let store = Store::open(&path).expect("open");
    (dir, path, store)
}

fn key(group: &[u8], user: &str, device: u8, public_key: u8, at: i64) -> VyrdsDeviceKey {
    VyrdsDeviceKey {
        group_id: group.to_vec(),
        user: user.to_owned(),
        device: vec![device; 16],
        public_key: vec![public_key; 32],
        updated_at_ms: at,
    }
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn a_device_s_newest_key_replaces_its_earlier_one() {
    let (_dir, _path, store) = store();
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 7, 10))
        .expect("first");
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 2, 8, 11))
        .expect("the tablet");
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 9, 12))
        .expect("again");
    store
        .put_vyrds_device_key(&key(b"other", "bob@chat", 1, 5, 13))
        .expect("another group");

    let keys = store.vyrds_device_keys_in(b"g").expect("list");
    assert_eq!(
        keys,
        [
            key(b"g", "bob@chat", 1, 9, 12),
            key(b"g", "bob@chat", 2, 8, 11)
        ]
    );
}

// spec: game-push/the-referee-announces-its-push-key
#[test]
fn an_ask_without_a_key_is_noted_until_the_key_comes() {
    let (_dir, path, store) = store();
    let note = |device: u8, at: i64| {
        store
            .note_vyrds_key_missing(b"g", "bob@chat", &[device; 16], at)
            .expect("note");
    };
    let missing_at = |store: &Store| store.vyrds_key_missing_at(b"g").expect("read");
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 7, 1))
        .expect("the phone's key");
    note(1, 5);
    assert_eq!(missing_at(&store), None, "the phone's key is held");
    note(2, 6);
    note(2, 9);
    assert_eq!(missing_at(&store), Some(9), "the tablet's newest ask");
    assert_eq!(
        store.vyrds_device_keys_in(b"g").expect("list"),
        [key(b"g", "bob@chat", 1, 7, 1)],
        "an ask is no key"
    );
    drop(store);
    let store = Store::open(&path).expect("reopen");
    assert_eq!(missing_at(&store), Some(9));
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 2, 8, 10))
        .expect("the tablet's key");
    assert_eq!(missing_at(&store), None);
    assert_eq!(store.vyrds_device_keys_in(b"g").expect("list").len(), 2);
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn a_departed_device_and_a_dropped_group_are_forgotten() {
    let (_dir, _path, store) = store();
    for (group, device) in [(&b"g"[..], 1), (b"g", 2), (b"other", 1)] {
        store
            .put_vyrds_device_key(&key(group, "bob@chat", device, 7, 1))
            .expect("put");
    }
    store
        .delete_vyrds_device_key(b"g", "bob@chat", &[1; 16])
        .expect("delete");
    assert_eq!(
        store.vyrds_device_keys_in(b"g").expect("list"),
        [key(b"g", "bob@chat", 2, 7, 1)]
    );
    store.forget_vyrds_group(b"g").expect("forget");
    assert!(store.vyrds_device_keys_in(b"g").expect("list").is_empty());
    assert_eq!(store.vyrds_device_keys_in(b"other").expect("list").len(), 1);
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn device_keys_live_in_the_private_file_and_survive_a_restart_unprinted() {
    let (_dir, path, store) = store();
    use std::os::unix::fs::PermissionsExt as _;
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 7, 1))
        .expect("put");
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    drop(store);

    let keys = Store::open(&path)
        .expect("reopen")
        .vyrds_device_keys_in(b"g")
        .expect("list");
    assert_eq!(keys, [key(b"g", "bob@chat", 1, 7, 1)]);
    let text = format!("{keys:?}");
    assert!(!text.contains("7, 7"), "a key was printed: {text}");
    assert!(!text.contains("bob"), "a user was printed: {text}");
}

const GAME: [u8; 16] = [7; 16];

fn game(game_id: &[u8]) -> VyrdsGameRow {
    VyrdsGameRow {
        game_id: game_id.to_vec(),
        group_id: b"g".to_vec(),
        seed: vec![0x5E; 32],
        join_secret_hash: vec![0x4A; 32],
        ruleset: b"board and tiles".to_vec(),
        word_list_version: 3,
        word_list_hash: vec![0x11; 32],
        seats: vec![
            VyrdsSeatRow {
                user: "alice@chat".to_owned(),
                public_key: vec![0xA1; 32],
                secret_key: vec![0xA2; 32],
            },
            VyrdsSeatRow {
                user: "bob@chat".to_owned(),
                public_key: vec![0xB1; 32],
                secret_key: vec![0xB2; 32],
            },
        ],
        moves: Vec::new(),
        dealt: false,
        created_at_ms: 100,
    }
}

fn answered(request: u8, user: &str, refusal: &[u8]) -> VyrdsAnswered {
    VyrdsAnswered {
        request_id: vec![request; 16],
        user: user.to_owned(),
        refusal: refusal.to_vec(),
        answered_at_ms: 200,
    }
}

fn mv(seat: u32, message: &[u8]) -> VyrdsMoveRow {
    VyrdsMoveRow {
        seat,
        message: message.to_vec(),
    }
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn a_game_is_stored_once_with_its_seed_and_seat_keys_and_survives_a_restart() {
    let (_dir, path, store) = store();
    assert!(store.open_vyrds_game(&game(&GAME)).expect("open"));
    let mut other = game(&GAME);
    other.seed = vec![0xFF; 32];
    assert!(
        !store.open_vyrds_game(&other).expect("open again"),
        "a stored game is never replaced"
    );
    assert_eq!(store.vyrds_game(&[9; 16]).expect("read"), None);
    drop(store);

    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "seeds and seat keys sit in an owner-only file");
    let store = Store::open(&path).expect("reopen");
    assert_eq!(store.vyrds_game(&GAME).expect("read"), Some(game(&GAME)));
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn accepted_moves_are_kept_in_order_each_with_the_request_it_answers() {
    let (_dir, _path, store) = store();
    store.open_vyrds_game(&game(&GAME)).expect("open");
    store
        .append_vyrds_move(&GAME, 0, &mv(0, b"first"), &answered(1, "alice@chat", b""))
        .expect("move 0");
    store
        .append_vyrds_move(&GAME, 1, &mv(1, b"second"), &answered(2, "bob@chat", b""))
        .expect("move 1");
    assert!(
        store
            .append_vyrds_move(&GAME, 1, &mv(0, b"again"), &answered(3, "alice@chat", b""))
            .is_err(),
        "a move number is used once"
    );

    let stored = store.vyrds_game(&GAME).expect("read").expect("the game");
    assert_eq!(stored.moves, [mv(0, b"first"), mv(1, b"second")]);
    assert_eq!(
        store.vyrds_answered(&GAME, &[2; 16]).expect("read"),
        Some(answered(2, "bob@chat", b""))
    );
    assert_eq!(
        store.vyrds_answered(&GAME, &[3; 16]).expect("read"),
        None,
        "the refused write kept nothing of its request"
    );
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_refusal_is_remembered_by_its_request_and_never_replaced() {
    let (_dir, _path, store) = store();
    store.open_vyrds_game(&game(&GAME)).expect("open");
    store
        .put_vyrds_answered(&GAME, &answered(4, "bob@chat", b"not your turn"))
        .expect("refusal");
    store
        .put_vyrds_answered(&GAME, &answered(4, "alice@chat", b"other"))
        .expect("the same id again");
    assert_eq!(
        store.vyrds_answered(&GAME, &[4; 16]).expect("read"),
        Some(answered(4, "bob@chat", b"not your turn"))
    );
    assert_eq!(
        store.vyrds_answered(&[9; 16], &[4; 16]).expect("read"),
        None
    );
    assert!(
        store
            .vyrds_game(&GAME)
            .expect("read")
            .expect("the game")
            .moves
            .is_empty(),
        "a refusal stores no move"
    );
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
#[test]
fn a_game_waits_to_be_dealt_until_it_is_marked() {
    let (_dir, _path, store) = store();
    store.open_vyrds_game(&game(&GAME)).expect("open");
    store.open_vyrds_game(&game(&[8; 16])).expect("open");
    assert_eq!(
        store.vyrds_games_not_dealt().expect("list"),
        [GAME.to_vec(), vec![8; 16]]
    );
    store.set_vyrds_dealt(&GAME).expect("dealt");
    assert_eq!(store.vyrds_games_not_dealt().expect("list"), [vec![8; 16]]);
    assert!(
        store
            .vyrds_game(&GAME)
            .expect("read")
            .expect("the game")
            .dealt
    );
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn a_finished_vyrds_game_leaves_a_result_row_per_player() {
    let (_dir, _path, store) = store();
    let finished = FinishedGame {
        game_id: GAME.to_vec(),
        kind: 2,
        players: vec![
            PlayerResult {
                player: "alice@chat".to_owned(),
                score: 31,
                outcome: Outcome::Win,
            },
            PlayerResult {
                player: "bob@chat".to_owned(),
                score: 12,
                outcome: Outcome::Loss,
            },
        ],
    };
    assert!(store.record_finished_game(&finished).expect("record"));
    assert!(!store.record_finished_game(&finished).expect("once"));
    let rows = store.result_for_game(&GAME).expect("rows");
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].score, rows[0].outcome), (31, Outcome::Win));
    let stats = store
        .player_stats("alice@chat", 2)
        .expect("stats")
        .expect("alice has played");
    assert_eq!(stats.wins, 1);
    assert_eq!(store.player_stats("alice@chat", 1).expect("stats"), None);
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn a_printed_game_holds_no_seed_no_key_no_move_and_no_user() {
    let mut row = game(&GAME);
    row.moves.push(mv(0, b"first"));
    let text = format!("{row:?} {:?}", answered(1, "alice@chat", b"reason"));
    for secret in [
        "94, 94", "162, 162", "178, 178", "alice", "bob", "102, 105", "reason",
    ] {
        assert!(!text.contains(secret), "{secret} was printed: {text}");
    }
}
