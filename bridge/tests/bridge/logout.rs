//! client-runtime: Logout clears local state and returns to first-run, through
//! the bridge as the app drives it: `Core::holds_identity_key` tells the app
//! whether this device holds the user identity key (so it can guard logging it
//! out). The wipe itself is the client's logout tests.

use crate::support::Check;
use crate::support::device::Device;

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
