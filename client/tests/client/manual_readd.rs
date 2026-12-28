//! group-membership: Manual re-add by explicit action; Liveness never shrinks a
//! group — on the device, end to end against the real server (change
//! `membership-liveness-split`). Inactivity marks a device undeliverable but
//! removes it from no group and prompts nobody. When the device itself asks, the
//! admin is prompted and nothing rejoins until the admin confirms the re-add, at
//! which point the admin's core verifies the certificate and commits the Add with
//! its Welcome.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{ConnectionState, Event};

/// Past `inactivity_timeout`.
const AWAY: Duration = Duration::from_secs(31 * 24 * 60 * 60);

/// Pausing is off, so the quiet device keeps its leaf; `self_rejoin.rs` has it on.
const NO_PAUSE: &str = "[limits]\npause_enabled = false";

/// Stops `device` and waits until the server has seen its stream close.
async fn go_offline(server: &TestServer, device: &Device) {
    device.client.stop();
    server.wait_offline_recorded(&device.device_id()).await;
}

/// Moves the server's clock and waits until the `online` devices reconnected
/// (the same deterministic relay-cut dance the inactivity suite uses).
async fn advance_server(server: &TestServer, by: Duration, online: &mut [&mut Device]) {
    server.clock.advance(by);
    server.relay.cut();
    server.relay.restore();
    for device in online.iter_mut() {
        device
            .wait_event("the stream to be closed", |e| {
                matches!(e, Event::Connection(ConnectionState::Connecting))
            })
            .await;
        device.wait_connected().await;
    }
}

// spec: group-membership/manual-re-add-by-explicit-action
// spec: group-membership/liveness-never-shrinks-a-group
#[tokio::test(flavor = "multi_thread")]
async fn nothing_rejoins_the_lobby_until_the_admin_confirms() {
    let server = TestServer::start_with(NO_PAUSE).await;
    let mut admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    bob.wait_epoch(1).await;
    let both = [member(&admin), member(&bob)];
    admin.wait_members(&both).await;
    go_offline(&server, &bob).await;

    // A month in a drawer and the sweep: bob is undeliverable but NOT removed —
    // liveness never shrinks a group, so the admin still sees both members, and
    // is asked nothing, also not when bob is back.
    advance_server(&server, AWAY, &mut [&mut admin]).await;
    server.sweep().await;
    admin.wait_members(&both).await;
    bob.client.start().await.check("start bob");
    bob.wait_event("told it was undeliverable", |e| {
        matches!(e, Event::RemovedForInactivity { .. })
    })
    .await;
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::ReaddPrompt { .. }))
            .await
    );

    // Bob asks to be added again. The admin is prompted, naming the user and
    // device, and nothing is committed by it: the group is unchanged and the
    // epoch has not moved (Nothing is re-added without a person).
    bob.client.request_resync();
    let prompt = admin
        .wait_event("a re-add prompt", |e| {
            matches!(e, Event::ReaddPrompt { .. })
        })
        .await;
    let Event::ReaddPrompt {
        chat,
        user: who,
        device,
    } = prompt
    else {
        unreachable!()
    };
    assert_eq!(who, user("bob"));
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::MembersChanged { .. }))
            .await
    );
    admin.wait_members(&both).await;
    assert_eq!(admin.epoch(), Some(1));

    // The admin confirms: only now does its core verify the certificate and
    // commit the re-add (Remove of the stale leaf + Add + Welcome).
    admin
        .client
        .confirm_readd(chat, device)
        .check("confirm re-add");
    admin.wait_epoch(2).await;

    // Bob rejoins from the Welcome; both are members again.
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    admin.wait_members(&both).await;
    bob.wait_members(&both).await;
    bob.wait_epoch(2).await;
}
