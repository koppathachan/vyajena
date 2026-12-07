//! native-clients: an admin bot drives lobby and named-group membership.

use client::ClientError;

use crate::support::Check;
use crate::support::device::{self};
use crate::support::server::TestServer;
use bot::DriverError;

// spec: native-clients/an-admin-bot-drives-lobby-and-named-group-membership
#[tokio::test(flavor = "multi_thread")]
async fn admin_adds_bob_to_the_lobby() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    // Inviting + starting Bob makes the admin device add him on its own
    // (group-membership: Automatic add) — the admin driving lobby membership.
    let bob = device::member_of_group(&admin, "bob").await;

    admin
        .wait_until("bob in the admin's members", |d| {
            d.members()
                .map(|m| m.iter().any(|x| x.user == device::user("bob")))
                .unwrap_or(false)
        })
        .await;
    assert!(
        bob.driver
            .members()
            .check("bob members")
            .iter()
            .any(|m| m.user == device::user("akhil")),
        "bob sees the admin too"
    );
}

// spec: native-clients/an-admin-bot-drives-lobby-and-named-group-membership
#[tokio::test(flavor = "multi_thread")]
async fn admin_creates_a_named_group_with_bob() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let _bob = device::member_of_group(&admin, "bob").await;

    let chat = admin
        .driver
        .create_named_group(Some("friends"), &[device::user("bob")])
        .await
        .check("create named group");
    assert!(!chat.is_main());

    admin
        .wait_until("bob in the named group", |d| {
            d.group_members(chat)
                .map(|m| m.iter().any(|x| x.user == device::user("bob")))
                .unwrap_or(false)
        })
        .await;
}

// spec: native-clients/an-admin-bot-drives-lobby-and-named-group-membership
#[tokio::test(flavor = "multi_thread")]
async fn a_non_admin_bot_cannot_add_a_user() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;

    let result = bob.driver.add_user(&device::user("carol")).await;
    assert!(
        matches!(result, Err(DriverError::Client(ClientError::NotAdmin))),
        "a non-admin add must be refused with NotAdmin, got {result:?}"
    );
}
