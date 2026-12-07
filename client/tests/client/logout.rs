//! client-runtime: Logout clears local state and returns to first-run, end to
//! end against the real server. `Client::logout` best-effort self-revokes while
//! connected and then wipes this device (store + key store) back to a no-account
//! state; offline it skips the self-revoke and wipes anyway; a failed self-revoke
//! never blocks the wipe; and it is never an account deletion — the account and
//! the user's other devices are untouched.

use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::keystore::{KeyName, KeyStore};
use client::{ConnectionState, Event};

/// The identity, auth, MLS signature and session keys a logout clears.
const WIPED_KEYS: [KeyName; 4] = [
    KeyName::IdentityKey,
    KeyName::DeviceAuthKey,
    KeyName::MlsSignatureKey,
    KeyName::SessionToken,
];

/// Links a second device to `owner`'s user, adds it to the group and returns it.
async fn link_device(owner: &Device, new: &mut Device) {
    let request = new.client.link_request().await.check("link request");
    let approval = owner.client.approve_link(&request).await.check("approve");
    new.client.complete_link(&approval).await.check("complete");
    new.client.start().await.check("start linked device");
    new.wait_event("linked device joined", |e| matches!(e, Event::JoinedGroup))
        .await;
}

fn is_wiped(device: &Device) {
    assert!(
        device.client.user_id().check("user_id").is_none(),
        "the device is back to a no-account state"
    );
    for name in WIPED_KEYS {
        assert!(
            device.keys.get(name).check("key store").is_none(),
            "{name:?} was cleared on logout"
        );
    }
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn linked_device_logs_out_while_connected() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    // Bob's phone is his first device (holds the identity key); the tablet is a
    // linked, non-identity device — the common logout case.
    let phone = device::member_of_group(&admin, "bob").await;
    let mut tablet = Device::new().await;
    link_device(&phone, &mut tablet).await;
    let tablet_id = tablet.device_id();
    assert!(tablet.epoch().is_some(), "the tablet is in the group");

    tablet.client.logout().await.check("logout");

    // The tablet is wiped back to onboarding.
    is_wiped(&tablet);
    // The self-revoke reached the server, which cut the tablet's stream
    // (device-identity: Device revocation closes the stream).
    server.wait_disconnected(&tablet_id).await;
    // It is not an account deletion: Bob's account and his phone are untouched.
    assert_eq!(phone.client.user_id().check("user_id"), Some(phone.user()));
    assert!(
        phone
            .keys
            .get(KeyName::IdentityKey)
            .check("identity key")
            .is_some(),
        "Bob's phone keeps its identity key"
    );
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn logout_while_offline_still_wipes() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    // Go offline: the engine stops, so there is no live stream to self-revoke on.
    bob.client.stop();
    bob.wait_until("the engine to stop", |c| !c.is_connected())
        .await;

    bob.client.logout().await.check("logout offline");

    is_wiped(&bob);
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn logout_still_wipes_when_self_revoke_fails() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    // The server goes away under the device: a self-revoke attempt cannot reach
    // it, but the local wipe must still run.
    server.stop().await;

    bob.client
        .logout()
        .await
        .check("logout with a failing self-revoke");

    is_wiped(&bob);
    assert!(
        !bob.sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connected)))
            .await,
        "the wiped device does not reconnect"
    );
}
