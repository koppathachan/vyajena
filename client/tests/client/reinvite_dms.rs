//! reinvite-user with DMs, end to end against the real server (change
//! `evict-revoked-leaves`): a present user who is in a DM is re-invited and
//! re-keyed. Their old device's leaf, signed under the old identity key, would
//! make the new device refuse every DM Welcome; the server has it removed first,
//! so the new device joins the DM and both sides talk again with no one tapping
//! anything. Found in production on 2026-11-30 (a re-keyed user could not send
//! in their DMs).

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{Chat, ChatId, ChatKind, Event, Message, MessageBody, MessageId, SendStatus};

async fn wait_text(device: &mut Device, text: &str) -> Message {
    let wanted = MessageBody::Text(text.to_owned());
    match device
        .wait_event(
            &format!("the message {text:?}"),
            |e| matches!(e, Event::Message(m) if m.body == wanted),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

async fn wait_accepted(device: &mut Device, id: MessageId) {
    device
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

fn dm_with(device: &Device, peer: &str) -> Option<Chat> {
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| matches!(&c.kind, ChatKind::Dm { peer: p, .. } if *p == user(peer)))
}

/// The admin, Alice and Bob in the lobby, and an Alice–Bob DM they both use.
async fn dm_world(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    let chat = alice.client.open_dm(&user("bob")).await.check("open DM");
    let id = alice
        .client
        .send_message_in(chat, "before the re-invite", &[], None)
        .check("send");
    wait_accepted(&mut alice, id).await;
    wait_text(&mut bob, "before the re-invite").await;
    (admin, alice, bob)
}

/// The admin re-invites present Bob, accepts his new identity key and re-adds
/// his new phone to the lobby. Returns the new phone, joined.
async fn re_invite_bob(admin: &mut Device) -> Device {
    admin.clock.advance(Duration::from_secs(60));
    let mut new_bob = device::invited(admin, "bob").await;
    let _ = admin.client.add_user(&user("bob")).await;
    admin
        .wait_event(
            "the admin's key-change warning",
            |e| matches!(e, Event::IdentityKeyChanged { user: u } if *u == user("bob")),
        )
        .await;
    assert!(
        admin
            .client
            .accept_identity_key(&user("bob"))
            .check("accept")
    );
    admin
        .client
        .add_user(&user("bob"))
        .await
        .check("add new bob");
    new_bob
        .wait_event("joined the lobby", |e| matches!(e, Event::JoinedGroup))
        .await;
    new_bob
}

/// Waits until `device` holds a DM with `peer` that `peer`'s devices are in.
async fn wait_dm_ready(device: &Device, peer: &str) -> ChatId {
    let wanted = user(peer);
    device
        .wait_until("the DM with its peer in it", |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    matches!(&chat.kind, ChatKind::Dm { peer, waiting: false, closed: false }
                        if *peer == wanted)
                })
            })
        })
        .await;
    dm_with(device, peer).check("the DM").id
}

/// Both directions work in the Alice–Bob DM.
async fn they_talk(alice: &mut Device, bob: &mut Device) {
    let bobs_dm = wait_dm_ready(bob, "alice").await;
    let id = bob
        .client
        .send_message_in(bobs_dm, "bob after the re-invite", &[], None)
        .check("bob sends");
    wait_accepted(bob, id).await;
    wait_text(alice, "bob after the re-invite").await;
    let alices_dm = dm_with(alice, "bob").check("alice's DM").id;
    let id = alice
        .client
        .send_message_in(alices_dm, "alice after the re-invite", &[], None)
        .check("alice sends");
    wait_accepted(alice, id).await;
    assert_eq!(
        wait_text(bob, "alice after the re-invite").await.chat,
        bobs_dm
    );
}

// The production failure: Bob is re-invited while he has a DM with Alice. His
// new phone must join that DM and both must be able to send. Before the change
// the new phone refused the DM Welcome ("a certificate for bob@chat does not
// verify against the pinned identity key") because Bob's old revoked leaf was
// still in the DM, and it stayed out for good.
//
// spec: group-membership/revoked-devices-leave-every-group
// spec: direct-messages/dm-members-kept-complete
#[tokio::test(flavor = "multi_thread")]
async fn a_re_invited_user_rejoins_the_dm_they_were_in() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, old_bob) = dm_world(&server).await;
    let old_member = member(&old_bob);
    drop(old_bob);

    let mut new_bob = re_invite_bob(&mut admin).await;

    they_talk(&mut alice, &mut new_bob).await;
    // The old leaf left the lobby too, and no Welcome was refused on the way.
    admin
        .wait_members(&[member(&admin), member(&alice), member(&new_bob)])
        .await;
    assert!(!admin.members().contains(&old_member));
    assert!(
        !new_bob
            .events()
            .iter()
            .any(|e| matches!(e, Event::CommitRefused { .. })),
        "the new phone refused nothing: {:?}",
        new_bob.events()
    );
}

// Alice's phone is off for the whole re-invite. When it comes back it commits
// the server's Remove of Bob's old leaf first and adds his new phone after, so
// the DM heals without anyone doing anything.
//
// spec: group-membership/revoked-devices-leave-every-group
// spec: direct-messages/dm-members-kept-complete
#[tokio::test(flavor = "multi_thread")]
async fn a_dm_peer_offline_during_the_re_invite_heals_the_dm_when_it_returns() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, old_bob) = dm_world(&server).await;
    drop(old_bob);
    alice.client.stop();

    let mut new_bob = re_invite_bob(&mut admin).await;
    // Nobody is there to add Bob's new phone to the DM yet.
    assert!(
        dm_with(&new_bob, "alice")
            .is_none_or(|chat| matches!(chat.kind, ChatKind::Dm { waiting: true, .. }))
    );

    alice.client.start().await.check("start alice");
    they_talk(&mut alice, &mut new_bob).await;
}
