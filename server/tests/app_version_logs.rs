//! wire-transport: Oldest supported app. The server warns at startup when its
//! minimum app version lets apps in that it no longer supports. This binary
//! installs a global log capture, so it holds one test.

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use support::harness::TestServer;
use support::{Check, pb};

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    /// The warnings about the minimum logged since the last call.
    fn take_warnings(&self) -> Vec<String> {
        let bytes = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter(|line| line.contains("WARN") && line.contains("min_version"))
            .map(str::to_owned)
            .collect()
    }
}

/// The minimum a server started with `config` tells its clients.
async fn advertised(config: &str) -> String {
    let server = TestServer::start_with_config(config).await;
    let conn = server.connect().await;
    conn.devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server info")
        .min_app_version
}

// spec: wire-transport/oldest-supported-app
#[tokio::test]
async fn a_minimum_below_the_oldest_supported_app_is_warned_about_and_kept() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).check("log capture");

    for (config, min) in [("", ""), ("[app]\nmin_version = \"1.15.0\"\n", "1.15.0")] {
        assert_eq!(advertised(config).await, min);
        let warnings = captured.take_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("1.21.0"), "{warnings:?}");
    }

    assert_eq!(
        advertised("[app]\nmin_version = \"1.21.0\"\n").await,
        "1.21.0"
    );
    assert_eq!(captured.take_warnings(), Vec::<String>::new());
}
