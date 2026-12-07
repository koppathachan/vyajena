//! The core's logs on the platform log (client-runtime, change
//! `fix-device-send-wedge`): the line format, the info floor, and an install that
//! happens once and never fails the core's open.

use std::sync::Arc;

use crate::support::Check;
use crate::support::device;
use crate::support::server::TestServer;
use bridge::logging;
use parking_lot::Mutex;
use tracing::Level;
use tracing_subscriber::layer::SubscriberExt as _;

// spec: client-runtime/core-logs-reach-the-platform-log
#[test]
fn a_refused_commit_is_one_line_with_its_seq_and_reason() {
    let lines = Arc::new(Mutex::new(Vec::<(Level, String)>::new()));
    let sink = Arc::clone(&lines);
    let subscriber =
        tracing_subscriber::registry().with(logging::lines(move |level, line: &str| {
            sink.lock().push((level, line.to_owned()))
        }));
    tracing::subscriber::with_default(subscriber, || {
        tracing::warn!(
            target: "client::engine",
            server_seq = 42_u64,
            reason = "epoch mismatch",
            "refused a commit"
        );
        tracing::info!(target: "client::engine", epoch = 3_u64, "own commit merged");
        tracing::debug!(target: "client::engine", "below the floor");
    });
    let lines = lines.lock();
    assert_eq!(
        *lines,
        vec![
            (
                Level::WARN,
                "client::engine: refused a commit server_seq=42 reason=epoch mismatch".to_owned()
            ),
            (
                Level::INFO,
                "client::engine: own commit merged epoch=3".to_owned()
            ),
        ]
    );
}

// spec: client-runtime/core-logs-reach-the-platform-log
#[tokio::test(flavor = "multi_thread")]
async fn installing_twice_is_harmless_and_the_core_still_opens() {
    logging::install();
    logging::install();
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    admin.core.send_text("hi".to_owned()).check("send");
}
