//! What the app's notices need from the bridge (qa-fixes task 3.1):
//! `reconnect_now`. The `own_user` and `MembersChanged` mapping is in `map.rs`.

use std::time::Duration;

use crate::support::device;
use crate::support::server::TestServer;
use bridge::api::types::{ConnectionStatus, CoreEvent};

// spec: app-ui/foreground-and-background
#[tokio::test(flavor = "multi_thread")]
async fn reconnect_now_while_connected_does_nothing() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let seen = admin.events().len();
    admin.core.reconnect_now();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(admin.core.is_connected());
    assert!(
        !admin.events()[seen..].iter().any(|e| matches!(
            e,
            CoreEvent::Connection {
                status: ConnectionStatus::Connecting
            }
        )),
        "{:?}",
        admin.events()
    );
}
