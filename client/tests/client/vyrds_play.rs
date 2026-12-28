//! vyrds-games: what a device keeps of the referee's answers and of its own
//! requests, fast (no server): whom it believes, how an answer is merged, when
//! it may move, when it asks for its view, and the referee's inbox.

use client::engine::step::vyrds::{
    MoveRefusal, OwnPart, SyncFacts, Table, answer_believed, may_send_move, merge_answer, sync_due,
};
use client::keystore::MemoryKeyStore;
use client::store::{Store, VyrdsInboxBody, VyrdsInboxItem, VyrdsRequestRow};
use client::vyrds::seal::SealedRequest;
use client::vyrds::table::VyrdsTableView;

use crate::support::Check;

const GAME: [u8; 16] = [7; 16];
const CHAT: i64 = 1;

fn store() -> (tempfile::TempDir, Store) {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    (dir, store)
}

fn own<'a>(view: &'a [u8], refusal: &'a [u8], ruleset: &'a [u8]) -> Option<OwnPart<'a>> {
    Some(OwnPart {
        view,
        refusal,
        ruleset,
    })
}

fn request(id: u8, move_number: u32, is_move: bool) -> VyrdsRequestRow {
    VyrdsRequestRow {
        request_id: vec![id; 16],
        move_number,
        is_move,
    }
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
#[test]
fn an_answer_is_believed_only_from_the_group_s_referee_in_a_game_group() {
    assert!(answer_believed(true, Some("ref@game"), "ref@game"));
    assert!(
        !answer_believed(true, Some("ref@game"), "carol@s"),
        "a forged answer from a member",
    );
    assert!(
        !answer_believed(false, Some("ref@game"), "ref@game"),
        "outside a game group",
    );
    assert!(!answer_believed(true, None, "ref@game"), "no referee named");
    assert!(!answer_believed(true, Some(""), ""), "no referee named");
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn the_deal_gives_the_table_and_the_own_view() {
    let table = merge_answer(None, 0, b"table-0", own(b"rack-0", b"", b"rules")).expect("kept");
    assert_eq!(table.move_number, 0);
    assert_eq!(table.public_view, b"table-0");
    assert_eq!(table.own_view, b"rack-0");
    assert_eq!(table.ruleset, b"rules");
    assert!(table.own_is_current());

    let watcher = merge_answer(None, 0, b"table-0", None).expect("kept");
    assert!(watcher.own_view.is_empty());
    assert!(!watcher.own_is_current(), "no part, no rack");
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
#[test]
fn a_newer_answer_replaces_the_views_and_an_older_one_is_dropped() {
    let dealt = merge_answer(None, 0, b"table-0", own(b"rack-0", b"", b"rules")).expect("kept");
    let moved = merge_answer(Some(&dealt), 1, b"table-1", own(b"rack-1", b"", b"")).expect("kept");
    assert_eq!(moved.move_number, 1);
    assert_eq!(moved.public_view, b"table-1");
    assert_eq!(moved.own_view, b"rack-1");
    assert_eq!(moved.ruleset, b"rules", "the ruleset is sent once");
    assert!(moved.own_is_current());

    assert_eq!(merge_answer(Some(&moved), 0, b"table-0", None), None);
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn an_answer_with_no_part_leaves_the_own_view_behind() {
    let dealt = merge_answer(None, 0, b"table-0", own(b"rack-0", b"", b"rules")).expect("kept");
    let moved = merge_answer(Some(&dealt), 1, b"table-1", None).expect("kept");
    assert_eq!(moved.own_view, b"rack-0");
    assert!(
        !moved.own_is_current(),
        "the rack is the one of an older move",
    );
    let view = VyrdsTableView::new(Some(moved.clone()), &[]);
    assert_eq!(view.view, b"table-1");
    assert!(!view.own);

    let synced = merge_answer(Some(&moved), 1, b"", own(b"rack-1", b"", b"rules")).expect("kept");
    assert_eq!(synced.public_view, b"table-1", "a sync answer has no table");
    assert!(synced.own_is_current());
    let view = VyrdsTableView::new(Some(synced), &[]);
    assert_eq!(view.view, b"rack-1");
    assert!(view.own);
}

// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
#[test]
fn a_refusal_changes_nothing_but_the_refusal_and_goes_with_the_next_move() {
    let dealt = merge_answer(None, 3, b"table-3", own(b"rack-3", b"", b"rules")).expect("kept");
    let refused =
        merge_answer(Some(&dealt), 3, b"", own(b"rack-3", b"not a word", b"")).expect("kept");
    assert_eq!(refused.refusal, b"not a word");
    assert_eq!(refused.move_number, 3);
    assert_eq!(refused.public_view, b"table-3");
    assert_eq!(refused.own_view, b"rack-3");

    let other = merge_answer(Some(&dealt), 3, b"", None).expect("kept");
    assert_eq!(
        other, dealt,
        "another player's refusal tells this device nothing"
    );

    let moved =
        merge_answer(Some(&refused), 4, b"table-4", own(b"rack-4", b"", b"")).expect("kept");
    assert!(moved.refusal.is_empty());
}

// spec: vyrds-games/the-game-waits-for-the-referee
#[test]
fn a_move_is_sent_only_from_a_seat_with_a_current_view_and_no_move_waiting() {
    assert_eq!(may_send_move(true, true, false), Ok(()));
    assert_eq!(
        may_send_move(false, true, false),
        Err(MoveRefusal::NotSeated)
    );
    assert_eq!(may_send_move(true, false, false), Err(MoveRefusal::NoView));
    assert_eq!(
        may_send_move(true, true, true),
        Err(MoveRefusal::MoveWaiting),
        "no second move for the turn",
    );
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn a_device_asks_for_its_view_when_it_holds_none() {
    let late = SyncFacts {
        plays: true,
        seated: true,
        own_current: false,
        sync_waiting: false,
        key_posted_now: true,
        referee_answered: false,
    };
    assert!(sync_due(late), "a new device that just posted its key");
    assert!(
        sync_due(SyncFacts {
            key_posted_now: false,
            referee_answered: true,
            ..late
        }),
        "the referee answered with no part for this device",
    );
    assert!(
        !sync_due(SyncFacts {
            key_posted_now: false,
            ..late
        }),
        "the deal has not come yet",
    );
    assert!(!sync_due(SyncFacts {
        own_current: true,
        ..late
    }));
    assert!(
        !sync_due(SyncFacts {
            sync_waiting: true,
            ..late
        }),
        "one sync request at a time",
    );
    assert!(
        !sync_due(SyncFacts {
            seated: false,
            ..late
        }),
        "a watcher asks only when its user opens the board",
    );
    assert!(!sync_due(SyncFacts {
        plays: false,
        ..late
    }));
}

// spec: self-rejoin/a-device-returns-without-help
// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn a_device_back_in_the_game_group_asks_what_it_missed() {
    let (_dir, store) = store();
    let (parent, group) = (vec![1u8; 16], vec![2u8; 16]);
    store
        .set_group(&parent, crate::support::start_time(), 1)
        .check("the lobby");
    store
        .link_game_group(&group, &parent)
        .check("its game group");
    let table = Table {
        move_number: 2,
        public_view: b"table".to_vec(),
        own_view: b"rack".to_vec(),
        own_move_number: 2,
        ruleset: b"rules".to_vec(),
        ..Table::default()
    };
    let lobby = client::store::MAIN_CHAT;
    for chat in [lobby, CHAT] {
        store.set_vyrds_table(chat, &GAME, &table).check("set");
        store
            .add_vyrds_request(chat, &GAME, &request(1, 2, true))
            .check("a move whose answer was missed");
    }
    let held = |chat| store.vyrds_table(chat, &GAME).check("get").check("kept");
    assert!(!held(lobby).is_outdated());

    store.vyrds_returned(&group).check("back");
    assert!(held(lobby).is_outdated(), "the game may have gone on");
    assert_eq!(held(lobby).newest_view(), b"rack", "and shows until then");
    assert!(
        store
            .vyrds_requests(lobby, &GAME)
            .check("requests")
            .is_empty()
    );
    assert!(!held(CHAT).is_outdated(), "another chat's game");
    assert_eq!(store.vyrds_requests(CHAT, &GAME).check("requests").len(), 1);

    let answered = merge_answer(Some(&held(lobby)), 2, b"table", None).check("nothing missed");
    assert!(!answered.is_outdated());
}

// spec: vyrds-games/the-game-waits-for-the-referee
#[test]
fn a_request_waits_until_the_referee_answers_it() {
    let (_dir, store) = store();
    let waiting = || store.vyrds_requests(CHAT, &GAME).check("requests");
    store
        .add_vyrds_request(CHAT, &GAME, &request(1, 2, true))
        .check("move");
    store
        .add_vyrds_request(CHAT, &GAME, &request(2, 2, false))
        .check("sync");
    assert!(VyrdsTableView::new(None, &waiting()).move_waiting);

    store
        .settle_vyrds_requests(CHAT, &GAME, &[9; 16], 2)
        .check("another device's answer");
    assert_eq!(waiting().len(), 2);

    store
        .settle_vyrds_requests(CHAT, &GAME, &[1; 16], 3)
        .check("the move's answer");
    assert_eq!(waiting(), vec![request(2, 2, false)]);
    assert!(!VyrdsTableView::new(None, &waiting()).move_waiting);

    store
        .add_vyrds_request(CHAT, &GAME, &request(3, 3, true))
        .check("move");
    store
        .settle_vyrds_requests(CHAT, &GAME, &[], 4)
        .check("the game moved on without it");
    assert_eq!(waiting(), vec![request(2, 2, false)]);

    store.clear_vyrds_requests(CHAT).check("a new referee key");
    assert!(waiting().is_empty());
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
#[test]
fn the_table_is_kept_per_chat_and_game() {
    let (_dir, store) = store();
    assert_eq!(store.vyrds_table(CHAT, &GAME).check("none"), None);
    let table = Table {
        move_number: 2,
        public_view: b"table".to_vec(),
        own_view: b"rack".to_vec(),
        own_move_number: 2,
        ruleset: b"rules".to_vec(),
        refusal: b"no".to_vec(),
        behind: false,
    };
    store.set_vyrds_table(CHAT, &GAME, &table).check("set");
    assert_eq!(
        store.vyrds_table(CHAT, &GAME).check("get"),
        Some(table.clone())
    );
    assert_eq!(store.vyrds_table(CHAT + 1, &GAME).check("other chat"), None);

    store.clear_vyrds_refusal(CHAT, &GAME).check("moving again");
    assert!(
        store
            .vyrds_table(CHAT, &GAME)
            .check("get")
            .expect("kept")
            .refusal
            .is_empty()
    );
    assert!(
        !format!("{table:?}").contains("rack"),
        "a table prints sizes only",
    );
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn the_referee_s_inbox_keeps_keys_and_requests_in_order_until_taken() {
    let (_dir, store) = store();
    let item = |body| VyrdsInboxItem {
        id: 0,
        group_id: vec![3; 32],
        sender_user: "bob@s".to_owned(),
        sender_device: vec![4; 16],
        body,
    };
    let sealed = SealedRequest {
        key_id: vec![1; 8],
        game_id: GAME.to_vec(),
        enc: vec![2; 32],
        ciphertext: vec![5; 528],
    };
    store
        .push_vyrds_inbox(&item(VyrdsInboxBody::DeviceKey(vec![8; 32])))
        .check("key");
    store
        .push_vyrds_inbox(&item(VyrdsInboxBody::Request(sealed.clone())))
        .check("request");
    let inbox = store.vyrds_inbox(10).check("inbox");
    assert_eq!(inbox.len(), 2);
    assert_eq!(inbox[0].body, VyrdsInboxBody::DeviceKey(vec![8; 32]));
    assert_eq!(inbox[1].body, VyrdsInboxBody::Request(sealed));
    assert_eq!(inbox[1].sender_user, "bob@s");
    assert!(inbox[0].id < inbox[1].id);

    store.take_vyrds_inbox(inbox[0].id).check("take");
    assert_eq!(store.vyrds_inbox(10).check("inbox").len(), 1);
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn the_referee_takes_device_keys_ahead_of_the_requests_between_them() {
    let (_dir, store) = store();
    let item = |body| VyrdsInboxItem {
        id: 0,
        group_id: vec![3; 32],
        sender_user: "bob@s".to_owned(),
        sender_device: vec![4; 16],
        body,
    };
    let sealed = SealedRequest {
        key_id: vec![1; 8],
        game_id: GAME.to_vec(),
        enc: vec![2; 32],
        ciphertext: vec![5; 528],
    };
    for body in [
        VyrdsInboxBody::DeviceKey(vec![8; 32]),
        VyrdsInboxBody::Request(sealed.clone()),
        VyrdsInboxBody::DeviceKey(vec![9; 32]),
    ] {
        store.push_vyrds_inbox(&item(body)).check("push");
    }

    let keys = store.vyrds_key_inbox(10).check("keys");
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].body, VyrdsInboxBody::DeviceKey(vec![8; 32]));
    assert_eq!(keys[1].body, VyrdsInboxBody::DeviceKey(vec![9; 32]));
    assert_eq!(keys[1].sender_device, [4; 16]);
    assert_eq!(store.vyrds_key_inbox(1).check("one key").len(), 1);

    let ids: Vec<i64> = keys.iter().map(|key| key.id).collect();
    store.drop_vyrds_inbox(&ids).check("drop");
    assert!(store.vyrds_key_inbox(10).check("keys").is_empty());
    let left = store.vyrds_inbox(10).check("inbox");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].body, VyrdsInboxBody::Request(sealed));
}
