//! vyrds-games: the seats of a Vyrds game and the device key, fast (no
//! server): a Vyrds event is told apart before any fold, its seats fold by the
//! shared rule, and the rules for declining and for posting the key.

use std::time::SystemTime;

use client::UserId;
use client::engine::step::vyrds::{can_decline, declines, key_post_due, takes_part};
use client::games::content::{DecodedGameEvent, GameAction, GameKind};
use client::keystore::{KeyName, KeyStore, MemoryKeyStore};
use client::messaging::{self, Decoded};
use client::store::Store;
use client::vyrds::device_key::{device_key, forget_device_key};
use protocol::vyrds_games::SeatPhase;

use crate::support::Check;

const GAME: [u8; 16] = [7; 16];
const CHAT: i64 = 1;

fn u(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn event(action: GameAction) -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Vyrds,
        action,
    }
}

fn start(players: &[&str]) -> GameAction {
    GameAction::Start {
        box_rows: 0,
        box_cols: 0,
        players: players.iter().map(|name| u(name)).collect(),
        open_seats: 0,
        move_timeout_ms: 0,
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    (dir, store)
}

fn record(store: &Store, seq: u64, sender: &str, action: GameAction) {
    store
        .record_game_event(CHAT, seq, &u(sender).to_string(), 0, &event(action))
        .check("record");
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_vyrds_event_keeps_its_kind_on_the_wire_and_is_no_message() {
    let at = SystemTime::UNIX_EPOCH;
    let vyrds = event(start(&["alice", "bob"]));
    let bytes = messaging::encode_game(&vyrds, at).check("encode");
    assert_eq!(messaging::decode(&bytes).body, Decoded::GameEvent(vyrds));
    assert!(messaging::is_silent_content(&bytes));

    let pipopipette = DecodedGameEvent {
        kind: GameKind::Pipopipette,
        ..event(GameAction::Join)
    };
    let bytes = messaging::encode_game(&pipopipette, at).check("encode");
    assert_eq!(
        messaging::decode(&bytes).body,
        Decoded::GameEvent(pipopipette)
    );
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn vyrds_events_fill_the_seats_and_never_reach_the_pipopipette_fold() {
    let (_dir, store) = store();
    record(&store, 1, "alice", start(&["alice", "bob", "carol"]));
    assert!(store.game(CHAT, &GAME).check("fold").is_none());
    assert!(store.games_in_chat(CHAT).check("games").is_empty());
    assert_eq!(store.vyrds_games_in_chat(CHAT).check("games"), vec![GAME]);

    let waiting = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert_eq!(waiting.phase(), SeatPhase::Waiting);
    assert_eq!(waiting.waiting_for(), vec![u("bob"), u("carol")]);

    record(&store, 2, "bob", GameAction::Join);
    record(&store, 3, "carol", GameAction::Join);
    let active = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert_eq!(active.phase(), SeatPhase::Active);
    assert_eq!(active.order(), vec![u("alice"), u("bob"), u("carol")]);

    record(&store, 4, "bob", GameAction::Resign);
    record(&store, 5, "carol", GameAction::Timeout);
    assert_eq!(
        store.vyrds_seats(CHAT, &GAME).check("seats"),
        Some(active),
        "after activation a game event changes nothing",
    );
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_start_that_breaks_the_limits_defines_no_game() {
    let (_dir, store) = store();
    record(
        &store,
        1,
        "alice",
        GameAction::Start {
            box_rows: 0,
            box_cols: 0,
            players: vec![u("alice"), u("bob")],
            open_seats: 1,
            move_timeout_ms: 0,
        },
    );
    assert!(store.vyrds_seats(CHAT, &GAME).check("seats").is_none());

    record(&store, 2, "alice", start(&["alice", "bob"]));
    assert!(
        store.vyrds_seats(CHAT, &GAME).check("seats").is_some(),
        "the first valid start opens the game",
    );
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn seats_are_kept_per_chat_and_dropped_with_the_chats_game_log() {
    let (_dir, store) = store();
    record(&store, 1, "alice", start(&["alice", "bob"]));
    assert!(store.vyrds_seats(2, &GAME).check("another chat").is_none());
    store.clear_game_events(CHAT).check("clear");
    assert!(store.vyrds_seats(CHAT, &GAME).check("seats").is_none());
}

// spec: vyrds-games/only-vyrds-players-are-offered-and-invited
#[test]
fn a_named_invitee_with_vyrds_off_declines_once() {
    let (_dir, store) = store();
    record(&store, 1, "alice", start(&["alice", "bob", "carol"]));
    let seats = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert!(declines(false, &u("bob"), &seats, false));
    assert!(!declines(true, &u("bob"), &seats, false), "Vyrds is on");
    assert!(!declines(false, &u("bob"), &seats, true), "one is sending");
    assert!(!declines(false, &u("alice"), &seats, false), "the starter");
    assert!(!declines(false, &u("dave"), &seats, false), "not named");

    record(&store, 2, "bob", GameAction::Resign);
    let seats = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert!(
        !declines(false, &u("bob"), &seats, false),
        "already declined"
    );
    assert_eq!(seats.declined(), [u("bob")]);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_game_event_declines_only_while_the_seats_fill() {
    let (_dir, store) = store();
    record(&store, 1, "alice", start(&["alice", "bob", "carol"]));
    record(&store, 2, "bob", GameAction::Join);
    let waiting = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert!(can_decline(&u("alice"), &waiting), "the starter cancels");
    assert!(can_decline(&u("bob"), &waiting), "a joined invitee leaves");
    assert!(can_decline(&u("carol"), &waiting), "an invitee declines");
    assert!(!can_decline(&u("dave"), &waiting));
    assert!(takes_part(&u("alice"), &waiting));
    assert!(takes_part(&u("bob"), &waiting));
    assert!(!takes_part(&u("carol"), &waiting), "not answered yet");

    record(&store, 3, "carol", GameAction::Join);
    let active = store
        .vyrds_seats(CHAT, &GAME)
        .check("seats")
        .expect("a game");
    assert!(
        !can_decline(&u("bob"), &active),
        "a resignation is a move now"
    );
    assert!(takes_part(&u("carol"), &active));
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn the_device_key_is_made_once_and_its_secret_lives_in_the_key_store() {
    let keys = MemoryKeyStore::new();
    assert!(keys.get(KeyName::VyrdsDeviceKey).check("get").is_none());
    let first = device_key(&keys).check("made on first use");
    let again = device_key(&keys).check("read back");
    assert_eq!(first.public_key, again.public_key);
    assert_eq!(
        first.public_key.len(),
        protocol::vyrds_games::VYRDS_DEVICE_KEY_BYTES
    );
    assert!(keys.get(KeyName::VyrdsDeviceKey).check("get").is_some());

    forget_device_key(&keys).check("logout");
    assert!(keys.get(KeyName::VyrdsDeviceKey).check("get").is_none());
    let after = device_key(&keys).check("a new key");
    assert_ne!(first.public_key, after.public_key);
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn the_key_is_due_after_the_referee_s_hello_a_re_add_and_a_change() {
    let (_dir, store) = store();
    let group = [3u8; 32];
    let key = [8u8; 32];
    let hello = [1u8; 8];
    let due = |group: &[u8], key: &[u8], hello: Option<&[u8]>| {
        let posted = store.vyrds_key_posted(group).check("posted");
        key_post_due(
            posted.as_ref().map(client::store::VyrdsKeyPost::as_parts),
            key,
            hello,
        )
    };
    assert!(
        !due(&group, &key, None),
        "the referee could not read a key sent before its hello",
    );
    assert!(due(&group, &key, Some(&hello)), "never posted");

    store
        .set_vyrds_key_posted(&group, &key, &hello)
        .check("posted");
    assert!(!due(&group, &key, Some(&hello)));
    assert!(due(&group, &[9u8; 32], Some(&hello)), "the key changed");
    assert!(
        due(&group, &key, Some(&[2u8; 8])),
        "the referee has a new key",
    );
    assert!(due(&[4u8; 32], &key, Some(&hello)), "another game group");

    store.clear_vyrds_key_posted(&group).check("added again");
    assert!(due(&group, &key, Some(&hello)));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn the_listed_game_kinds_are_kept_as_the_server_last_sent_them() {
    let (_dir, store) = store();
    assert!(store.offered_game_kinds().check("none yet").is_empty());
    store.set_offered_game_kinds(&[2, 1]).check("both");
    assert_eq!(store.offered_game_kinds().check("both"), vec![1, 2]);
    store.set_offered_game_kinds(&[1]).check("one");
    assert_eq!(store.offered_game_kinds().check("one"), vec![1]);
    store.set_offered_game_kinds(&[]).check("an older server");
    assert!(store.offered_game_kinds().check("none").is_empty());
}
