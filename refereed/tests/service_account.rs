//! The referee as the game server's service account, on the game server alone
//! (change `service-class-referee`, flow 1 of design D12): the server's config
//! provisions it, its device registers with `Devices.RegisterService` as
//! `refereed` does on first run, and no admin device is told to add it to the
//! lobby.

mod support;

use client::{Event, UserId};

use support::Check;
use support::device::{self, Device, member};
use support::server::{REFEREE, SERVER_ID, TestServer, referee_account_config};

// spec: group-membership/automatic-add-of-new-users
#[tokio::test(flavor = "multi_thread")]
async fn the_referee_registers_from_config_and_is_never_added_to_the_lobby() {
    let mut referee = Device::new().await;
    let identity = support::referee::identity_public(&referee.keys);
    let server = TestServer::start_with(&referee_account_config(&identity)).await;
    let admin = device::admin_with_group(&server).await;

    let referee_user = UserId::new(REFEREE, SERVER_ID);
    support::referee::register(&referee.client, &server, &referee_user).await;
    referee.wait_connected().await;

    // A user who signs up after the referee registered: the admin's device acted
    // on every JoinNotice the server sent before Bob's.
    let bob = device::member_of_group(&admin, "bob").await;
    admin.wait_members(&[member(&admin), member(&bob)]).await;

    assert!(
        !referee
            .sees_within_quiet(|e| matches!(e, Event::JoinedGroup))
            .await,
        "the referee never joins the lobby",
    );
    assert_eq!(referee.client.epoch().check("epoch"), None);
    assert!(
        admin.events().iter().all(|e| !matches!(
            e,
            Event::MembersChanged { added, .. } if added.iter().any(|m| m.user == referee_user)
        )),
        "no admin device added the referee",
    );
}
