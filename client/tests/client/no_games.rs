//! no-games: a user's "no games for me" switch (change `no-games-switch`). The
//! pure rules, the profile merge, and end to end against the real server: the
//! opt-out travels in the lobby `Profile`, invites are declined, games are
//! resigned, game groups go quiet and their admins remove the member.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::games::opt_out;
use client::games::{
    DecodedGameEvent, Event as GameEvent, EventKind, Game, GameAction, GameOutcome,
};
use client::keystore::MemoryKeyStore;
use client::store::{OutgoingMessage, ProfileRow, Store};
use client::{ChatId, ChatKind, ClientError, Clock as _, Event, UserId};

fn u(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn fold(events: &[(&str, EventKind)]) -> Game {
    let events: Vec<GameEvent> = events
        .iter()
        .map(|(actor, kind)| GameEvent {
            actor: u(actor),
            kind: kind.clone(),
            accepted_at_ms: 0,
        })
        .collect();
    Game::fold(&events)
}

fn start(players: &[&str], open_seats: u32) -> (&'static str, EventKind) {
    let starter: &'static str = match players.first() {
        Some(&"alice") => "alice",
        _ => "bob",
    };
    (
        starter,
        EventKind::Start {
            box_rows: 2,
            box_cols: 2,
            players: players.iter().map(|p| u(p)).collect(),
            open_seats,
            move_timeout_ms: 0,
        },
    )
}

fn event(action: GameAction) -> DecodedGameEvent {
    DecodedGameEvent {
        game_id: [7; 16],
        action,
    }
}

// spec: no-games/an-opted-out-device-declines-invites
#[test]
fn an_opted_out_named_invitee_declines_once() {
    let game = fold(&[start(&["alice", "bob"], 0)]);
    assert!(opt_out::declines(true, &u("bob"), &game, false));
    assert!(
        !opt_out::declines(false, &u("bob"), &game, false),
        "games on"
    );
    assert!(
        !opt_out::declines(true, &u("bob"), &game, true),
        "a resign is already sending"
    );
    assert!(
        !opt_out::declines(true, &u("alice"), &game, false),
        "the starter is not an invitee"
    );
    let seats = fold(&[start(&["alice"], 1)]);
    assert!(
        !opt_out::declines(true, &u("bob"), &seats, false),
        "an open seat names no one"
    );
}

// spec: no-games/an-opted-out-device-declines-invites
#[test]
fn no_decline_once_the_invitee_joined_or_declined() {
    let joined = fold(&[
        start(&["alice", "bob", "carol"], 0),
        ("bob", EventKind::Join),
    ]);
    assert!(!opt_out::declines(true, &u("bob"), &joined, false));
    let declined = fold(&[
        start(&["alice", "bob", "carol"], 0),
        ("bob", EventKind::Resign),
    ]);
    assert!(!opt_out::declines(true, &u("bob"), &declined, false));
}

// spec: no-games/an-opted-out-device-stays-silent-in-a-game-group
#[test]
fn an_opted_out_device_sends_nothing_into_a_game_group() {
    let resign = event(GameAction::Resign);
    let join = event(GameAction::Join);
    assert!(!opt_out::may_send(true, true, None), "no text");
    assert!(!opt_out::may_send(true, true, Some(&resign)), "no resign");
    assert!(opt_out::may_send(true, false, None), "text elsewhere");
    assert!(opt_out::may_send(true, false, Some(&resign)), "a decline");
    assert!(!opt_out::may_send(true, false, Some(&join)), "no join");
    assert!(opt_out::may_send(false, true, Some(&join)), "games on");
}

// spec: no-games/turning-games-off-resigns-unfinished-games
#[test]
fn players_and_waiting_invitees_must_resign() {
    let waiting = fold(&[start(&["alice", "bob"], 0)]);
    assert!(opt_out::must_resign(&u("bob"), &waiting));
    assert!(opt_out::must_resign(&u("alice"), &waiting));
    assert!(!opt_out::must_resign(&u("carol"), &waiting), "a spectator");
    let active = fold(&[start(&["alice", "bob"], 0), ("bob", EventKind::Join)]);
    assert!(opt_out::must_resign(&u("bob"), &active));
    let joined_waiting = fold(&[
        start(&["alice", "bob", "carol"], 0),
        ("bob", EventKind::Join),
    ]);
    assert!(!joined_waiting.is_active(), "carol has not joined yet");
    assert!(
        opt_out::must_resign(&u("bob"), &joined_waiting),
        "a joined invitee of a waiting game"
    );
    let over = fold(&[
        start(&["alice", "bob"], 0),
        ("bob", EventKind::Join),
        ("bob", EventKind::Resign),
    ]);
    assert!(!opt_out::must_resign(&u("alice"), &over), "finished");
}

fn games(off: Option<bool>) -> ProfileRow {
    ProfileRow {
        games_off: off,
        ..ProfileRow::default()
    }
}

// spec: message-content/no-games-setting-travels-in-the-profile
#[test]
fn the_newest_games_setting_wins_and_absence_keeps_it() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    let at = |row: ProfileRow, ms: i64| ProfileRow {
        games_off_at: Some(ms),
        ..row
    };
    let read = || {
        store
            .profile("bob@s")
            .check("read")
            .and_then(|p| p.games_off)
    };
    store
        .set_profile("bob@s", &at(games(Some(true)), 2_000), now)
        .check("off");
    assert_eq!(read(), Some(true));
    store
        .set_profile("bob@s", &games(None), now)
        .check("an older app's profile");
    assert_eq!(read(), Some(true), "absent keeps the stored value");
    store
        .set_profile("bob@s", &at(games(Some(false)), 1_000), now)
        .check("a stale on");
    assert_eq!(read(), Some(true), "an older setting loses");
    store
        .set_profile("bob@s", &at(games(Some(false)), 3_000), now)
        .check("a newer on");
    assert_eq!(read(), Some(false), "the newest setting wins");
}

/// The admin, Alice and Bob in the lobby, seeing each other.
async fn lobby(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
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
    (admin, alice, bob)
}

async fn wait_games_off(device: &Device, who: &UserId) {
    device
        .wait_until("bob's games-off setting arrives", |c| {
            c.user_games_off(who).unwrap_or(false)
        })
        .await;
}

fn outcome(device: &Device, chat: ChatId, game_id: [u8; 16]) -> Option<GameOutcome> {
    device
        .client
        .game_state(chat, game_id)
        .ok()
        .flatten()
        .and_then(|v| v.outcome)
}

// spec: no-games/a-user-can-turn-games-off
// spec: no-games/an-opted-out-device-declines-invites
#[tokio::test(flavor = "multi_thread")]
async fn an_opted_out_user_declines_a_dm_invite_from_an_older_app() {
    let server = TestServer::start().await;
    let (_admin, alice, bob) = lobby(&server).await;
    assert!(
        !bob.client.games_off().check("default"),
        "games are on by default"
    );
    bob.client.set_games_off(true).check("turn games off");
    assert!(bob.client.games_off().check("off"));
    wait_games_off(&alice, &bob.user()).await;

    // An older app ignores the setting and invites Bob anyway, in the DM
    // itself: it knows no hidden game groups.
    let chat = alice.client.open_dm(&bob.user()).await.check("open dm");
    let game_id = [7; 16];
    let start = client::messaging::encode_game(
        &DecodedGameEvent {
            game_id,
            action: GameAction::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![alice.user(), bob.user()],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        },
        alice.clock.now(),
    )
    .check("encode the start");
    let mut msg_id = [0u8; 16];
    getrandom::fill(&mut msg_id).check("randomness");
    let sender = alice.user().to_string();
    Store::open(&alice.data_dir().join(client::DATABASE_FILE), &alice.keys)
        .check("open alice's store")
        .insert_outgoing_in(
            chat.0,
            &OutgoingMessage {
                msg_id,
                sender_user: &sender,
                sender_device: alice.device_id(),
                content: &start,
                created_at: alice.clock.now(),
            },
        )
        .check("queue the older app's start");
    alice
        .client
        .send_message_in(chat, "a game?", &[], None)
        .check("send");
    alice
        .wait_until("bob's device declines", |c| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.finished)
        })
        .await;
    assert!(
        outcome(&alice, chat, game_id).is_none_or(|o| matches!(o, GameOutcome::NoContest)),
        "a declined two-player invite is cancelled",
    );
    let b_chat = bob.client.open_dm(&alice.user()).await.check("bob's dm");
    assert!(
        matches!(
            bob.client.join_game(b_chat, game_id),
            Err(ClientError::GamesOff)
        ),
        "an opted-out device never joins",
    );
}

// spec: no-games/turning-games-off-resigns-unfinished-games
#[tokio::test(flavor = "multi_thread")]
async fn turning_games_off_mid_game_resigns_it_first() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = lobby(&server).await;
    let a_chat = alice.client.open_dm(&bob.user()).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[bob.user()], 0, 0)
        .check("start");
    bob.wait_event("the invite", |e| {
        matches!(e, Event::GameChanged { .. } | Event::Message(_))
    })
    .await;
    let b_chat = bob.client.open_dm(&alice.user()).await.check("bob's dm");
    bob.wait_until("the game reaches bob", |c| {
        c.game_state(b_chat, game_id).ok().flatten().is_some()
    })
    .await;
    bob.client.join_game(b_chat, game_id).check("join");
    alice
        .wait_until("the game is active", |c| {
            c.game_state(a_chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
    bob.wait_until("bob sees it active", |c| {
        c.game_state(b_chat, game_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.active)
    })
    .await;

    assert_eq!(
        bob.client.unfinished_games().check("list"),
        vec![(b_chat, game_id)],
        "the confirmation lists the game",
    );
    bob.client.set_games_off(true).check("turn games off");
    alice
        .wait_until("bob resigned", |c| {
            c.game_state(a_chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.finished)
        })
        .await;
    assert_eq!(
        outcome(&alice, a_chat, game_id),
        Some(GameOutcome::Winner(alice.user())),
        "Alice wins the resigned game",
    );
    wait_games_off(&alice, &bob.user()).await;
    assert!(bob.client.unfinished_games().check("none").is_empty());
}

/// A second device of `identity`'s user, linked, started and in the lobby.
async fn linked(identity: &Device) -> Device {
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = identity
        .client
        .approve_link(&request)
        .await
        .check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    second
}

/// The hidden game group of `parent` on `device`, once it holds `users`.
async fn game_group_holding(device: &Device, parent: ChatId, users: &[UserId]) -> ChatId {
    let find = |c: &client::Client| {
        c.game_group_chats().ok().and_then(|chats| {
            chats
                .into_iter()
                .find(|chat| c.game_group_parent(*chat).ok().flatten() == Some(parent))
        })
    };
    device
        .wait_until("the chat's hidden game group holds everyone", |c| {
            find(c).is_some_and(|chat| {
                c.group_members(chat)
                    .is_ok_and(|members| users.iter().all(|u| members.iter().any(|m| m.user == *u)))
            })
        })
        .await;
    find(&device.client).expect("the hidden game group")
}

/// The named group `name` on `device`, once it joined it.
async fn named_chat(device: &Device, name: &str) -> ChatId {
    let find = |c: &client::Client| {
        c.chats().ok().and_then(|chats| {
            chats
                .into_iter()
                .find(
                    |chat| matches!(&chat.kind, ChatKind::Group { name: Some(n), .. } if n == name),
                )
                .map(|chat| chat.id)
        })
    };
    device
        .wait_until("the named group arrives", |c| find(c).is_some())
        .await;
    find(&device.client).expect("the named group")
}

// spec: no-games/the-chat-server-learns-nothing-new-from-the-switch
// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
// spec: no-games/admin-devices-do-not-add-opted-out-members-to-game-groups
// spec: no-games/an-opted-out-device-stays-silent-in-a-game-group
// spec: no-games/a-game-group-admin-cannot-turn-games-off
#[tokio::test(flavor = "multi_thread")]
async fn the_host_removes_an_opted_out_member_from_a_game_group() {
    let server = TestServer::start().await;
    let (mut admin, alice, bob) = lobby(&server).await;
    let tablet = linked(&bob).await;

    // An old visible game group keeps its admin from turning games off.
    let room = admin
        .client
        .create_game_group(Some("Room"))
        .await
        .check("create an old game group");
    admin
        .client
        .add_to_group(room, &alice.user())
        .await
        .check("add alice to Room");
    match admin.client.set_games_off(true) {
        Err(ClientError::GameGroupAdmin(groups)) => assert_eq!(groups, vec!["Room".to_owned()]),
        other => panic!("expected the admin refusal, got {other:?}"),
    }
    assert!(!admin.client.games_off().check("still on"));

    let weekend = admin
        .client
        .create_named_group(Some("Weekend"), &[bob.user()])
        .await
        .check("create Weekend");
    named_chat(&bob, "Weekend").await;
    admin
        .client
        .start_game(weekend, 2, 2, &[], 1, 0)
        .check("start a game in Weekend");
    let game_group = game_group_holding(&admin, weekend, &[bob.user()]).await;
    let bob_game_group = game_group_holding(&bob, named_chat(&bob, "Weekend").await, &[]).await;

    // The host is away while Bob turns games off.
    admin.client.stop();
    bob.client.set_games_off(true).check("turn games off");
    tablet
        .wait_until("the tablet adopts the setting", |c| {
            c.games_off().unwrap_or(false)
        })
        .await;
    assert!(
        matches!(
            bob.client.send_message_in(bob_game_group, "hi", &[], None),
            Err(ClientError::GamesOff)
        ),
        "nothing goes into a game group",
    );

    // The host comes back, sees the setting and removes Bob.
    let before = admin
        .client
        .history_in(game_group, 100)
        .check("history")
        .len();
    admin.restart().await;
    admin
        .wait_event("the local removal notice", |e| {
            matches!(e, Event::GamesOffRemoved { chat, user } if *chat == weekend && *user == bob.user())
        })
        .await;
    assert!(
        admin
            .client
            .group_members(game_group)
            .check("members")
            .iter()
            .all(|m| m.user != bob.user()),
        "the notice shows once the Remove has landed",
    );
    assert!(
        admin
            .client
            .group_members(weekend)
            .check("members")
            .iter()
            .any(|m| m.user == bob.user()),
        "Bob stays in Weekend",
    );
    admin
        .wait_until("the host's outbox is empty", |c| {
            c.has_unsent().is_ok_and(|unsent| !unsent)
        })
        .await;
    assert_eq!(
        admin
            .client
            .history_in(game_group, 100)
            .check("history")
            .len(),
        before,
        "the host sends no content about it",
    );
    assert!(
        matches!(
            admin.client.add_to_group(game_group, &bob.user()).await,
            Err(ClientError::UserGamesOff(_))
        ),
        "the host does not add Bob back",
    );
}

// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
#[test]
fn a_remove_that_did_not_land_is_due_again_after_the_retry_delay() {
    assert!(opt_out::removal_due(false, None), "never queued");
    assert!(
        !opt_out::removal_due(true, None),
        "one is queued or committing"
    );
    assert!(
        !opt_out::removal_due(false, Some(Duration::from_secs(1))),
        "just queued"
    );
    assert!(
        opt_out::removal_due(false, Some(opt_out::REMOVAL_RETRY)),
        "it did not land: queue it again, no restart needed",
    );
    assert!(!opt_out::removal_due(true, Some(opt_out::REMOVAL_RETRY)));
}

// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
#[tokio::test(flavor = "multi_thread")]
async fn two_co_admins_remove_an_opted_out_member_once() {
    let server = TestServer::start().await;
    let (admin, alice, bob) = lobby(&server).await;
    let weekend = admin
        .client
        .create_named_group(Some("Weekend"), &[alice.user(), bob.user()])
        .await
        .check("create Weekend");
    admin
        .client
        .set_group_admins(weekend, &[admin.user(), alice.user()])
        .await
        .check("alice is a co-admin");
    let alice_weekend = named_chat(&alice, "Weekend").await;
    alice
        .wait_until("alice administers Weekend", |c| {
            c.group_admins(alice_weekend)
                .is_ok_and(|admins| admins.len() == 2)
        })
        .await;
    admin
        .client
        .start_game(weekend, 2, 2, &[], 1, 0)
        .check("start a game in Weekend");
    let everyone = [admin.user(), alice.user(), bob.user()];
    let room = game_group_holding(&admin, weekend, &everyone).await;
    let alice_room = game_group_holding(&alice, alice_weekend, &everyone).await;

    bob.client.set_games_off(true).check("turn games off");
    for (device, chat) in [(&admin, room), (&alice, alice_room)] {
        device
            .wait_until("bob is gone from the game group", |c| {
                c.group_members(chat)
                    .is_ok_and(|members| members.iter().all(|m| m.user != bob.user()))
            })
            .await;
    }
    for device in [&admin, &alice] {
        device
            .wait_until("no Remove is still queued", |c| {
                c.has_unsent().is_ok_and(|unsent| !unsent)
            })
            .await;
    }
    let notices = |device: &Device| {
        device
            .events()
            .iter()
            .filter(|e| matches!(e, Event::GamesOffRemoved { .. }))
            .count()
    };
    assert_eq!(
        notices(&admin) + notices(&alice),
        1,
        "only the admin device whose Remove landed shows the notice",
    );
}

// spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
#[tokio::test(flavor = "multi_thread")]
async fn alice_removes_bob_from_their_dms_game_group() {
    let server = TestServer::start().await;
    let (_admin, alice, bob) = lobby(&server).await;
    let a_dm = alice.client.open_dm(&bob.user()).await.check("open dm");
    let b_dm = bob.client.open_dm(&alice.user()).await.check("bob's dm");
    alice
        .client
        .start_game(a_dm, 2, 2, &[bob.user()], 0, 0)
        .check("start");
    let game_group = game_group_holding(&alice, a_dm, &[bob.user()]).await;
    game_group_holding(&bob, b_dm, &[alice.user()]).await;

    bob.client.set_games_off(true).check("turn games off");
    alice
        .wait_until("bob is gone from the DM's game group", |c| {
            c.group_members(game_group)
                .is_ok_and(|members| members.iter().all(|m| m.user != bob.user()))
        })
        .await;
    assert!(
        alice
            .client
            .chats()
            .check("chats")
            .iter()
            .any(|chat| chat.id == a_dm && matches!(chat.kind, ChatKind::Dm { closed: false, .. })),
        "the DM stays open",
    );
}
