//! Shared helpers for the refereed tests: the real server in-process and the
//! device helpers of the client tests (`client/tests/support/{away,server,relay,device,referee}.rs`,
//! included by path so there is one copy).
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "shared test helpers"
)]

#[path = "../../../client/tests/support/away.rs"]
pub mod away;
#[path = "../../../client/tests/support/device.rs"]
pub mod device;
#[path = "../../../client/tests/support/referee.rs"]
pub mod referee;
#[path = "../../../client/tests/support/relay.rs"]
pub mod relay;
#[path = "../../../client/tests/support/server.rs"]
pub mod server;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use client::ManualClock;

/// Logs to the test output when `RUST_LOG` is set (e.g. `refereed=debug`).
pub fn init_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("RUST_LOG").is_some() {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
                .with_test_writer()
                .try_init();
        }
    });
}

/// Turns a failure into a test panic naming what failed.
pub trait Check<T> {
    /// The value, or a panic with `what` and the error.
    fn check(self, what: &str) -> T;
}

impl<T, E: std::fmt::Debug> Check<T> for Result<T, E> {
    fn check(self, what: &str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => panic!("{what} failed: {error:?}"),
        }
    }
}

impl<T> Check<T> for Option<T> {
    fn check(self, what: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("{what}: nothing there"),
        }
    }
}

/// 2026-11-10T00:00:00Z, the start of every manual clock.
pub fn start_time() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_794_268_800)
}

/// A manual clock at [`start_time`].
pub fn manual_clock() -> ManualClock {
    ManualClock::new(start_time())
}

/// A fresh temporary directory.
pub fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().check("temp dir")
}
