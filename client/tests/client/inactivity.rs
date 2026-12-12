//! group-membership: Inactive devices are kept out; Liveness never shrinks a
//! group; Manual re-add by explicit action — on the device, end to end against
//! the real server (change `membership-liveness-split`). Inactivity marks a
//! device undeliverable but removes it from no group; only an admin (in the
//! lobby) is prompted, and a returning member keeps its intact leaf and goes on
//! sending without a re-add. The happy-path admin confirm is in manual_readd.rs.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{ConnectionState, Event, MessageBody, SendStatus};

const TEN_DAYS: Duration = Duration::from_secs(10 * 24 * 60 * 60);

/// Stops `device` and waits until the server has seen its stream close, so its
/// last-seen time is now and not after a clock jump.
async fn go_offline(server: &TestServer, device: &Device) {
    device.client.stop();
    server.wait_offline_recorded(&device.device_id()).await;
}

/// Moves the server's clock and waits until `online` reconnected.
///
/// Jumping the clock makes the server treat idle devices as long gone. The
/// online devices are expected to drop and reconnect against the new time; we
/// force that drop by cutting the relay rather than relying on the server's
/// idle timeout. Relying on idle-out is a race the suite loses under load: the
/// idle check is `now() - last_frame >= timeout`, but the client's heartbeat
/// refreshes `last_frame` to `now()`, and once that happens with the clock
/// frozen at the jumped value the stream can never idle out. On a busy CI
/// runner the idle check can lose that one-shot race to a heartbeat and the
/// stream stays open forever — a hard hang no timeout fixes. Cutting the relay
/// drops the streams deterministically; they reconnect once it is restored.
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

// spec: group-membership/inactive-devices-are-kept-out
// spec: group-membership/liveness-never-shrinks-a-group
// spec: group-membership/manual-re-add-by-explicit-action
#[tokio::test(flavor = "multi_thread")]
async fn a_plain_member_is_not_prompted_only_the_admin_is() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    alice.wait_epoch(2).await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    go_offline(&server, &bob).await;

    advance_server(&server, TEN_DAYS, &mut [&mut admin, &mut alice]).await;
    server.sweep().await;

    // Liveness never shrinks a group: bob stays a member for everyone.
    admin.wait_members(&everyone).await;
    alice.wait_members(&everyone).await;

    // Only the admin is prompted to re-add bob; Alice, a plain member, owns no
    // lobby membership and is never prompted.
    let prompt = admin
        .wait_event("a re-add prompt", |e| {
            matches!(e, Event::ReaddPrompt { .. })
        })
        .await;
    assert!(
        !alice
            .sees_within_quiet(|e| matches!(e, Event::ReaddPrompt { .. }))
            .await
    );
    let Event::ReaddPrompt {
        chat,
        user: who,
        device,
    } = prompt
    else {
        unreachable!()
    };
    assert_eq!(who, user("bob"));

    // The admin confirms; bob (still offline) is re-keyed and rejoins on return.
    admin.client.confirm_readd(chat, device).check("confirm");
    admin.wait_epoch(3).await;
    bob.client.start().await.check("start bob");
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
}

// spec: group-membership/liveness-never-shrinks-a-group
// spec: group-membership/inactive-devices-are-kept-out
#[tokio::test(flavor = "multi_thread")]
async fn a_returning_undeliverable_member_keeps_its_place_and_sends() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    bob.wait_epoch(1).await;
    let both = [member(&admin), member(&bob)];
    go_offline(&server, &bob).await;

    advance_server(&server, TEN_DAYS, &mut [&mut admin]).await;
    server.sweep().await;
    // Inactivity removed bob from nothing: still a member for the admin.
    admin.wait_members(&both).await;

    // Bob comes back: told he was undeliverable, but his leaf is intact, so he
    // is NOT stalled or wedged — he keeps sending at once and the admin reads
    // it, with no out-of-sync and no self re-add.
    let resumed = bob.events().len();
    bob.client.start().await.check("start bob");
    bob.wait_event("told it was undeliverable", |e| {
        matches!(e, Event::RemovedForInactivity { .. })
    })
    .await;
    bob.wait_members(&both).await;
    let id = bob.client.send_text("still here").check("send");
    bob.wait_event(
        "accepted",
        |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
    )
    .await;
    admin
        .wait_event(
            "the message",
            |e| matches!(e, Event::Message(m) if m.body == MessageBody::Text("still here".into())),
        )
        .await;
    assert!(
        !bob.events()[resumed..]
            .iter()
            .any(|e| matches!(e, Event::OutOfSync { .. } | Event::ReaddRequested { .. })),
        "a returning member is not wedged: {:?}",
        &bob.events()[resumed..]
    );
}
