//! hidden-game-groups on the device (change `service-class-referee`): where a
//! chat's games are played, who creates its hidden game group, the gate, the
//! parent link, and the sync pass. Fast: the pure decisions and the store, no
//! server.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime};

use client::engine::step::hidden::{
    HiddenContent, LinkFacts, ParentRule, REQUEST_RETRY, Route, SYNC_RETRY, Setup, SetupFacts,
    SyncFacts, answers_request, gate_open, keeps, link_valid, parent_rule, route, setup, sync,
};
use client::keystore::MemoryKeyStore;
use client::messaging::{encode_game_group_request, is_silent_content};
use client::store::{MAIN_CHAT, OutgoingMessage};
use protocol::group_membership::GroupKind;
use protocol::hidden_game_groups::{HIDDEN_GAME_GROUP_CAPABILITY, SyncAction, desired_members};

const PARENT: [u8; 16] = [1; 16];
const OTHER_PARENT: [u8; 16] = [2; 16];
const GAME_GROUP: [u8; 16] = [3; 16];
const OTHER_GAME_GROUP: [u8; 16] = [4; 16];
const GAME: [u8; 16] = [9; 16];

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn users(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn facts(rule: ParentRule, parent_admin: bool) -> SetupFacts {
    SetupFacts {
        rule,
        parent_admin,
        gate_open: true,
        linked: false,
        requested_since: None,
    }
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn every_chat_but_channels_and_game_groups_has_a_hidden_game_group() {
    assert_eq!(parent_rule(GroupKind::Dm), Some(ParentRule::Dm));
    assert_eq!(parent_rule(GroupKind::Named), Some(ParentRule::Admin));
    assert_eq!(parent_rule(GroupKind::System), Some(ParentRule::Admin));
    assert_eq!(parent_rule(GroupKind::Channels), None);
    assert_eq!(parent_rule(GroupKind::Game), None);
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn a_dm_user_or_an_admin_creates_it_and_anyone_else_asks() {
    assert_eq!(setup(facts(ParentRule::Dm, false)), Setup::Create);
    assert_eq!(setup(facts(ParentRule::Admin, true)), Setup::Create);
    assert_eq!(setup(facts(ParentRule::Admin, false)), Setup::Request);
    let asked = SetupFacts {
        requested_since: Some(Duration::from_secs(5)),
        ..facts(ParentRule::Admin, false)
    };
    assert_eq!(setup(asked), Setup::Wait, "asks once at a time");
    let again = SetupFacts {
        requested_since: Some(REQUEST_RETRY),
        ..facts(ParentRule::Admin, false)
    };
    assert_eq!(setup(again), Setup::Request);
    let linked = SetupFacts {
        linked: true,
        ..facts(ParentRule::Admin, false)
    };
    assert_eq!(setup(linked), Setup::Ready);
    assert!(answers_request(Some(ParentRule::Admin), true, true, false));
    assert!(!answers_request(
        Some(ParentRule::Admin),
        false,
        true,
        false
    ));
    assert!(!answers_request(Some(ParentRule::Admin), true, true, true));
    assert!(!answers_request(Some(ParentRule::Dm), true, true, false));
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn the_request_is_silent_and_only_game_content_stays_in_a_hidden_group() {
    let request = encode_game_group_request(now()).expect("encode");
    assert!(is_silent_content(&request), "no bubble, no unread, no push");
    assert!(keeps(HiddenContent::Game));
    assert!(keeps(HiddenContent::Settings));
    assert!(keeps(HiddenContent::Referee));
    assert!(!keeps(HiddenContent::Other));
}

// spec: la-pipopipette/starting-a-game
// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn a_new_game_goes_to_the_hidden_group_and_an_old_one_stays_in_the_chat() {
    let chat = Some(ParentRule::Admin);
    assert_eq!(route(chat, true, false, false), Route::HiddenGroup);
    assert_eq!(route(chat, false, true, false), Route::HiddenGroup);
    assert_eq!(
        route(chat, false, false, true),
        Route::InChat,
        "a game started in the chat before hidden game groups keeps folding there"
    );
    assert_eq!(
        route(None, true, false, false),
        Route::InChat,
        "a game group's own games stay in it"
    );
}

// spec: hidden-game-groups/hidden-game-groups-need-every-members-app
#[test]
fn every_leaf_must_list_the_capability() {
    let new: &[u16] = &[0xF0A8, HIDDEN_GAME_GROUP_CAPABILITY];
    let old: &[u16] = &[0xF0A8];
    assert!(gate_open([new, new]));
    assert!(!gate_open([new, old]), "one old app closes it");
    assert!(!gate_open(std::iter::empty::<&[u16]>()));
    let closed = SetupFacts {
        gate_open: false,
        ..facts(ParentRule::Dm, false)
    };
    assert_eq!(setup(closed), Setup::AppTooOld);
    assert!(!answers_request(
        Some(ParentRule::Admin),
        true,
        false,
        false
    ));
}

// spec: hidden-game-groups/hidden-game-groups-never-appear-in-any-list
#[test]
fn a_parent_link_is_honoured_only_from_the_chat_authority() {
    let valid = LinkFacts {
        rule: Some(ParentRule::Admin),
        sender_authorised: true,
        parent_taken: false,
        members_in_parent: true,
    };
    assert!(link_valid(valid));
    assert!(!link_valid(LinkFacts {
        sender_authorised: false,
        ..valid
    }));
    assert!(!link_valid(LinkFacts {
        parent_taken: true,
        ..valid
    }));
    assert!(!link_valid(LinkFacts {
        members_in_parent: false,
        ..valid
    }));
    assert!(!link_valid(LinkFacts {
        rule: None,
        ..valid
    }));
}

// spec: hidden-game-groups/hidden-game-groups-never-appear-in-any-list
// spec: game-push/a-game-push-opens-its-game-group
#[test]
fn a_chat_has_one_hidden_game_group_and_it_maps_back() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    assert!(store.link_game_group(&GAME_GROUP, &PARENT).expect("link"));
    assert!(
        store.link_game_group(&GAME_GROUP, &PARENT).expect("link"),
        "linking again is a no-op"
    );
    assert!(
        !store
            .link_game_group(&OTHER_GAME_GROUP, &PARENT)
            .expect("link"),
        "a chat has at most one hidden game group"
    );
    assert!(
        !store
            .link_game_group(&GAME_GROUP, &OTHER_PARENT)
            .expect("link"),
        "a game group belongs to one chat"
    );
    assert_eq!(
        store.game_group_parent(&GAME_GROUP).expect("read"),
        Some(PARENT.to_vec())
    );
    assert_eq!(
        store.game_group_of_parent(&PARENT).expect("read"),
        Some(GAME_GROUP.to_vec())
    );
    assert_eq!(
        store.game_group_parent(&OTHER_GAME_GROUP).expect("read"),
        None,
        "an unlinked game group belongs to no chat"
    );
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn own_games_wait_for_the_hidden_game_group_under_the_chat() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    assert!(
        store
            .chats_waiting_for_game_group()
            .expect("read")
            .is_empty()
    );
    let content = encode_game_group_request(now()).expect("encode");
    let id = store
        .insert_outgoing_via_game_group(
            MAIN_CHAT,
            &OutgoingMessage {
                msg_id: [5; 16],
                sender_user: "alice@home",
                sender_device: [6; 16],
                content: &content,
                created_at: now(),
            },
        )
        .expect("queue");
    store.mark_hidden_game(MAIN_CHAT, &GAME).expect("mark");
    assert!(store.has_unsent_via_game_group(MAIN_CHAT).expect("read"));
    assert!(
        !store.has_unsent_in(MAIN_CHAT).expect("read"),
        "the chat's own lane is free"
    );
    assert_eq!(
        store.chats_waiting_for_game_group().expect("read"),
        [MAIN_CHAT]
    );
    assert!(store.is_hidden_game(MAIN_CHAT, &GAME).expect("read"));
    let stored = store.message(id).expect("read").expect("stored");
    assert!(stored.via_game_group);
    assert_eq!(stored.chat, MAIN_CHAT, "shown under the chat");
}

fn sync_facts<'a>(
    desired: &[&str],
    actual: &[&str],
    rule: ParentRule,
    pending: BTreeMap<SyncAction, Duration>,
    busy: BTreeSet<SyncAction>,
) -> SyncFacts<'a> {
    SyncFacts {
        desired: users(desired),
        actual: users(actual),
        own_user: "alice@home",
        rule,
        pending,
        busy,
    }
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn the_sync_adds_and_removes_to_mirror_the_chat() {
    let decision = sync(&sync_facts(
        &["alice@home", "bob@home", "ref@game"],
        &["alice@home", "carol@home"],
        ParentRule::Admin,
        BTreeMap::new(),
        BTreeSet::new(),
    ));
    assert_eq!(
        decision.queue,
        [
            SyncAction::Add("bob@home".into()),
            SyncAction::Add("ref@game".into()),
            SyncAction::Remove("carol@home".into()),
        ]
    );
    assert!(decision.keep.is_empty() && decision.done.is_empty());
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn a_dm_device_removes_no_other_user() {
    let decision = sync(&sync_facts(
        &["alice@home"],
        &["alice@home", "bob@home"],
        ParentRule::Dm,
        BTreeMap::new(),
        BTreeSet::new(),
    ));
    assert!(decision.queue.is_empty());
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
#[test]
fn a_pending_action_is_queued_once_and_again_after_the_retry() {
    let add = SyncAction::Add("bob@home".into());
    let gone = SyncAction::Remove("carol@home".into());
    let fresh = BTreeMap::from([
        (add.clone(), Duration::from_secs(1)),
        (gone.clone(), SYNC_RETRY),
    ]);
    let decision = sync(&sync_facts(
        &["alice@home", "bob@home"],
        &["alice@home"],
        ParentRule::Admin,
        fresh,
        BTreeSet::new(),
    ));
    assert!(decision.queue.is_empty(), "the add is still in flight");
    assert_eq!(decision.keep, std::slice::from_ref(&add));
    assert_eq!(decision.done, [gone], "carol left: the remove is done");

    let stale = BTreeMap::from([(add.clone(), SYNC_RETRY)]);
    let decision = sync(&sync_facts(
        &["alice@home", "bob@home"],
        &["alice@home"],
        ParentRule::Admin,
        stale.clone(),
        BTreeSet::new(),
    ));
    assert_eq!(
        decision.queue,
        std::slice::from_ref(&add),
        "it did not land: again"
    );

    let decision = sync(&sync_facts(
        &["alice@home", "bob@home"],
        &["alice@home"],
        ParentRule::Admin,
        stale,
        BTreeSet::from([add.clone()]),
    ));
    assert_eq!(decision.keep, [add], "its job is still queued");
}

// spec: hidden-game-groups/the-games-switch-is-the-only-consent
#[test]
fn games_off_members_are_left_out_and_removed() {
    let desired = desired_members(
        ["alice@home", "bob@home", "carol@home"],
        |user| user == "carol@home",
        Some("ref@game"),
    );
    assert_eq!(desired, users(&["alice@home", "bob@home", "ref@game"]));
    let decision = sync(&SyncFacts {
        desired,
        actual: users(&["alice@home", "bob@home", "carol@home", "ref@game"]),
        own_user: "alice@home",
        rule: ParentRule::Admin,
        pending: BTreeMap::new(),
        busy: BTreeSet::new(),
    });
    assert_eq!(decision.queue, [SyncAction::Remove("carol@home".into())]);
}
