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
//
// KNOWN GAP (ignored, like 6.3): a `@peer` member cannot complete a cross-server
// join. The home forwards the Welcome to the peer, but bob@game's client then has
// to verify the home-side members' leaves (akhil@chat) against their pinned
// identity keys — and his server (`game`) has never vouched them. Vouching is
// one-directional today: the ONLY `identities::vouch` call (keys/mod.rs) fires
// when a server fetches a `@peer` user's KeyPackage, pinning the *fetched* user
// for the *fetcher* (home learns bob@game). The reverse — the home's members
// vouched to the peer — never happens, and `GetIdentityKeys` does not relay
// cross-server, so bob cannot resolve akhil@chat and refuses the Welcome (his
// client loops on re-add). Unblocking this is an owner design decision (relay
// GetIdentityKeys + vouch, or vouch home members on forward, or carry them in the
// forwarded frame). The remaining 6.1 scenarios (cross-server DM ordering,
// remote-member send, compromised-peer containment) all depend on this and are
// blocked behind it. See side-session notes.
#[ignore = "blocked by the reverse-direction identity vouch gap; owner design decision"]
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
