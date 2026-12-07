//! native-clients: bots exchange text in the lobby, named groups and DMs.

use bot::DEFAULT_TIMEOUT;
use client::{ChatId, ChatKind};

use crate::support::Check;
use crate::support::device::{self, Bot, member};
use crate::support::server::TestServer;

/// The admin, Alice and Bob, all in the lobby and seeing each other.
async fn chat(server: &TestServer) -> (Bot, Bot, Bot) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    admin.wait_members(&everyone).await;
    alice.wait_members(&everyone).await;
    bob.wait_members(&everyone).await;
    (admin, alice, bob)
}

// spec: native-clients/bots-exchange-text-in-the-lobby-named-groups-and-dms
#[tokio::test(flavor = "multi_thread")]
async fn lobby_round_trip() {
    let server = TestServer::start().await;
    let (admin, _alice, mut bob) = chat(&server).await;

    admin
        .driver
        .send(ChatId::MAIN, "hello bob")
        .check("send lobby");
    let got = bob
        .driver
        .wait_message("hello bob", DEFAULT_TIMEOUT)
        .await
        .check("bob receives");
    assert_eq!(got.chat, ChatId::MAIN);
    assert!(!got.own_user);
    bob.driver.expect("hello bob").check("expect matches");
}

// spec: native-clients/bots-exchange-text-in-the-lobby-named-groups-and-dms
#[tokio::test(flavor = "multi_thread")]
async fn named_group_send() {
    let server = TestServer::start().await;
    let (admin, mut alice, _bob) = chat(&server).await;

    let chat = admin
        .driver
        .create_named_group(Some("friends"), &[device::user("alice")])
        .await
        .check("create named group");
    admin.driver.send(chat, "friends only").check("send group");
    let got = alice
        .driver
        .wait_message("friends only", DEFAULT_TIMEOUT)
        .await
        .check("alice receives");
    assert_ne!(got.chat, ChatId::MAIN, "it is not the lobby");
}

// spec: native-clients/bots-exchange-text-in-the-lobby-named-groups-and-dms
#[tokio::test(flavor = "multi_thread")]
async fn dm_round_trip() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = chat(&server).await;

    let dm = alice
        .driver
        .open_dm(&device::user("bob"))
        .await
        .check("open dm");
    assert!(!dm.is_main());
    alice.driver.send(dm, "psst, just you").check("send dm");

    let got = bob
        .driver
        .wait_message("psst, just you", DEFAULT_TIMEOUT)
        .await
        .check("bob receives dm");
    assert!(!got.chat.is_main(), "it arrived in a DM, not the lobby");

    // Bob's chat list now has a DM with Alice.
    bob.wait_until("a DM with alice", |d| {
        d.chats().map(|cs| {
            cs.iter().any(|c| matches!(&c.kind, ChatKind::Dm { peer, .. } if *peer == device::user("alice")))
        }).unwrap_or(false)
    })
    .await;
}
