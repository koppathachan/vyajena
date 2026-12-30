//! Admin roles end to end against the real server (change `co-admins`): a
//! group admin shares their group's admin set, a co-admin runs the group, and
//! the owner promotes a server-admin who creates a group the owner is not in.
//!
//! Cast: the owner (`akira`), Alice, Bob and Carol, all in the lobby.

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{Chat, ChatId, ChatKind, ClientError, Event, MessageBody, UserId};

async fn lobby(server: &TestServer) -> (Device, Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let carol = device::member_of_group(&admin, "carol").await;
    let everyone = [member(&admin), member(&alice), member(&bob), member(&carol)];
    for device in [&admin, &alice, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    (admin, alice, bob, carol)
}

fn group_named(device: &Device, wanted: &str) -> Option<Chat> {
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| matches!(&c.kind, ChatKind::Group { name: Some(n), .. } if n == wanted))
}

async fn wait_group(device: &Device, name: &str) -> ChatId {
    device
        .wait_until("the named group", |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(
                    |chat| matches!(&chat.kind, ChatKind::Group { name: Some(n), .. } if n == name),
                )
            })
        })
        .await;
    group_named(device, name).check("the group").id
}

async fn wait_admins(device: &Device, chat: ChatId, admins: &[UserId]) {
    let mut wanted = admins.to_vec();
    wanted.sort_by_key(ToString::to_string);
    device
        .wait_until("the group's admin set", |c| {
            c.group_admins(chat).is_ok_and(|got| got == wanted)
        })
        .await;
}

// spec: admin-roles/two-admin-tiers-by-scope
// spec: admin-roles/group-admin-set-in-the-group-context
// spec: group-membership/commit-authority
#[tokio::test(flavor = "multi_thread")]
async fn a_co_admin_runs_the_group_and_can_drop_the_creator() {
    let server = TestServer::start().await;
    let (admin, alice, bob, carol) = lobby(&server).await;
    let chat = admin
        .client
        .create_named_group(Some("Weekend"), &[user("alice"), user("bob")])
        .await
        .check("create the group");
    let alice_chat = wait_group(&alice, "Weekend").await;
    let bob_chat = wait_group(&bob, "Weekend").await;
    assert_eq!(
        admin.client.group_admins(chat).check("admins"),
        vec![user("akira")]
    );
    assert!(!alice.client.is_group_admin(alice_chat).check("alice"));

    // A member cannot change the set.
    let refused = bob.client.set_group_admins(bob_chat, &[user("bob")]).await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");

    admin
        .client
        .set_group_admins(chat, &[user("akira"), user("alice")])
        .await
        .check("share the admin set");
    wait_admins(&alice, alice_chat, &[user("akira"), user("alice")]).await;
    wait_admins(&bob, bob_chat, &[user("akira"), user("alice")]).await;
    assert!(alice.client.is_group_admin(alice_chat).check("alice"));

    // The co-admin adds Carol and renames the group.
    alice
        .client
        .add_to_group(alice_chat, &user("carol"))
        .await
        .check("the co-admin adds Carol");
    wait_group(&carol, "Weekend").await;
    alice
        .client
        .rename_group(alice_chat, "Weekend away")
        .check("the co-admin renames");
    wait_group(&bob, "Weekend away").await;

    // Any admin of the group changes the set, the creator included.
    alice
        .client
        .set_group_admins(alice_chat, &[user("alice")])
        .await
        .check("drop the creator");
    wait_admins(&admin, chat, &[user("alice")]).await;
    let refused = admin.client.add_to_group(chat, &user("carol")).await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");
    let refused = admin.client.set_group_admins(chat, &[]).await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");
    let empty = alice.client.set_group_admins(alice_chat, &[]).await;
    assert!(matches!(empty, Err(ClientError::LastAdmin)), "{empty:?}");
}

// spec: admin-roles/model-a-the-owner-admin-is-the-root-of-promotion
// spec: admin-roles/server-admin-status-is-server-state-never-a-group-roster
// spec: multi-group/named-group-creation
#[tokio::test(flavor = "multi_thread")]
async fn a_promoted_server_admin_creates_a_group_the_owner_is_not_in() {
    let server = TestServer::start().await;
    let (admin, alice, bob, _carol) = lobby(&server).await;
    assert!(admin.client.is_server_admin().check("owner"));
    assert!(!bob.client.is_server_admin().check("bob"));

    let refused = bob
        .client
        .create_named_group(Some("Bob's"), &[user("alice")])
        .await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");
    let refused = bob.client.promote_server_admin(&user("carol")).await;
    assert!(refused.is_err(), "only the owner promotes");

    admin
        .client
        .promote_server_admin(&user("bob"))
        .await
        .check("promote Bob");
    // A promotion makes no group commit: the lobby's set is the owner's alone.
    assert_eq!(
        bob.client.group_admins(ChatId::MAIN).check("lobby admins"),
        vec![user("akira")]
    );

    let chat = bob
        .client
        .create_named_group(Some("Bob's"), &[user("alice")])
        .await
        .check("the server-admin creates a group");
    assert!(bob.client.is_server_admin().check("bob"));
    assert_eq!(
        bob.client.group_admins(chat).check("admins"),
        vec![user("bob")]
    );
    wait_group(&alice, "Bob's").await;
    assert!(
        group_named(&admin, "Bob's").is_none(),
        "the owner is not in it"
    );

    let listed = bob.client.list_server_admins().await.check("list");
    assert_eq!(listed.owner, user("akira"));
    assert_eq!(listed.server_admins, vec![user("bob")]);
    // The owner stays the one who signs attestations and takes reports.
    assert_eq!(
        alice.client.admin_user().check("owner"),
        Some(user("akira"))
    );

    admin
        .client
        .demote_server_admin(&user("bob"))
        .await
        .check("demote Bob");
    let refused = admin.client.demote_server_admin(&user("akira")).await;
    assert!(refused.is_err(), "the owner seat is permanent");
}

// spec: key-directory/clients-verify-the-identity-chain
#[tokio::test(flavor = "multi_thread")]
async fn a_group_goes_on_when_its_admin_brings_the_recovered_owner_back() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let chat = admin
        .client
        .create_named_group(Some("Weekend"), &[user("alice"), user("bob")])
        .await
        .check("a named group");
    let alice_chat = wait_group(&alice, "Weekend").await;
    let bob_chat = wait_group(&bob, "Weekend").await;
    admin
        .client
        .set_group_admins(chat, &[user("akira"), user("alice")])
        .await
        .check("alice is a group admin");
    wait_admins(&alice, alice_chat, &[user("akira"), user("alice")]).await;
    wait_admins(&bob, bob_chat, &[user("akira"), user("alice")]).await;
    let real = bob
        .client
        .safety_number(&user("akira"))
        .check("number")
        .check("bob knows the owner");
    admin.client.stop();
    server.reset_admin().await;
    let owner = device::joined_with(&server.bootstrap).await;
    owner.client.create_group().await.check("create group");

    alice
        .client
        .remove_from_group(alice_chat, &user("akira"))
        .await
        .check("the old phone goes");
    let refused = alice.client.add_to_group(alice_chat, &user("akira")).await;
    assert!(
        matches!(refused, Err(ClientError::IdentityKeyChanged(_))),
        "{refused:?}"
    );
    alice
        .client
        .begin_comparison(&user("akira"))
        .await
        .check("begin");
    assert!(
        alice
            .client
            .confirm_scanned(&user("akira"), &device::own_number(&owner))
            .await
            .check("alice compared")
    );
    alice
        .client
        .add_to_group(alice_chat, &user("akira"))
        .await
        .check("alice brings the owner back");
    alice
        .client
        .send_message_in(alice_chat, "still here", &[], None)
        .check("send");
    bob.wait_event("bob still reads the group", |e| {
        matches!(e, Event::Message(m)
            if matches!(&m.body, MessageBody::Text(text) if text == "still here"))
    })
    .await;
    assert_eq!(
        bob.client.safety_number(&user("akira")).check("number"),
        Some(real),
        "only bob changes whom he follows"
    );
}
