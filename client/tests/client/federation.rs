//! server-federation: two servers joined by a real Federation link, driven
//! through the client harness end to end (task 6.1). The home `chat` dials the
//! peer `game`'s relay with mutual TLS; both pin the other's SPKI.

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::{ChatId, ChatKind, Event, MessageBody, MessageId, SendStatus, UserId};

// spec: server-federation/one-bidirectional-link-reusing-existing-relays
#[tokio::test]
async fn two_servers_establish_a_federation_link() {
    let (home, peer) = TestServer::start_federated_pair().await;
    // The pair builder already waited for the link; assert both sides see it.
    assert!(
        home.state.federation_links.is_linked("game"),
        "the home has a link to the peer"
    );
    assert!(
        peer.state.federation_links.is_linked("chat"),
        "the peer has a link to the home"
    );
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
// spec: server-federation/one-home-server-owns-each-shared-group-f1
#[tokio::test(flavor = "multi_thread")]
async fn the_home_admin_adds_a_peer_user_over_the_link_and_pins_its_identity() {
    let (home, peer) = TestServer::start_federated_pair().await;

    // bob@game is a real user on the peer, with key packages uploaded there.
    let peer_admin = device::admin_with_group_on(&peer, "game").await;
    let bob = device::member_of_group_on(&peer_admin, "bob", "game").await;
    let bob_user = UserId::new("bob", "game");

    // The home's admin creates a named group and adds bob@game to it. The add
    // drives the cross-server JOIN: the home relays a KeyPackage fetch to the
    // peer over the link, the peer returns bob's key package and vouches his
    // identity, and the admin's client pins it on first sight (TOFU).
    let home_admin = device::admin_with_group(&home).await;
    let chat = home_admin
        .client
        .create_named_group(Some("Cross"), &[])
        .await
        .check("create the group");
    home_admin
        .client
        .add_to_group(chat, &bob_user)
        .await
        .check("add bob@game over the link");

    // The admin's group now lists bob@game's device next to its own.
    let mut wanted = vec![member(&home_admin), member(&bob)];
    wanted.sort();
    home_admin
        .wait_until("bob@game in the group", |c| {
            c.group_members(chat).is_ok_and(|m| m == wanted)
        })
        .await;

    // The home pinned bob@game's vouched identity key (server-side TOFU, D5).
    let vouched: i64 = home
        .query(|db| {
            db.query_row(
                "SELECT count(*) FROM federation_identities
                 WHERE username = 'bob' AND server_id = 'game'",
                [],
                |row| row.get(0),
            )
        })
        .await;
    assert_eq!(vouched, 1, "the home pinned bob@game's vouched identity");
}

// spec: server-federation/a-forwarder-relays-its-own-users-traffic-to-the-home
// spec: server-federation/cross-server-identity-vouching-with-tofu
//
// The full cross-server JOIN end to end: the symmetric identity relay (A) + its
// exposure gate let bob@game's server fetch + TOFU-pin akhil@chat over the link,
// the home forwards the Welcome, and bob's client accepts it — the home server
// (chat) is the group's authenticated external sender, which bob now trusts
// through the pinned admin instead of requiring its own server (owner decision
// 2026-12-14; see check_welcome).
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_user_joins_a_shared_group_over_the_link() {
    let (home, peer) = TestServer::start_federated_pair().await;
    let peer_admin = device::admin_with_group_on(&peer, "game").await;
    let bob = device::member_of_group_on(&peer_admin, "bob", "game").await;
    let bob_user = UserId::new("bob", "game");

    let home_admin = device::admin_with_group(&home).await;
    let chat = home_admin
        .client
        .create_named_group(Some("Cross"), &[])
        .await
        .check("create the group");
    home_admin
        .client
        .add_to_group(chat, &bob_user)
        .await
        .check("add bob@game over the link");

    // The home forwards the Welcome to the peer (D12), which delivers it to
    // bob@game; his client joins and sees the shared group.
    bob.wait_until("bob sees the shared group", |c| {
        c.chats().is_ok_and(|chats| {
            chats
                .iter()
                .any(|ch| matches!(ch.kind, ChatKind::Group { .. }))
        })
    })
    .await;
}

// spec: server-federation/a-forwarder-relays-its-own-users-traffic-to-the-home
// spec: server-federation/one-home-server-owns-each-shared-group-f1
//
// A remote (`@peer`) member's message crosses the link both ways: bob@game sends
// into the shared group the home hosts, the forwarder relays it to the home (it
// records the group's home on receiving the Welcome, then routes the send as a
// ForwardToHome), the home orders it (D3) and the admin receives it; the home
// fans the ordered copy back across the link, which resolves bob's send and
// reaches bob the other way (D12).
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_members_message_crosses_the_link_both_ways() {
    let (home, peer) = TestServer::start_federated_pair().await;
    let peer_admin = device::admin_with_group_on(&peer, "game").await;
    let mut bob = device::member_of_group_on(&peer_admin, "bob", "game").await;
    let bob_user = UserId::new("bob", "game");

    let mut home_admin = device::admin_with_group(&home).await;
    let chat = home_admin
        .client
        .create_named_group(Some("Cross"), &[])
        .await
        .check("create the group");
    home_admin
        .client
        .add_to_group(chat, &bob_user)
        .await
        .check("add bob@game over the link");

    let bob_chat = wait_shared_group(&bob).await;

    // bob@game (a remote member) sends into the shared group; the home orders the
    // forwarded send and the admin on the home receives it.
    let from_bob = bob
        .client
        .send_message_in(bob_chat, "hi from bob@game", &[], None)
        .check("bob sends into the shared group");
    wait_accepted(&mut bob, from_bob).await;
    wait_text(&mut home_admin, "hi from bob@game").await;

    // the admin replies; the home fans it out across the link back to bob.
    let from_admin = home_admin
        .client
        .send_message_in(chat, "hi from akhil@chat", &[], None)
        .check("admin replies in the shared group");
    wait_accepted(&mut home_admin, from_admin).await;
    wait_text(&mut bob, "hi from akhil@chat").await;
}

// spec: server-federation/a-forwarder-relays-its-own-users-traffic-to-the-home
// spec: direct-messages/dm-members
//
// A cross-server DM both ways: akhil@chat opens a DM with bob@game. The home is
// the initiator's server (chat, D3); it drives the cross-server JOIN to fetch
// and vouch bob's key package and forwards the DM Welcome to the peer, which
// delivers it to bob. His client joins the DM, verifying its leaves against the
// home's external sender rather than his own server (owner decision 2026-12-14;
// see check_dm_welcome). Messages then cross the link both ways via the same
// home-ordered forward path as a named group.
//
// IGNORED (gap): the client-side DM-welcome check now admits a cross-server DM
// (check_dm_welcome), but the server still refuses one at creation —
// `dms::create` returns `not_found` for a peer whose `server_id` is not this
// server's (server/src/dms/mod.rs). Opening a cross-server DM needs the home to
// resolve+vouch the peer's key package over the link, add its @peer leaf,
// forward the DM Welcome and record the federation member — the same JOIN
// machinery named groups use, applied to the DM-open path. Pending the owner's
// go-ahead on that server-side scope (D3 homes a DM at its initiator's server).
#[ignore = "cross-server DM creation gate not yet lifted on the server (see doc)"]
#[tokio::test(flavor = "multi_thread")]
async fn a_cross_server_dm_carries_messages_both_ways() {
    let (home, peer) = TestServer::start_federated_pair().await;
    let peer_admin = device::admin_with_group_on(&peer, "game").await;
    let mut bob = device::member_of_group_on(&peer_admin, "bob", "game").await;
    let bob_user = UserId::new("bob", "game");

    let mut akhil = device::admin_with_group(&home).await;
    let dm = akhil
        .client
        .open_dm(&bob_user)
        .await
        .check("open a DM with bob@game");

    let bob_dm = wait_dm(&bob).await;

    // bob@game (the remote side) sends first; the home orders the forwarded send
    // and akhil@chat receives it.
    let from_bob = bob
        .client
        .send_message_in(bob_dm, "hi akhil", &[], None)
        .check("bob sends in the DM");
    wait_accepted(&mut bob, from_bob).await;
    wait_text(&mut akhil, "hi akhil").await;

    // akhil replies; the home fans it back across the link to bob.
    let from_akhil = akhil
        .client
        .send_message_in(dm, "hi bob", &[], None)
        .check("akhil replies in the DM");
    wait_accepted(&mut akhil, from_akhil).await;
    wait_text(&mut bob, "hi bob").await;
}

/// Waits until `device` sees a DM and returns its chat id.
async fn wait_dm(device: &Device) -> ChatId {
    device
        .wait_until("the DM", |c| {
            c.chats().is_ok_and(|chats| {
                chats
                    .iter()
                    .any(|ch| matches!(ch.kind, ChatKind::Dm { .. }))
            })
        })
        .await;
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| matches!(c.kind, ChatKind::Dm { .. }))
        .check("the DM")
        .id
}

/// Waits until `device` sees a shared named group and returns its chat id.
async fn wait_shared_group(device: &Device) -> ChatId {
    device
        .wait_until("the shared group", |c| {
            c.chats().is_ok_and(|chats| {
                chats
                    .iter()
                    .any(|ch| matches!(ch.kind, ChatKind::Group { .. }))
            })
        })
        .await;
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| matches!(c.kind, ChatKind::Group { .. }))
        .check("the shared group")
        .id
}

async fn wait_accepted(device: &mut Device, id: MessageId) {
    device
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

async fn wait_text(device: &mut Device, text: &str) {
    let wanted = MessageBody::Text(text.to_owned());
    device
        .wait_event(
            &format!("the message {text:?}"),
            |e| matches!(e, Event::Message(m) if m.body == wanted),
        )
        .await;
}
