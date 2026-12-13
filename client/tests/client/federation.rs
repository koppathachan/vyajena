//! server-federation: two servers joined by a real Federation link, driven
//! through the client harness end to end (task 6.1). The home `chat` dials the
//! peer `game`'s relay with mutual TLS; both pin the other's SPKI.

use crate::support::Check;
use crate::support::device::{self, member};
use crate::support::server::TestServer;
use client::{ChatKind, UserId};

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
// KNOWN GAP (ignored, like 6.3). The symmetric identity relay (A) + its exposure
// gate are in place and verified: bob@game's server fetches + TOFU-pins akhil@chat
// over the link, and the Welcome is forwarded and delivered to bob as a Welcome.
// bob's client DOES process it — and refuses it with "the server is not an external
// sender": a shared group's MLS external sender is the HOME server's key (chat),
// but a @peer member verifies the external sender against its OWN server's key
// (game), so bob rejects the group. Completing the join needs a cross-server
// server-trust decision (how a @peer member trusts the home server's external-sender
// key) — surfaced to the owner. The remaining 6.1 scenarios depend on this.
#[ignore = "A done; cross-server JOIN blocked on how a @peer member trusts the home server's external sender — owner decision"]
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
