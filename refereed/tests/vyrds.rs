//! The referee's side of the Vyrds device keys end to end: the chat server and
//! the game server in-process and linked, two players in a DM whose hidden
//! game group holds the game server's referee, and `refereed`'s sweeps with
//! game push switched off.

mod support;

use std::sync::Arc;
use std::time::Duration;

use client::{Client, GameSwitch, PushPlatform, PushToken};
use parking_lot::Mutex;
use push::{Notifier, Payload, SendResult, Target};
use referee::Store;
use refereed::game_push::{GamePush, GamePushConfig};

use support::Check;
use support::device::{self, Device, PUSH_APP_ID};
use support::server::TestServer;

/// Stands in for `vyajena-notify`: counts what it was asked to send.
#[derive(Default)]
struct Recorder {
    sent: Mutex<usize>,
}

#[tonic::async_trait]
impl Notifier for Recorder {
    async fn send(&self, _target: Target, _payload: Payload) -> SendResult {
        *self.sent.lock() += 1;
        SendResult::Sent
    }
}

fn apns(token: &str) -> PushToken {
    PushToken {
        platform: PushPlatform::Apns,
        token: token.to_owned(),
    }
}

/// Polls `f` until it holds, or panics naming `what`.
async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while !f() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const AKIRA_TOKEN: &str = "aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01";
const BOB_TOKEN: &str = "bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02";

// spec: vyrds-games/a-device-announces-its-vyrds-key
// spec: game-referee/referee-sends-only-its-push-key-announcement
#[tokio::test(flavor = "multi_thread")]
async fn with_game_push_off_a_vyrds_game_gets_the_hello_and_the_referee_keeps_the_keys() {
    support::init_logging();
    let referee = Device::new().await;
    let identity = support::referee::identity_public(&referee.keys);
    let (chat, game) =
        TestServer::start_game_pair_playing(&identity, &["pipopipette", "vyrds"]).await;
    support::referee::register(&referee.client, &game, &support::referee::referee_user()).await;

    let akira = device::admin_with_group(&chat).await;
    let bob = device::member_of_group(&akira, "bob").await;
    for d in [&akira, &bob] {
        d.wait_until("the chat server lists Vyrds", |c: &Client| {
            c.offered_referee().ok().flatten() == Some(support::referee::referee_user())
                && c.game_offered(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
    }
    for (d, token) in [(&akira, AKIRA_TOKEN), (&bob, BOB_TOKEN)] {
        d.client
            .set_push_token(Some(apns(token)))
            .await
            .check("a push token");
        d.client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");

    let notifier = Arc::new(Recorder::default());
    let store_dir = support::temp_dir();
    let store = Store::open(&store_dir.path().join("referee.sqlite")).check("referee store");
    let mut push = GamePush::new(
        GamePushConfig {
            enabled: false,
            app_ids: vec![PUSH_APP_ID.to_owned()],
        },
        notifier.clone(),
    );

    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    referee
        .wait_until("the referee joins the game group", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| !chats.is_empty())
        })
        .await;
    let referee_chat = referee.client.game_group_chats().check("game groups")[0];
    let group_id = referee.client.chat_group_id(referee_chat).check("group id");
    referee
        .wait_until("the referee sees the Vyrds game", |c: &Client| {
            c.vyrds_games(referee_chat).is_ok_and(|g| !g.is_empty())
        })
        .await;

    push.sweep(&referee.client, &store, referee.client.now())
        .await
        .check("the sweep that says hello");
    for (d, dm) in [(&akira, akira_dm), (&bob, bob_dm)] {
        d.wait_until("the referee's hello", |c: &Client| {
            c.vyrds_referee_ready(dm).unwrap_or(false)
        })
        .await;
    }
    bob.wait_until("the invite reaches bob", |c: &Client| {
        c.vyrds_game(bob_dm, game_id)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    bob.client.join_vyrds_game(bob_dm, game_id).check("join");

    until("both keys and both registrations reach the referee", || {
        referee.client.vyrds_key_inbox(10).check("keys").len() == 2
            && referee.client.referee_inbox(10).check("inbox").len() == 2
    })
    .await;
    let now = referee.client.now();
    push.sweep(&referee.client, &store, now)
        .await
        .check("the push sweep");
    refereed::vyrds::sweep(&referee.client, &store, now).check("the Vyrds sweep");

    let keys = store.vyrds_device_keys_in(&group_id).check("device keys");
    let mut expected = vec![
        (akira.user().to_string(), akira.device_id().to_vec()),
        (bob.user().to_string(), bob.device_id().to_vec()),
    ];
    expected.sort();
    assert_eq!(
        keys.iter()
            .map(|key| (key.user.clone(), key.device.clone()))
            .collect::<Vec<_>>(),
        expected
    );
    assert!(keys.iter().all(|key| key.public_key.len() == 32));
    assert_ne!(keys[0].public_key, keys[1].public_key);
    assert!(
        referee.client.vyrds_key_inbox(10).check("keys").is_empty(),
        "the stored keys left the inbox"
    );

    assert!(
        referee.client.referee_inbox(10).check("inbox").is_empty(),
        "the registrations were read"
    );
    assert!(
        store
            .registrations_in(&group_id)
            .check("registrations")
            .is_empty(),
        "game push is off: no registration is stored"
    );
    assert_eq!(*notifier.sent.lock(), 0, "game push is off: no push");
    drop((chat, game));
}
