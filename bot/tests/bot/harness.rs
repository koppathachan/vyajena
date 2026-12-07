//! native-clients: the clients' tests run against the real server in-process
//! (a test relay, a temp dir, a manual clock, the bootstrap invite), starting
//! no external process and never `server/local.toml` or the deployment.

use crate::support::device;
use crate::support::server::TestServer;

// spec: native-clients/clients-run-against-an-in-process-server-in-tests-and-a-throwaway-server-by-hand
#[tokio::test(flavor = "multi_thread")]
async fn tests_drive_an_in_process_loopback_server() {
    let server = TestServer::start().await;
    // The server (and its relay) listen on loopback, in this process — no
    // external server, no deployed relay.
    assert!(
        server.addr.ip().is_loopback(),
        "the test server is loopback"
    );
    assert!(
        server.relay.addr.ip().is_loopback(),
        "the test relay is loopback"
    );

    // And a bot drives it: the admin registers from the in-process bootstrap
    // invite and connects.
    let admin = device::admin(&server).await;
    assert!(
        admin.driver.is_connected(),
        "the admin connected in-process"
    );
}
