//! client-runtime: Logout clears local state and returns to first-run, through
//! the bridge as the app drives it: `Core::logout` wipes the device back to a
//! no-account state, and `Core::holds_identity_key` tells the app whether this
//! device holds the user identity key (so it can guard logging it out).

use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn logout_through_the_bridge_wipes_the_device() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    assert!(
        bob.core.user_id().check("user_id").is_some(),
        "bob is registered before logout"
    );
    // Bob's first device holds the user identity key; the admin's does too.
    assert!(
        bob.core.holds_identity_key().check("holds_identity_key"),
        "the first device holds the identity key"
    );
    assert!(
        admin
            .core
            .holds_identity_key()
            .check("admin holds_identity_key"),
        "the admin's first device holds the identity key"
    );

    bob.core.logout().await.check("logout");

    // The device is back to onboarding, and the account was not deleted: the
    // admin stays in the group.
    assert!(
        bob.core.user_id().check("user_id").is_none(),
        "logout returned the device to a no-account state"
    );
    assert!(
        admin.core.user_id().check("admin user_id").is_some(),
        "the admin account is untouched by Bob's logout"
    );
}

// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_device_holds_no_identity_key() {
    // Before registering or linking, a device holds no identity key, so the app
    // never treats it as an identity device.
    let device = Device::new().await;
    assert!(
        !device.core.holds_identity_key().check("holds_identity_key"),
        "an unregistered device holds no identity key"
    );
}
