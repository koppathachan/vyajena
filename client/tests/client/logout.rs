//! client-runtime: Logout clears local state and returns to first-run, end to
//! end against the real server. `Client::logout` best-effort self-revokes while
//! connected and then wipes this device (store + key store) back to a no-account
//! state; offline it skips the self-revoke and wipes anyway; a failed self-revoke
//! never blocks the wipe; and it is never an account deletion — the account and
//! the user's other devices are untouched.

use std::time::SystemTime;

use crate::support::away::DAY;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use crate::support::{Check, start_time};
use client::keystore::{KeyName, KeyStore, MemoryKeyStore};
use client::logout::{self, LogoutRecord};
use client::net::NetError;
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
    assert!(records(&tablet).is_empty(), "nothing is left to do");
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

fn records(device: &Device) -> Vec<LogoutRecord> {
    logout::load(&device.keys).check("the logout records")
}

async fn wait_no_records(device: &Device) {
    device
        .wait_until("the record deleted", |_| records(device).is_empty())
        .await;
}

/// Whether the server holds `device` as revoked.
async fn revoked(server: &TestServer, device: [u8; 16]) -> bool {
    server
        .query(move |db| {
            db.query_row(
                "SELECT revoked_at IS NOT NULL FROM devices WHERE device_id = ?1",
                [&device[..]],
                |row| row.get(0),
            )
        })
        .await
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn a_logout_offline_is_told_to_the_server_when_the_app_runs_again() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let phone = device::member_of_group(&admin, "bob").await;
    let mut tablet = Device::new().await;
    link_device(&phone, &mut tablet).await;
    let tablet_id = tablet.device_id();
    let auth_key = tablet
        .keys
        .get(KeyName::DeviceAuthKey)
        .check("key")
        .check("a key");
    tablet.client.stop();
    let invite = admin.client.create_invite("carol").await.check("invite");
    server.wait_offline_recorded(&tablet_id).await;
    server.relay.cut();

    let started = std::time::Instant::now();
    tablet.client.logout().await.check("logout");
    assert!(started.elapsed() < logout::LOGOUT_WAIT, "held up");
    is_wiped(&tablet);
    let kept = records(&tablet);
    let [record] = kept.as_slice() else {
        panic!("one record, not {kept:?}");
    };
    assert_eq!(record.address, server.relay.addr.to_string());
    assert_eq!(record.pin, server.tls_pin());
    assert_eq!(record.device, tablet_id);
    assert_eq!(record.auth_key.as_slice(), auth_key.as_slice());
    assert!(!revoked(&server, tablet_id).await);

    // Two days later Carol signs up on it, with the server back.
    server.clock.advance(DAY * 2);
    tablet.clock.advance(DAY * 2);
    server.relay.restore();
    tablet.reopen().await;
    tablet
        .client
        .register(&invite.payload)
        .await
        .check("a new account");
    wait_no_records(&tablet).await;
    assert!(revoked(&server, tablet_id).await);
    assert!(!revoked(&server, tablet.device_id()).await);
    assert!(!revoked(&server, phone.device_id()).await);
    phone
        .wait_until("the tablet gone", |c| {
            c.members()
                .is_ok_and(|m| m.iter().all(|m| m.device != tablet_id))
        })
        .await;
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn a_record_of_a_device_the_server_revoked_already_is_deleted() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let phone = device::member_of_group(&admin, "bob").await;
    let mut tablet = Device::new().await;
    link_device(&phone, &mut tablet).await;
    let tablet_id = tablet.device_id();
    tablet.client.stop();
    tablet.client.logout().await.check("logout");
    phone
        .client
        .revoke_device(&tablet_id)
        .await
        .check("revoked from the phone");
    tablet.reopen().await;
    wait_no_records(&tablet).await;
}

fn record(device: u8, at: SystemTime) -> LogoutRecord {
    LogoutRecord {
        address: "relay.example:443".into(),
        pin: [device; 32],
        device: [device; 16],
        auth_key: [device ^ 1; 32].into(),
        at,
    }
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[test]
fn the_newest_records_are_kept_for_thirty_days_and_print_nothing() {
    let keys = MemoryKeyStore::new();
    let now = start_time();
    for device in 0..6 {
        logout::remember(&keys, record(device, now)).check("remember");
    }
    let kept = logout::load(&keys).check("load");
    let devices: Vec<u8> = kept.iter().map(|record| record.device[0]).collect();
    assert_eq!(devices, [2, 3, 4, 5]);
    let last = kept.last().check("a record");
    assert_eq!(last.address, "relay.example:443");
    assert_eq!((last.pin, *last.auth_key), ([5; 32], [4; 32]));
    assert!(!last.expired(now + DAY * 29));
    assert!(last.expired(now + DAY * 30));
    assert!(!format!("{last:?}").contains("relay"));

    for device in 2..6 {
        logout::forget(&keys, &[device; 16]).check("forget");
    }
    assert!(keys.get(KeyName::LogoutRecord).check("get").is_none());
    keys.set(KeyName::LogoutRecord, &[1, 2, 3]).check("damaged");
    assert!(logout::load(&keys).check("load").is_empty());
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[test]
fn only_a_verdict_on_the_device_settles_a_record() {
    use tonic::Status;
    for settled in [
        Status::permission_denied("revoked"),
        Status::unauthenticated("unknown"),
        Status::not_found("no such device"),
    ] {
        assert!(logout::is_settled(&NetError::Rpc(settled)));
    }
    for open in [
        NetError::Rpc(Status::unavailable("restarting")),
        NetError::Rpc(Status::failed_precondition("app too old")),
        NetError::ServerIdentity,
        NetError::Connect("no route".into()),
    ] {
        assert!(!logout::is_settled(&open));
    }
}
