//! game-exit: how a user ends or clears a game on their device (change
//! `clear-stuck-games`). Fast: the pure rules and the store, no server.

use std::time::SystemTime;

use client::UserId;
use client::engine::step::game_exit::{
    ClearedAs, GameExit, VyrdsFacts, cleared_after_answer, left_game_resigns, pipopipette_exit,
    resignation_due, vyrds_exit,
};
use client::games::content::{DecodedGameEvent, GameAction, GameKind};
use client::games::{Event, EventKind, Game, GameOutcome, GameView};
use client::keystore::MemoryKeyStore;
use client::messaging::encode_game;
use client::store::{IncomingMessage, MAIN_CHAT, OutgoingMessage, Store};
use client::vyrds::seats::VyrdsSeatsView;
use protocol::vyrds_games::{SeatEvent, SeatPhase, Seats, VyrdsStart};

use crate::support::Check;

const GAME: [u8; 16] = [7; 16];

/// A game the referee has not been heard of on this device.
const UNOPENED: VyrdsFacts = VyrdsFacts {
    opened: false,
    ended: false,
    cleared: None,
};
const OPENED: VyrdsFacts = VyrdsFacts {
    opened: true,
    ..UNOPENED
};

fn u(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn cleared(facts: VyrdsFacts, cleared: ClearedAs) -> VyrdsFacts {
    VyrdsFacts {
        cleared: Some(cleared),
        ..facts
    }
}

/// The seats of a game Alice started, after `events`.
fn seats(invited: &[&str], events: &[(&str, SeatEvent<'_, UserId>)]) -> Seats<UserId> {
    let mut players = vec![u("alice")];
    players.extend(invited.iter().map(|name| u(name)));
    let start = VyrdsStart {
        players: &players,
        open_seats: 0,
        box_rows: 0,
        box_cols: 0,
        move_timeout_ms: 0,
    };
    let mut seats = Seats::open(&u("alice"), &start).check("the seats open");
    for (sender, event) in events {
        assert!(seats.apply(&u(sender), event), "{sender}'s event counts");
    }
    seats
}

fn view(seats: &Seats<UserId>, you: &str, facts: VyrdsFacts) -> VyrdsSeatsView {
    VyrdsSeatsView::from_seats(GAME, seats, &u(you), facts)
}

fn game(players: &[&str], open_seats: u32, events: &[(&str, EventKind)]) -> Game {
    let start = EventKind::Start {
        box_rows: 2,
        box_cols: 2,
        players: players.iter().map(|name| u(name)).collect(),
        open_seats,
        move_timeout_ms: 0,
    };
    let mut log = vec![("alice", start)];
    log.extend(events.iter().cloned());
    let log: Vec<Event> = log
        .into_iter()
        .map(|(actor, kind)| Event {
            actor: u(actor),
            kind,
            accepted_at_ms: 0,
        })
        .collect();
    Game::fold(&log)
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    (dir, store)
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_vyrds_game_has_one_way_out_for_everyone_who_sees_its_chip() {
    let waiting = seats(&["bob", "carol"], &[("carol", SeatEvent::Join)]);
    let exits = |seats: &Seats<UserId>, facts| {
        ["alice", "bob", "carol", "dave"].map(|you| vyrds_exit(&u(you), seats, facts))
    };
    assert_eq!(
        exits(&waiting, UNOPENED),
        [
            GameExit::Cancel,
            GameExit::Decline,
            GameExit::Leave,
            GameExit::Hide
        ]
    );
    let active = seats(
        &["bob", "carol"],
        &[("carol", SeatEvent::Join), ("bob", SeatEvent::Join)],
    );
    assert_eq!(
        exits(&active, UNOPENED),
        [
            GameExit::Cancel,
            GameExit::Cancel,
            GameExit::Cancel,
            GameExit::Hide
        ]
    );
    assert_eq!(
        exits(&active, OPENED),
        [
            GameExit::Resign,
            GameExit::Resign,
            GameExit::Resign,
            GameExit::Hide
        ]
    );
    let ended = VyrdsFacts {
        ended: true,
        ..OPENED
    };
    assert_eq!(exits(&active, ended), [GameExit::None; 4]);
    assert_eq!(
        exits(&active, cleared(OPENED, ClearedAs::Hidden)),
        [GameExit::None; 4]
    );
    let declined = seats(&["bob", "carol"], &[("bob", SeatEvent::Resign)]);
    let bobs = view(&declined, "bob", UNOPENED);
    assert_eq!((bobs.exit, bobs.cleared), (GameExit::None, true));
}

// spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
#[test]
fn a_cancel_shows_at_once_here_and_on_every_device_without_an_answer() {
    let mut active = seats(&["bob"], &[("bob", SeatEvent::Join)]);
    let stuck = view(&active, "bob", UNOPENED);
    assert_eq!(stuck.phase, SeatPhase::Active);
    assert!(stuck.you_are_player && !stuck.cleared);

    let mine = view(&active, "bob", cleared(UNOPENED, ClearedAs::LeftUnopened));
    assert_eq!(mine.phase, SeatPhase::Cancelled);
    assert!(mine.cleared && mine.you_left && !mine.you_are_player);
    assert!(mine.order.is_empty());

    assert_eq!(view(&active, "alice", UNOPENED).phase, SeatPhase::Active);
    assert!(!active.apply(&u("carol"), &SeatEvent::Resign));
    assert_eq!(view(&active, "alice", UNOPENED).phase, SeatPhase::Active);
    assert!(active.apply(&u("bob"), &SeatEvent::Resign));
    let hers = view(&active, "alice", UNOPENED);
    assert_eq!(hers.phase, SeatPhase::Cancelled);
    assert_eq!(hers.exit, GameExit::None);

    // The starter's cancel of a waiting game needs no server either.
    let waiting = seats(&["bob"], &[]);
    let left = cleared(UNOPENED, ClearedAs::LeftUnopened);
    assert_eq!(view(&waiting, "alice", left).phase, SeatPhase::Cancelled);
    let bobs = view(&waiting, "bob", left);
    assert_eq!(bobs.phase, SeatPhase::Waiting);
    assert!(bobs.you_left && !bobs.you_can_join);
}

// spec: game-exit/an-answer-of-the-referee-beats-a-cancel
#[test]
fn a_game_the_referee_opened_is_never_shown_as_cancelled() {
    let active = seats(
        &["bob"],
        &[("bob", SeatEvent::Join), ("bob", SeatEvent::Resign)],
    );
    let hers = view(&active, "alice", OPENED);
    assert_eq!(hers.phase, SeatPhase::Active);
    assert_eq!(hers.exit, GameExit::Resign);
    assert_eq!(hers.order, [u("alice"), u("bob")]);
    assert_eq!(
        view(&active, "bob", cleared(OPENED, ClearedAs::LeftUnopened)).phase,
        SeatPhase::Active
    );

    let cancelled = ClearedAs::LeftUnopened;
    assert_eq!(cleared_after_answer(cancelled, 0, true), Some(cancelled));
    assert_eq!(cleared_after_answer(cancelled, 1, true), None);
    assert_eq!(
        cleared_after_answer(cancelled, 1, false),
        Some(ClearedAs::Left),
        "a user who turned Vyrds off is not put back into the game"
    );
    for other in [ClearedAs::Left, ClearedAs::Hidden] {
        assert_eq!(cleared_after_answer(other, 1, true), Some(other));
    }
}

// spec: game-exit/a-played-game-can-be-left-while-the-referee-is-away
#[test]
fn a_resignation_is_due_once_per_move_number_and_referee_key() {
    let left = cleared(OPENED, ClearedAs::Left);
    let due = |facts, at, last| resignation_due(true, facts, at, b"key", last);
    assert!(due(left, 3, None));
    assert!(!due(left, 3, Some((3, b"key"))));
    assert!(due(left, 4, Some((3, b"key"))), "the game moved on");
    assert!(due(left, 3, Some((3, b"old"))), "the referee's key changed");
    assert!(!resignation_due(false, left, 3, b"key", None), "no seat");
    assert!(!due(OPENED, 3, None), "still playing");
    assert!(!due(cleared(OPENED, ClearedAs::Hidden), 3, None));
    assert!(!due(cleared(UNOPENED, ClearedAs::LeftUnopened), 0, None));
    let ended = VyrdsFacts {
        ended: true,
        ..left
    };
    assert!(!due(ended, 3, None));

    let cancelled = cleared(OPENED, ClearedAs::LeftUnopened);
    assert!(due(cancelled, 0, None), "the deal crossed the cancel");
    assert!(!due(cancelled, 1, None), "a played game is not resigned");
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
// spec: la-pipopipette/a-resign-applies-however-the-board-was-built
#[test]
fn a_pipopipette_game_has_one_way_out_for_everyone_who_sees_its_chip() {
    let exits = |game: &Game| {
        ["alice", "bob", "carol", "dave"].map(|you| pipopipette_exit(&u(you), game, None))
    };
    let waiting = game(&["alice", "bob", "carol"], 0, &[("carol", EventKind::Join)]);
    assert_eq!(
        exits(&waiting),
        [
            GameExit::Cancel,
            GameExit::Decline,
            GameExit::Leave,
            GameExit::Hide
        ]
    );
    let open = game(&["alice"], 2, &[("carol", EventKind::Join)]);
    assert_eq!(
        exits(&open),
        [
            GameExit::Cancel,
            GameExit::Hide,
            GameExit::Leave,
            GameExit::Hide
        ]
    );
    let active = game(&["alice", "bob"], 0, &[("bob", EventKind::Join)]);
    assert_eq!(
        exits(&active),
        [
            GameExit::Resign,
            GameExit::Resign,
            GameExit::Hide,
            GameExit::Hide
        ]
    );
    let over = game(
        &["alice", "bob"],
        0,
        &[("bob", EventKind::Join), ("bob", EventKind::Resign)],
    );
    assert_eq!(exits(&over), [GameExit::None; 4]);
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
#[test]
fn a_pipopipette_game_the_user_left_takes_nothing_more_from_them() {
    let active = game(&["alice", "bob"], 0, &[("bob", EventKind::Join)]);
    let alice = u("alice");
    let left =
        GameView::from_game(GAME, &active, &alice).with_cleared(Some(ClearedAs::Left), &alice);
    assert!(left.cleared && left.you_left && !left.your_turn);
    assert_eq!(left.exit, GameExit::None);
    let hidden =
        GameView::from_game(GAME, &active, &alice).with_cleared(Some(ClearedAs::Hidden), &alice);
    assert!(hidden.cleared && !hidden.you_left && hidden.your_turn);

    let waiting = game(&["alice", "bob"], 0, &[]);
    let cancelled =
        GameView::from_game(GAME, &waiting, &alice).with_cleared(Some(ClearedAs::Left), &alice);
    assert!(cancelled.finished && !cancelled.waiting);
    assert_eq!(cancelled.outcome, Some(GameOutcome::NoContest));

    // The rules ignore the resign of a member who claimed an open seat while
    // the game waits: it is sent again once the game is played.
    let claimed = game(&["alice"], 2, &[("carol", EventKind::Join)]);
    assert!(!left_game_resigns(&u("carol"), &claimed, false));
    let begun = game(
        &["alice"],
        2,
        &[("carol", EventKind::Join), ("alice", EventKind::Begin)],
    );
    assert!(left_game_resigns(&u("carol"), &begun, false));
    assert!(!left_game_resigns(&u("carol"), &begun, true));
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
#[test]
fn a_cleared_game_stays_cleared_after_a_restart() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    assert_eq!(store.game_exit(MAIN_CHAT, &GAME).check("read"), None);
    store
        .set_game_exit(MAIN_CHAT, &GAME, ClearedAs::Left)
        .check("clear");
    store
        .set_game_resigned(MAIN_CHAT, &GAME, 3, b"key")
        .check("resigned");
    drop(store);

    let store = crate::support::open_store(dir.path(), &keys);
    let row = store
        .game_exit(MAIN_CHAT, &GAME)
        .check("read")
        .check("kept");
    assert_eq!(row.cleared, ClearedAs::Left);
    assert_eq!(row.resigned, Some((3, b"key".to_vec())));
    assert_eq!(store.game_exit(2, &GAME).check("read"), None);
    assert!(store.drop_game_exit(MAIN_CHAT, &GAME).check("drop"));
    assert!(!store.drop_game_exit(MAIN_CHAT, &GAME).check("drop"));
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
#[test]
fn a_cleared_invitation_waits_for_no_answer() {
    let (_dir, store) = store();
    let start = DecodedGameEvent {
        game_id: GAME,
        kind: GameKind::Pipopipette,
        action: GameAction::Start {
            box_rows: 2,
            box_cols: 2,
            players: vec![u("alice"), u("bob")],
            open_seats: 0,
            move_timeout_ms: 0,
        },
    };
    store
        .record_game_event(MAIN_CHAT, 1, &u("alice").to_string(), 0, &start)
        .check("record");
    store.mark_hidden_game(MAIN_CHAT, &GAME).check("mark");
    let at = SystemTime::now();
    store
        .insert_incoming(&IncomingMessage {
            server_seq: 1,
            msg_id: [1; 16],
            sender_user: "alice@s",
            sender_device: [2; 16],
            content: &encode_game(&start, at).check("encode"),
            accepted_at: at,
            received_at: at,
            mentions_me: false,
        })
        .check("insert");
    assert_eq!(
        store.games_waiting_in(MAIN_CHAT, &u("bob")).check("read"),
        1
    );
    store
        .set_game_exit(MAIN_CHAT, &GAME, ClearedAs::Left)
        .check("clear");
    assert_eq!(
        store.games_waiting_in(MAIN_CHAT, &u("bob")).check("read"),
        0
    );
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn a_waiting_setup_can_be_dropped_and_a_resignation_is_none() {
    let (_dir, store) = store();
    let queue = |id: u8, action: GameAction| {
        let event = DecodedGameEvent {
            game_id: GAME,
            kind: GameKind::Vyrds,
            action,
        };
        store
            .insert_outgoing_via_game_group(
                MAIN_CHAT,
                &OutgoingMessage {
                    msg_id: [id; 16],
                    sender_user: "alice@s",
                    sender_device: [6; 16],
                    content: &encode_game(&event, SystemTime::now()).check("encode"),
                    created_at: SystemTime::now(),
                },
            )
            .check("queue")
    };
    let resign = queue(1, GameAction::Resign);
    assert!(!store.has_unsent_via_game_group(MAIN_CHAT).check("read"));
    let start = queue(
        2,
        GameAction::Start {
            box_rows: 0,
            box_cols: 0,
            players: vec![u("alice"), u("bob")],
            open_seats: 0,
            move_timeout_ms: 0,
        },
    );
    assert!(store.has_unsent_via_game_group(MAIN_CHAT).check("read"));
    assert_eq!(store.drop_unsent_via_game_group(MAIN_CHAT).check("drop"), 1);
    assert!(!store.has_unsent_via_game_group(MAIN_CHAT).check("read"));
    assert!(store.message(start).check("read").is_none());
    assert!(store.message(resign).check("read").is_some());
}
