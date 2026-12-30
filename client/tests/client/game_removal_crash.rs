//! hidden-game-groups: Removal from a game group never decides a game. End to
//! end against the real server: a core that stops between merging the commit
//! that removes a player and recording the removal still ends the game as void
//! once it is back.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::games::GameOutcome;
use client::{ChatId, ChatKind, Client};

type GameId = [u8; 16];

/// The admin, Alice and Bob in a named group, with Bob in a game against the
/// admin that all three phones hold.
struct Playing {
    server: TestServer,
    admin: Device,
    alice: Device,
    bob: Device,
    game: GameId,
}

fn named(client: &Client) -> Option<ChatId> {
    client
        .chats()
        .ok()?
        .into_iter()
        .find(|chat| matches!(chat.kind, ChatKind::Group { .. }))
        .map(|chat| chat.id)
}

fn active(client: &Client, game: GameId) -> bool {
    named(client)
        .and_then(|chat| client.game_state(chat, game).ok().flatten())
        .is_some_and(|view| view.active)
}

fn outcome(client: &Client, game: GameId) -> Option<GameOutcome> {
    client.game_state(named(client)?, game).ok()??.outcome
}

async fn playing() -> Playing {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    let weekend = admin
        .client
        .create_named_group(Some("Weekend"), &[alice.user(), bob.user()])
        .await
        .check("create Weekend");
    let game = admin
        .client
        .start_game(weekend, 2, 2, &[bob.user()], 0, 0)
        .check("start a game");
    bob.wait_until("bob holds the game", |c| {
        named(c).is_some_and(|chat| c.game_state(chat, game).ok().flatten().is_some())
    })
    .await;
    let bobs = named(&bob.client).check("bob's Weekend");
    bob.client.join_game(bobs, game).check("bob joins");
    for d in [&admin, &alice] {
        d.wait_until("the game is active", |c| active(c, game))
            .await;
    }
    Playing {
        server,
        admin,
        alice,
        bob,
        game,
    }
}

fn change_database(device: &Device, sql: &str) {
    let db = rusqlite::Connection::open(device.data_dir().join(client::DATABASE_FILE))
        .check("open database");
    db.busy_timeout(Duration::from_secs(30))
        .check("busy timeout");
    db.execute_batch(sql).check("change the database");
}

/// Every try to record a removal on `device` fails.
fn block_removals(device: &Device) {
    change_database(
        device,
        "CREATE TRIGGER no_removals BEFORE INSERT ON game_removals
         BEGIN SELECT RAISE(ABORT, 'stopped here'); END;",
    );
}

/// Whether `client` still sees Bob in the hidden game group.
fn bob_plays(client: &Client) -> bool {
    client.game_group_chats().is_ok_and(|chats| {
        chats.into_iter().any(|chat| {
            client
                .group_members(chat)
                .is_ok_and(|members| members.iter().any(|m| m.user == device::user("bob")))
        })
    })
}

/// Stops `device` once the removal reached it and could not be recorded: its
/// link dropped, or it merged the commit all the same. Then it starts again and
/// can record.
async fn crash_at_the_removal(server: &TestServer, device: &mut Device, game: GameId) {
    let id = device.device_id();
    tokio::select! {
        () = server.wait_disconnected(&id) => {}
        () = device.wait_until("Bob left the game group", |c| !bob_plays(c)) => {}
    }
    device.client.stop();
    server.wait_disconnected(&id).await;
    assert_ne!(
        outcome(&device.client, game),
        Some(GameOutcome::Void),
        "the removal was not recorded yet"
    );
    change_database(device, "DROP TRIGGER no_removals;");
    server.relay.restore();
    device.restart().await;
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[tokio::test(flavor = "multi_thread")]
async fn a_game_ends_void_after_a_crash_on_the_removing_phone() {
    let mut p = playing().await;
    block_removals(&p.admin);
    p.server.relay.refuse_new();
    let chat = named(&p.admin.client).check("Weekend");
    p.admin
        .client
        .remove_from_group(chat, &p.bob.user())
        .await
        .check("remove Bob");

    crash_at_the_removal(&p.server, &mut p.admin, p.game).await;

    p.admin
        .wait_until("the game is void", |c| {
            outcome(c, p.game) == Some(GameOutcome::Void)
        })
        .await;
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
#[tokio::test(flavor = "multi_thread")]
async fn a_game_ends_void_after_a_crash_on_another_members_phone() {
    let mut p = playing().await;
    block_removals(&p.alice);
    p.server.relay.refuse_new();
    let chat = named(&p.admin.client).check("Weekend");
    p.admin
        .client
        .remove_from_group(chat, &p.bob.user())
        .await
        .check("remove Bob");

    crash_at_the_removal(&p.server, &mut p.alice, p.game).await;

    p.alice
        .wait_until("the game is void", |c| {
            outcome(c, p.game) == Some(GameOutcome::Void)
        })
        .await;
}
