//! hidden-game-groups on the device (change `service-class-referee`): where a
//! chat's games are played, who creates its hidden game group, the parent
//! link, the sync pass and the setup wait (change `referee-always-on`). Fast: the pure decisions and the store, no
//! server.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime};

use client::engine::step::hidden::{
    GAME_SETUP_TIMEOUT, HiddenContent, LinkFacts, ParentRule, REQUEST_RETRY, Route, START_WAIT,
    SYNC_RETRY, Setup, SetupFacts, SyncFacts, answers_request, dm_removes_allowed, keeps,
    keeps_game_in, link_valid, parent_rule, route, setup, setup_timed_out, start_audience,
    start_ready, sync,
};
use client::keystore::MemoryKeyStore;
use client::messaging::{encode_game_group_request, is_silent_content};
use client::store::{MAIN_CHAT, OutgoingMessage};
use protocol::group_membership::GroupKind;
use protocol::hidden_game_groups::{SyncAction, desired_members};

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
        linked: false,
        requested_since: None,
    }
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn every_chat_but_game_groups_has_a_hidden_game_group() {
    assert_eq!(parent_rule(GroupKind::Dm), Some(ParentRule::Dm));
    assert_eq!(parent_rule(GroupKind::Named), Some(ParentRule::Admin));
    assert_eq!(parent_rule(GroupKind::System), Some(ParentRule::Admin));
    assert_eq!(parent_rule(GroupKind::Channels), Some(ParentRule::Admin));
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
    assert!(answers_request(Some(ParentRule::Admin), true, false));
    assert!(!answers_request(Some(ParentRule::Admin), false, false));
    assert!(!answers_request(Some(ParentRule::Admin), true, true));
    assert!(!answers_request(Some(ParentRule::Dm), true, false));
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
fn a_game_never_runs_in_the_chat_itself() {
    let chat = Some(ParentRule::Admin);
    assert_eq!(route(chat, false), Route::HiddenGroup);
    assert_eq!(route(Some(ParentRule::Dm), false), Route::HiddenGroup);
    assert_eq!(
        route(chat, true),
        Route::Refused,
        "a game started in the chat before hidden game groups is void"
    );
    assert_eq!(
        route(None, false),
        Route::InGroup,
        "a game group's own games stay in it"
    );
    for kind in [
        GroupKind::Dm,
        GroupKind::Named,
        GroupKind::System,
        GroupKind::Channels,
    ] {
        assert!(
            !keeps_game_in(kind),
            "{kind:?}: a game event in the chat is dropped"
        );
    }
    assert!(keeps_game_in(GroupKind::Game));
}

// spec: hidden-game-groups/hidden-game-groups-need-every-member-s-app
#[test]
fn no_leaf_gates_the_hidden_game_group() {
    // Nothing about the chat's leaves is read: a DM member or a parent admin
    // creates the group, and an admin answers a request, whatever old leaves
    // the chat holds (a long-inactive device cannot hold it back).
    assert_eq!(setup(facts(ParentRule::Dm, false)), Setup::Create);
    assert!(answers_request(Some(ParentRule::Admin), true, false));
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
        dm_users: (rule == ParentRule::Dm).then_some(("alice@home", "bob@home")),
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
// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
#[test]
fn a_dm_device_removes_the_other_dm_user_but_not_the_referee() {
    let decision = sync(&sync_facts(
        &["alice@home"],
        &["alice@home", "bob@home", "old-ref@game"],
        ParentRule::Dm,
        BTreeMap::new(),
        BTreeSet::new(),
    ));
    assert_eq!(
        decision.queue,
        [SyncAction::Remove("bob@home".into())],
        "Bob turned games off and cannot remove his own last leaf; the referee stays"
    );
}

// spec: la-pipopipette/starting-a-game
// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn a_game_start_waits_for_the_hidden_group_to_hold_everyone() {
    assert!(start_ready(ParentRule::Admin, true, 0, Duration::ZERO));
    assert!(
        !start_ready(ParentRule::Admin, true, 1, Duration::from_secs(1)),
        "a member still being added would miss the start"
    );
    assert!(
        start_ready(ParentRule::Admin, true, 1, START_WAIT),
        "a member who cannot be added does not hold the game"
    );
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn a_game_start_in_a_new_dm_waits_for_the_peer_who_is_not_in_it_yet() {
    let dm = Some(("akira@home".to_owned(), "bob@home".to_owned()));
    let only_akira = users(&["akira@home"]);
    assert_eq!(
        start_audience(&only_akira, &dm),
        BTreeSet::from(["akira@home", "bob@home"])
    );
    assert_eq!(
        start_audience(&users(&["akira@home", "carol@home"]), &None),
        BTreeSet::from(["akira@home", "carol@home"]),
        "any other chat: its members"
    );
    assert!(start_ready(ParentRule::Dm, true, 0, Duration::ZERO));
    assert!(
        !start_ready(ParentRule::Dm, true, 1, GAME_SETUP_TIMEOUT),
        "the only opponent is never waived"
    );
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[test]
fn a_game_start_never_goes_without_the_referee_and_times_out() {
    assert!(
        !start_ready(ParentRule::Admin, false, 0, START_WAIT * 10),
        "the referee is never waived"
    );
    let connected = now();
    assert!(!setup_timed_out(
        connected,
        connected,
        connected + GAME_SETUP_TIMEOUT / 2
    ));
    assert!(setup_timed_out(
        connected,
        connected,
        connected + GAME_SETUP_TIMEOUT
    ));
    let queued_offline = connected - Duration::from_secs(3600);
    assert!(
        !setup_timed_out(
            queued_offline,
            connected,
            connected + Duration::from_secs(1)
        ),
        "a start queued offline gets the full wait once connected"
    );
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
        dm_users: None,
        pending: BTreeMap::new(),
        busy: BTreeSet::new(),
    });
    assert_eq!(decision.queue, [SyncAction::Remove("carol@home".into())]);
}

// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
#[test]
fn a_dm_user_removes_the_other_only_after_they_turned_games_off() {
    let bob_off = |user: &str| user == "bob@home";
    assert!(dm_removes_allowed("alice@home", ["bob@home"], bob_off));
    assert!(
        !dm_removes_allowed("alice@home", ["bob@home"], |_| false),
        "Alice cannot drop Bob mid-game while his games are on"
    );
    assert!(
        dm_removes_allowed("alice@home", ["alice@home"], |_| false),
        "her own devices"
    );
    assert!(dm_removes_allowed(
        "alice@home",
        std::iter::empty::<&str>(),
        |_| false
    ));
}

fn game_event(action: client::games::GameAction) -> client::games::content::DecodedGameEvent {
    client::games::content::DecodedGameEvent {
        game_id: GAME,
        kind: client::games::GameKind::Pipopipette,
        action,
    }
}

fn user(name: &str) -> client::UserId {
    client::UserId::parse(name).expect("user id")
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[test]
fn a_removal_voids_a_hidden_game_at_its_place_in_the_log() {
    use client::games::{GameAction, GameResult};
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    let start = game_event(GameAction::Start {
        box_rows: 2,
        box_cols: 2,
        players: vec![user("alice@home"), user("bob@home")],
        open_seats: 0,
        move_timeout_ms: 0,
    });
    let join = game_event(GameAction::Join);
    store
        .record_game_event(MAIN_CHAT, 1, "alice@home", 0, &start)
        .expect("start");
    store
        .record_game_event(MAIN_CHAT, 2, "bob@home", 0, &join)
        .expect("join");
    store
        .mark_game_removal(MAIN_CHAT, "bob@home", 3)
        .expect("removal");
    let game = store.game(MAIN_CHAT, &GAME).expect("read").expect("game");
    assert!(
        game.is_active(),
        "a game started in the chat itself is not a hidden game group's"
    );

    store.mark_hidden_game(MAIN_CHAT, &GAME).expect("mark");
    let game = store.game(MAIN_CHAT, &GAME).expect("read").expect("game");
    assert_eq!(game.result(), Some(GameResult::Void));
    assert!(game.view().resigned.is_empty(), "nobody resigned");

    store
        .record_game_event(
            MAIN_CHAT,
            4,
            "alice@home",
            0,
            &game_event(GameAction::Resign),
        )
        .expect("a later resign");
    assert_eq!(
        store
            .game(MAIN_CHAT, &GAME)
            .expect("read")
            .expect("game")
            .result(),
        Some(GameResult::Void),
        "nothing after the removal decides it"
    );
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
//
// The one-server flow (task 10.7): the admin removes Bob from a named group,
// the sync pass removes him from its hidden game group too, and the game he
// was playing there ends void.
#[tokio::test(flavor = "multi_thread")]
async fn removing_bob_from_a_named_group_removes_him_from_its_game_group() {
    use crate::support::Check;
    use crate::support::device;
    use crate::support::server::TestServer;
    use client::games::GameOutcome;
    use client::{ChatId, Client, UserId};

    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [
        device::member(&admin),
        device::member(&alice),
        device::member(&bob),
    ];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    let weekend = admin
        .client
        .create_named_group(Some("Weekend"), &[alice.user(), bob.user()])
        .await
        .check("create Weekend");
    let game_id = admin
        .client
        .start_game(weekend, 2, 2, &[bob.user()], 0, 0)
        .check("start a game in Weekend");
    let game_group = |c: &Client| -> Option<ChatId> {
        c.game_group_chats()
            .ok()?
            .into_iter()
            .find(|chat| c.game_group_parent(*chat).ok().flatten() == Some(weekend))
    };
    let holds = |c: &Client, user: &UserId| {
        game_group(c).is_some_and(|chat| {
            c.group_members(chat)
                .is_ok_and(|members| members.iter().any(|m| m.user == *user))
        })
    };
    admin
        .wait_until("the game group holds Alice and Bob", |c| {
            holds(c, &alice.user()) && holds(c, &bob.user())
        })
        .await;

    let named = |c: &Client| -> Option<ChatId> {
        c.chats()
            .ok()?
            .into_iter()
            .find(|chat| matches!(chat.kind, client::ChatKind::Group { .. }))
            .map(|chat| chat.id)
    };
    bob.wait_until("bob holds the game", |c| {
        named(c).is_some_and(|chat| c.game_state(chat, game_id).ok().flatten().is_some())
    })
    .await;
    let bob_weekend = named(&bob.client).expect("bob's Weekend");
    bob.client
        .join_game(bob_weekend, game_id)
        .check("bob joins");
    let outcome_on = |device: &crate::support::device::Device, chat: ChatId| {
        device
            .client
            .game_state(chat, game_id)
            .ok()
            .flatten()
            .and_then(|view| view.outcome)
    };
    admin
        .wait_until("the game is active", |c| {
            c.game_state(weekend, game_id)
                .ok()
                .flatten()
                .is_some_and(|view| view.active)
        })
        .await;

    admin
        .client
        .remove_from_group(weekend, &bob.user())
        .await
        .check("remove Bob from Weekend");
    admin
        .wait_until("the sync pass removes Bob from the game group", |c| {
            !holds(c, &bob.user())
        })
        .await;
    assert!(
        holds(&admin.client, &alice.user()),
        "Alice is still in the game group"
    );
    // The core records the removal after it merged the commit: no winner, nobody
    // resigned.
    admin
        .wait_until("Bob's removal voids the game", |_| {
            outcome_on(&admin, weekend) == Some(GameOutcome::Void)
        })
        .await;
    alice
        .wait_until("alice joined Weekend", |c| named(c).is_some())
        .await;
    let alice_weekend = named(&alice.client).expect("alice's Weekend");
    alice
        .wait_until("alice sees the game cancelled", |_| {
            outcome_on(&alice, alice_weekend) == Some(GameOutcome::Void)
        })
        .await;
}
