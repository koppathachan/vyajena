//! group-membership: Approved devices return without a person; Liveness never
//! ends a membership — on the device, end to end against the real server (changes
//! `membership-liveness-split`, `quiet-devices-self-rejoin`). Inactivity marks a
//! device undeliverable but removes it from no group and prompts nobody. When the
//! device itself asks, the admin's core finds its leaf, verifies the certificate
//! and commits the re-add with its Welcome; the admin is shown nothing.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member};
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

// spec: group-membership/approved-devices-return-without-a-person
// spec: group-membership/liveness-never-ends-a-membership
#[tokio::test(flavor = "multi_thread")]
async fn a_member_that_asks_is_added_back_and_nobody_is_asked() {
    let server = TestServer::start_with(NO_PAUSE).await;
    let mut admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    bob.wait_epoch(1).await;
    let both = [member(&admin), member(&bob)];
    admin.wait_members(&both).await;
    go_offline(&server, &bob).await;

    // A month in a drawer and the sweep: bob is undeliverable but NOT removed —
    // liveness never ends a membership, so the admin still sees both members, and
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

    // Bob asks to be added again. The admin's core has his leaf in its own copy:
    // it commits the re-add (Remove of the old leaf + Add + Welcome) by itself.
    let shown = admin.events().len();
    bob.client.request_resync();
    admin.wait_epoch(2).await;

    // Bob rejoins from the Welcome; both are members again.
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    admin.wait_members(&both).await;
    bob.wait_members(&both).await;
    bob.wait_epoch(2).await;
    let noticed = admin.events().split_off(shown).into_iter().any(|e| {
        matches!(&e, Event::ReaddPrompt { .. })
            || matches!(&e, Event::MembersChanged { added, removed, .. }
                if !added.is_empty() || !removed.is_empty())
    });
    assert!(
        !noticed,
        "the admin was shown something: {:?}",
        admin.events()
    );
}
