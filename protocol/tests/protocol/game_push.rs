//! game-push: the capability marker, the recipient rule, coalescing, retries and
//! the padding the device core and the referee share.

use std::time::{Duration, SystemTime};

use protocol::game_push::{
    Coalesce, FoldedEvent, GAME_MOVE_PUSH_MIN_INTERVAL, GAME_PUSH_CAPABILITY,
    GAME_PUSH_REG_PADDED_BYTES, GAME_PUSH_RETRY_WINDOW, GameMoment, GamePushKind, GamePushSetting,
    MAX_ROOM_NAME_BYTES, REFEREE_FRESH_KEY_MIN_INTERVAL, REFEREE_HELLO_REPEAT_DELAYS,
    REFEREE_HELLO_RESEND_MIN_INTERVAL, coalesce, cut_room_name, fresh_key_due, hello_repeat_after,
    hello_resend_due, pad, recipients, registration_info, retry_after, unpad,
};

fn moment(on_turn: Option<&'static str>, finished: bool) -> GameMoment<&'static str> {
    GameMoment { on_turn, finished }
}

fn all_my_turn(_: &&str) -> GamePushSetting {
    GamePushSetting::MyTurn
}

fn nobody_muted(_: &&str) -> bool {
    false
}

const PLAYERS: [&str; 3] = ["alice", "bob", "carol"];

// spec: game-push/game-push-needs-every-member-s-capability
#[test]
fn devices_still_list_the_game_push_marker() {
    assert_eq!(GAME_PUSH_CAPABILITY, 0xF0A8);
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn turn_pass_pushes_only_the_next_player() {
    let players: Vec<&str> = (0..8)
        .map(|i| ["alice", "bob", "carol", "dave", "erin", "fay", "gus", "hal"][i])
        .collect();
    let before = moment(Some("alice"), false);
    let after = moment(Some("bob"), false);
    let event = FoldedEvent {
        before: &before,
        after: &after,
        players: &players,
        mover: &"alice",
        is_move: true,
    };
    assert_eq!(
        recipients(&event, all_my_turn, nobody_muted),
        vec![("bob", GamePushKind::YourTurn)]
    );
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn capture_that_keeps_the_turn_pushes_no_my_turn_player() {
    let before = moment(Some("alice"), false);
    let after = moment(Some("alice"), false);
    let event = FoldedEvent {
        before: &before,
        after: &after,
        players: &PLAYERS,
        mover: &"alice",
        is_move: true,
    };
    assert!(recipients(&event, all_my_turn, nobody_muted).is_empty());
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn start_that_puts_a_player_first_pushes_them() {
    let before = moment(None, false);
    let after = moment(Some("bob"), false);
    let event = FoldedEvent {
        before: &before,
        after: &after,
        players: &PLAYERS,
        mover: &"alice",
        is_move: false,
    };
    assert_eq!(
        recipients(&event, all_my_turn, nobody_muted),
        vec![("bob", GamePushKind::YourTurn)]
    );
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn resign_timeout_and_finish_push_game_over_to_every_other_player() {
    let before = moment(Some("carol"), false);
    let after = moment(None, true);
    for is_move in [false, true] {
        let event = FoldedEvent {
            before: &before,
            after: &after,
            players: &PLAYERS,
            mover: &"carol",
            is_move,
        };
        assert_eq!(
            recipients(&event, |_| GamePushSetting::EveryMove, nobody_muted),
            vec![
                ("alice", GamePushKind::GameOver),
                ("bob", GamePushKind::GameOver)
            ]
        );
    }
    // A timeout reported by Alice against Carol: everyone but Alice.
    let event = FoldedEvent {
        before: &before,
        after: &after,
        players: &PLAYERS,
        mover: &"alice",
        is_move: false,
    };
    assert_eq!(
        recipients(&event, all_my_turn, nobody_muted),
        vec![
            ("bob", GamePushKind::GameOver),
            ("carol", GamePushKind::GameOver)
        ]
    );
    // An already finished game pushes nothing more.
    let event = FoldedEvent {
        before: &after,
        after: &after,
        players: &PLAYERS,
        mover: &"alice",
        is_move: false,
    };
    assert!(recipients(&event, all_my_turn, nobody_muted).is_empty());
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn every_move_players_get_move_and_mover_spectators_and_muted_get_nothing() {
    let before = moment(Some("alice"), false);
    let after = moment(Some("bob"), false);
    let event = FoldedEvent {
        before: &before,
        after: &after,
        players: &PLAYERS,
        mover: &"alice",
        is_move: true,
    };
    let every = |_: &&str| GamePushSetting::EveryMove;
    assert_eq!(
        recipients(&event, every, nobody_muted),
        vec![
            ("bob", GamePushKind::YourTurn),
            ("carol", GamePushKind::Move)
        ]
    );
    assert_eq!(
        recipients(&event, every, |u: &&str| *u == "carol"),
        vec![("bob", GamePushKind::YourTurn)]
    );
    assert!(recipients(&event, every, |_: &&str| true).is_empty());
    // A join is not a move: no MOVE push.
    let event = FoldedEvent {
        before: &before,
        after: &before,
        players: &PLAYERS,
        mover: &"bob",
        is_move: false,
    };
    assert!(recipients(&event, every, nobody_muted).is_empty());
    // "dave" watches but is not a player.
    assert!(
        !recipients(
            &FoldedEvent {
                before: &before,
                after: &after,
                players: &PLAYERS,
                mover: &"alice",
                is_move: true
            },
            every,
            nobody_muted
        )
        .iter()
        .any(|(u, _)| *u == "dave")
    );
}

// spec: game-push/the-referee-pushes-only-what-each-player-chose
#[test]
fn every_move_pushes_are_coalesced_to_one_per_interval() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    assert_eq!(coalesce(None, t0), Coalesce::SendNow);
    assert_eq!(
        coalesce(Some(t0), t0 + Duration::from_secs(3)),
        Coalesce::HoldUntil(t0 + GAME_MOVE_PUSH_MIN_INTERVAL)
    );
    assert_eq!(
        coalesce(Some(t0), t0 + GAME_MOVE_PUSH_MIN_INTERVAL),
        Coalesce::SendNow
    );
    assert!(GamePushKind::Move.coalesced());
    assert!(!GamePushKind::YourTurn.coalesced());
    assert!(!GamePushKind::GameOver.coalesced());
}

// spec: game-push/referee-retries-only-turn-pushes
#[test]
fn turn_pushes_retry_with_backoff_inside_the_window_only() {
    assert!(GamePushKind::YourTurn.retried());
    assert!(GamePushKind::GameOver.retried());
    assert!(!GamePushKind::Move.retried());
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let first = retry_after(t0, 1, t0).expect("first retry");
    let second = retry_after(t0, 2, t0).expect("second retry");
    assert!(second > first);
    assert_eq!(retry_after(t0, 3, t0 + GAME_PUSH_RETRY_WINDOW), None);
}

// spec: game-push/devices-register-sealed-to-the-referee
#[test]
fn padding_gives_one_size_and_round_trips() {
    let a = pad(b"short", GAME_PUSH_REG_PADDED_BYTES).expect("fits");
    let b = pad(&[7u8; 300], GAME_PUSH_REG_PADDED_BYTES).expect("fits");
    assert_eq!(a.len(), b.len());
    assert_eq!(unpad(&a), Some(&b"short"[..]));
    assert_eq!(pad(&[0u8; 1023], GAME_PUSH_REG_PADDED_BYTES), None);
    let mut bad = a.clone();
    if let Some(last) = bad.last_mut() {
        *last = 1;
    }
    assert_eq!(unpad(&bad), None);
    assert_eq!(unpad(&[0xFF, 0xFF, 0]), None);
}

// spec: game-push/only-the-referee-can-read-a-registration
#[test]
fn registration_info_binds_group_sender_device_and_key() {
    let base = registration_info(b"group", "bob@srv", b"dev1", b"key1");
    assert_ne!(
        base,
        registration_info(b"other", "bob@srv", b"dev1", b"key1")
    );
    assert_ne!(
        base,
        registration_info(b"group", "carol@srv", b"dev1", b"key1")
    );
    assert_ne!(
        base,
        registration_info(b"group", "bob@srv", b"dev2", b"key1")
    );
    assert_ne!(
        base,
        registration_info(b"group", "bob@srv", b"dev1", b"key2")
    );
    assert_ne!(
        registration_info(b"ab", "c", b"", b""),
        registration_info(b"a", "bc", b"", b"")
    );
}

// spec: game-push/the-game-push-payload-is-sealed-per-device
#[test]
fn room_names_are_cut_at_a_char_boundary() {
    assert_eq!(cut_room_name("Room"), "Room");
    let long = "é".repeat(40);
    let cut = cut_room_name(&long);
    assert!(cut.len() <= MAX_ROOM_NAME_BYTES);
    assert_eq!(cut.len(), 64);
    let odd = format!("a{}", "é".repeat(40));
    assert_eq!(cut_room_name(&odd).len(), 63);
}

// spec: game-push/the-referee-announces-its-push-key
//
// A registration naming an unknown key id makes the referee announce again, but
// bogus key ids from one member cannot make it announce more than once per
// interval.
#[test]
fn an_unknown_key_id_resends_the_hello_at_most_once_per_interval() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    assert!(hello_resend_due(None, t0));
    assert!(!hello_resend_due(Some(t0), t0));
    assert!(!hello_resend_due(
        Some(t0),
        t0 + REFEREE_HELLO_RESEND_MIN_INTERVAL - Duration::from_secs(1)
    ));
    assert!(hello_resend_due(
        Some(t0),
        t0 + REFEREE_HELLO_RESEND_MIN_INTERVAL
    ));
    assert!(
        !hello_resend_due(Some(t0 + Duration::from_secs(60)), t0),
        "a clock that went back resends nothing"
    );
}

// spec: game-push/the-referee-announces-its-push-key
//
// The hello is repeated soon, then ever more rarely, then no more.
#[test]
fn hello_repeats_slow_down_and_end() {
    let delays: Vec<Duration> = (0..).map_while(hello_repeat_after).collect();
    assert_eq!(delays, REFEREE_HELLO_REPEAT_DELAYS);
    assert!(delays.is_sorted_by(|a, b| a < b));
    assert_eq!(hello_repeat_after(delays.len()), None);
    assert_eq!(hello_repeat_after(usize::MAX), None);
}

// spec: game-push/the-referee-announces-its-push-key
//
// An ask without a held device key replaces the group's key once the key is old
// enough, and never the key made for that ask.
#[test]
fn one_ask_gives_at_most_one_fresh_key() {
    let made = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let second = Duration::from_secs(1);
    let old_enough = made + REFEREE_FRESH_KEY_MIN_INTERVAL;
    assert!(!fresh_key_due(made, made + second, old_enough - second));
    assert!(fresh_key_due(made, made + second, old_enough));
    let next = old_enough;
    for days in 1..30 {
        let later = next + Duration::from_secs(days * 24 * 60 * 60);
        assert!(!fresh_key_due(next, made + second, later));
    }
    assert!(
        !fresh_key_due(made, made + second, made - second),
        "a clock that went back makes no key"
    );
}
