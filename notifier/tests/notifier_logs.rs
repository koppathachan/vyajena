//! push-notifier: Notifier logs name no token. This binary installs a global log
//! capture, so it holds one test.

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use notifier::Role;
use notifier::pb::{self, SendOutcome};
use push::Delivery;

use support::{BOB_PHONE, FakeDeliver, core, sealed, token, wake};

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// spec: push-notifier/notifier-logs-name-no-token
#[tokio::test]
async fn a_send_is_logged_with_role_platform_kind_outcome_and_a_fingerprint_only() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("log capture");

    let fake = FakeDeliver::new(Delivery::Sent);
    let core = core(fake);
    let mut game = sealed();
    let alice = "a11ce0000000000000000000000000000000000000000000000000000000a11c";
    game.target = token(pb::PushPlatform::Apns, alice);
    assert_eq!(
        core.send(Role::Game, game).await.outcome(),
        SendOutcome::Sent
    );
    assert_eq!(
        core.send(Role::Chat, wake(7)).await.outcome(),
        SendOutcome::Sent
    );

    let logs = String::from_utf8_lossy(&captured.0.lock().expect("logs")).into_owned();
    let lines: Vec<&str> = logs.lines().filter(|l| l.contains("push")).collect();
    assert_eq!(lines.len(), 2, "{logs}");
    let sealed_line = lines[0];
    for want in [
        "role=\"game\"",
        "kind=\"sealed\"",
        "PUSH_PLATFORM_APNS",
        "SEND_OUTCOME_SENT",
    ] {
        assert!(
            sealed_line.contains(want) || sealed_line.contains(&want.replace('"', "")),
            "{want}: {sealed_line}"
        );
    }
    let fingerprint = core.fingerprint(alice);
    assert_eq!(fingerprint.len(), 8);
    assert!(fingerprint.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(sealed_line.contains(&fingerprint), "{sealed_line}");
    // Never a token, a kid or ciphertext (in any encoding), or the count.
    for secret in [
        alice,
        BOB_PHONE,
        "AwMDAwMDAwM",
        "BAQEBAQE",
        "[3, 3",
        "[4, 4",
        "queued",
    ] {
        assert!(!logs.contains(secret), "{secret} in the logs:\n{logs}");
    }
    assert!(
        !lines[1]
            .split_whitespace()
            .any(|field| field.ends_with("=7")),
        "{}",
        lines[1]
    );
}
