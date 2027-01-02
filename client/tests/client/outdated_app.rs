//! The oldest supported app is 1.21.0: a lobby that still holds the leaf of an
//! older app, end to end against the real server, and a user who starts something
//! without a connection.
//!
//! Cast: the admin Akira, Bob and Carol on the current app, Dora on an old one,
//! Eve (a stranger the host wants in).

use client::{ChatId, ClientError, Event, WaitingReason};

use crate::support::Check;
use crate::support::away::{
    go_offline, leaves, lobby_epoch, says, start, three, with_bob_and_carol,
};
use crate::support::device::{Device, invited_while_admin_away, member, user};
use crate::support::outdated::{admin_with_old_lobby, old_install};
use crate::support::server::TestServer;

/// Akira, Bob and Carol, and Dora, whose app is old and not running.
async fn with_an_old_app(server: &TestServer) -> (Device, Device, Device, Device) {
    let (mut admin, bob, carol) = with_bob_and_carol(admin_with_old_lobby(server).await).await;
    let dora = invited_while_admin_away(&admin, "dora").await;
    go_offline(server, &dora).await;
    old_install(server, &dora).await;
    start(&mut admin).await;
    let everyone = [member(&admin), member(&bob), member(&carol), member(&dora)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    (admin, bob, carol, dora)
}

/// Nobody can turn on what needs every member's app, and trying changes nothing.
async fn stays_off(server: &TestServer, admin: &Device) {
    let before = lobby_epoch(server).await;
    assert!(admin.client.set_inviters(&[user("bob")]).await.is_err());
    assert!(
        admin
            .client
            .set_auto_return(ChatId::MAIN, false)
            .await
            .is_err()
    );
    assert_eq!(admin.client.inviters().check("inviters"), None);
    assert_eq!(lobby_epoch(server).await, before);
}

// spec: group-membership/an-outdated-device-keeps-its-place
// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_with_an_old_app_works_on_and_lets_no_stranger_in() {
    let server = TestServer::start().await;
    let (admin, bob, carol, mut dora) = with_an_old_app(&server).await;
    says(&admin, "hello", &[&bob, &carol]).await;
    says(&bob, "hi", &[&admin, &carol]).await;
    stays_off(&server, &admin).await;

    let eve = crate::invite_proof::eve(&server, &admin).await;
    crate::invite_proof::wait_waiting(&admin, "eve", WaitingReason::NoProof).await;
    assert_eq!(leaves(&server, &eve).await, 0);
    says(&admin, "still here", &[&bob, &carol]).await;

    // The updated app is the same device, and renews its leaf by itself.
    let before = dora.device_id();
    start(&mut dora).await;
    dora.wait_event("dora joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    assert_eq!(dora.device_id(), before);
    let deadline = tokio::time::Instant::now() + crate::support::device::WAIT;
    while let Err(error) = admin.client.set_inviters(&[user("bob")]).await {
        assert!(tokio::time::Instant::now() < deadline, "{error:?}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    says(&dora, "updated", &[&admin, &bob, &carol]).await;
    assert_eq!(leaves(&server, &eve).await, 0);
}

// spec: group-membership/an-outdated-device-keeps-its-place
// spec: device-pause/quiet-devices-list
#[tokio::test(flavor = "multi_thread")]
async fn an_evicted_old_app_holds_the_lobby_back_no_more() {
    let server = TestServer::start().await;
    let (admin, bob, carol, dora) = with_an_old_app(&server).await;
    stays_off(&server, &admin).await;

    admin
        .client
        .evict_device(&user("dora"), &dora.device_id())
        .await
        .check("evict");
    let everyone = [member(&admin), member(&bob), member(&carol)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    assert_eq!(leaves(&server, &dora).await, 0);
    admin
        .client
        .set_inviters(&[user("bob")])
        .await
        .check("name the inviters");
    says(&bob, "all current", &[&admin, &carol]).await;
}

// spec: app-ui/open-a-dm
#[tokio::test(flavor = "multi_thread")]
async fn nothing_started_without_a_connection_appears_later() {
    let server = TestServer::start().await;
    let (mut admin, bob, _carol) = three(&server).await;
    server.relay.cut();
    admin
        .wait_until("the link is gone", |c| !c.is_connected())
        .await;

    let refused = [
        admin.client.open_dm(&user("bob")).await,
        admin
            .client
            .create_named_group(Some("Weekend"), &[user("bob")])
            .await,
        admin.client.create_game_group(None).await,
        admin.client.create_channel("music").await,
    ];
    for result in refused {
        assert!(matches!(result, Err(ClientError::Offline)), "{result:?}");
    }

    server.relay.restore();
    admin.wait_connected().await;
    says(&admin, "back", &[&bob]).await;
    let chats = admin.client.chats().check("chats");
    assert_eq!(
        chats.iter().map(|chat| chat.id).collect::<Vec<_>>(),
        [ChatId::MAIN]
    );
}
