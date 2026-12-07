//! native-clients: a bot script can wait on and assert about events — the
//! binary exits non-zero on failure and zero on success, so CI reads the exit
//! code. These drive the real `vyajena-bot` binary and need no server.

use std::io::Write as _;
use std::process::Command;

use crate::support::Check;

/// The compiled binary's path (set by Cargo for integration tests).
const BOT_BIN: &str = env!("CARGO_BIN_EXE_vyajena-bot");

/// Writes `script` to a temp file and runs the bot on it, returning whether it
/// exited successfully.
fn run(script: &str) -> bool {
    let mut file = tempfile::NamedTempFile::new().check("temp script");
    file.write_all(script.as_bytes()).check("write script");
    let path = file.path().to_owned();
    let status = Command::new(BOT_BIN)
        .arg(&path)
        .status()
        .check("run vyajena-bot");
    status.success()
}

// spec: native-clients/a-bot-script-can-wait-on-and-assert-about-events
#[test]
fn a_successful_script_exits_zero() {
    assert!(run("echo hello\nsleep 5\n"), "a trivial script succeeds");
}

// spec: native-clients/a-bot-script-can-wait-on-and-assert-about-events
#[test]
fn expect_with_no_message_exits_non_zero() {
    assert!(
        !run("expect anything\n"),
        "expect before any message must fail"
    );
}

// spec: native-clients/a-bot-script-can-wait-on-and-assert-about-events
#[test]
fn a_wait_timeout_exits_non_zero() {
    let dir = tempfile::tempdir().check("temp dir");
    // Open offline (no start / no server), then wait for a message that never
    // comes: the 1-second wait times out and the process exits non-zero.
    let script = format!("open {}\nwait message 1\n", dir.path().display());
    assert!(!run(&script), "a wait timeout must fail");
}

// spec: native-clients/a-bot-script-can-wait-on-and-assert-about-events
#[test]
fn an_unknown_command_exits_non_zero() {
    assert!(
        !run("frobnicate the gizmo\n"),
        "an unknown command must fail"
    );
}
