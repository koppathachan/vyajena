//! no-games: each game has its own switch (change `vyrds-games`), end to end
//! against the real server: the settings travel in the lobby `Profile`, a
//! user's other devices adopt them, Pipopipette alone off declines its invites
//! and keeps the user in the hidden game groups.

use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::games::GameOutcome;
use client::{ChatId, ChatKind, ClientError, Event, GameSettings, GameSwitch, UserId};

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

async fn wait_settings(device: &Device, who: &UserId, expected: GameSettings) {
    device
        .wait_until("the game settings arrive", |c| {
            c.user_game_settings(who).ok() == Some(expected)
        })
        .await;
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

const VYRDS_ON: GameSettings = GameSettings {
    games_off: false,
    pipopipette_off: false,
    vyrds_on: true,
};

const VYRDS_ONLY: GameSettings = GameSettings {
    games_off: false,
    pipopipette_off: true,
    vyrds_on: true,
};

// spec: message-content/per-game-settings-travel-in-the-profile
#[tokio::test(flavor = "multi_thread")]
async fn a_setting_reaches_every_member_and_the_users_other_devices() {
    let server = TestServer::start().await;
    let (_admin, alice, bob) = lobby(&server).await;
    let tablet = linked(&bob).await;

    bob.client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("bob turns Vyrds on");
    wait_settings(&alice, &bob.user(), VYRDS_ON).await;
    tablet
        .wait_until("bob's tablet adopts Vyrds as on", |c| {
            c.plays(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
    assert!(
        !alice.client.plays(GameSwitch::Vyrds).check("alice"),
        "recorded for Bob only",
    );
    assert!(
        alice
            .client
            .user_plays(&bob.user(), GameSwitch::Pipopipette)
            .check("bob's Pipopipette"),
    );

    // A later profile edit, from the device that did not set the switch,
    // still carries the setting.
    tablet
        .client
        .set_profile(Some("Bobby"), None)
        .check("the tablet changes the name");
    alice
        .wait_until("the new name arrives", |c| {
            c.profile(&bob.user())
                .is_ok_and(|p| p.display_name.as_deref() == Some("Bobby"))
        })
        .await;
    assert_eq!(
        alice.client.user_game_settings(&bob.user()).check("kept"),
        VYRDS_ON,
    );

    // A device linked later learns the setting with the profiles it is given.
    let alice_tablet = linked(&alice).await;
    wait_settings(&alice_tablet, &bob.user(), VYRDS_ON).await;
}

// spec: no-games/a-user-can-turn-games-off
// spec: no-games/each-game-has-its-own-switch
#[tokio::test(flavor = "multi_thread")]
async fn games_off_is_true_only_while_every_game_is_off() {
    let server = TestServer::start().await;
    let (_admin, alice, bob) = lobby(&server).await;
    assert_eq!(
        bob.client.game_settings().check("never touched"),
        GameSettings::default(),
    );

    bob.client
        .set_game_on(GameSwitch::Pipopipette, false)
        .check("bob turns his last game off");
    let all_off = GameSettings {
        games_off: true,
        pipopipette_off: true,
        vyrds_on: false,
    };
    assert_eq!(bob.client.game_settings().check("own"), all_off);
    wait_settings(&alice, &bob.user(), all_off).await;
    assert!(alice.client.user_games_off(&bob.user()).check("games off"));

    bob.client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("bob turns Vyrds on");
    wait_settings(&alice, &bob.user(), VYRDS_ONLY).await;
    assert!(
        !alice.client.user_games_off(&bob.user()).check("games on"),
        "any game on clears games_off",
    );
    assert!(
        !alice
            .client
            .user_plays(&bob.user(), GameSwitch::Pipopipette)
            .check("Pipopipette"),
        "turning Vyrds on does not turn Pipopipette on",
    );

    bob.client
        .set_games_off(true)
        .check("the single switch of an older screen");
    wait_settings(&alice, &bob.user(), all_off).await;
}

// spec: no-games/each-game-has-its-own-switch
// spec: hidden-game-groups/the-games-switch-is-the-only-consent
#[tokio::test(flavor = "multi_thread")]
async fn pipopipette_alone_off_declines_its_invites_and_stays_in_game_groups() {
    let server = TestServer::start().await;
    let (admin, _alice, bob) = lobby(&server).await;
    let weekend = admin
        .client
        .create_named_group(Some("Weekend"), &[bob.user()])
        .await
        .check("create Weekend");
    let bob_weekend = named_chat(&bob, "Weekend").await;
    admin
        .client
        .start_game(weekend, 2, 2, &[], 1, 0)
        .check("a game with an open seat");
    let game_group = game_group_holding(&admin, weekend, &[bob.user()]).await;
    game_group_holding(&bob, bob_weekend, &[]).await;

    bob.client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("Vyrds on");
    bob.client
        .set_game_on(GameSwitch::Pipopipette, false)
        .check("Pipopipette off");
    assert_eq!(bob.client.game_settings().check("own"), VYRDS_ONLY);
    wait_settings(&admin, &bob.user(), VYRDS_ONLY).await;
    assert!(
        matches!(
            bob.client.start_game(bob_weekend, 2, 2, &[], 1, 0),
            Err(ClientError::GamesOff)
        ),
        "no Pipopipette game from a user who turned it off",
    );

    // The admin's device names Bob anyway, as an older app would.
    let invite = admin
        .client
        .start_game(weekend, 2, 2, &[bob.user()], 0, 0)
        .check("invite bob");
    admin
        .wait_until("bob's device declined", |c| {
            c.game_state(weekend, invite)
                .ok()
                .flatten()
                .is_some_and(|v| v.finished)
        })
        .await;
    assert_eq!(
        admin
            .client
            .game_state(weekend, invite)
            .check("the game")
            .and_then(|v| v.outcome),
        Some(GameOutcome::NoContest),
        "a declined invite cancels the game",
    );
    bob.wait_until("bob's outbox is empty", |c| {
        c.has_unsent().is_ok_and(|unsent| !unsent)
    })
    .await;
    admin
        .wait_until("the admin's outbox is empty", |c| {
            c.has_unsent().is_ok_and(|unsent| !unsent)
        })
        .await;
    assert!(
        admin
            .client
            .group_members(game_group)
            .check("members")
            .iter()
            .any(|m| m.user == bob.user()),
        "Vyrds keeps Bob in the hidden game group",
    );
    let chats = bob.client.chats().check("bob's chats");
    let weekend_row = chats
        .iter()
        .find(|chat| chat.id == bob_weekend)
        .expect("Weekend");
    assert_eq!(weekend_row.unread, 0, "a Pipopipette invite is not unread");
}
