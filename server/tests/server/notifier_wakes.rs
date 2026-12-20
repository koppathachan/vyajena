//! server-runtime: Wake pings go through the notifier; push-notifier: Callers
//! degrade when the notifier is down. The end-to-end wake through the notifier
//! socket is `push_end_to_end.rs`; here, the server with its notifier down.

use std::process::Command;
use std::time::Duration;

use push::SendResult;

use crate::support::binary::{Home, logged};
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{World, offline, receive, reconnect, say, wait_offline, world_on};
use crate::support::{Check, pb};

fn notifier_config(socket: &std::path::Path) -> String {
    format!("[notifier]\nsocket = {:?}\n", socket.display().to_string())
}

async fn register_token(w: &World, token: &str) {
    w.conn
        .devices()
        .update_push_token(authed(
            w.phone.token(),
            pb::UpdatePushTokenRequest {
                push_token: Some(pb::PushToken {
                    platform: pb::PushPlatform::Apns as i32,
                    token: token.to_owned(),
                }),
            },
        ))
        .await
        .check("UpdatePushToken");
}

// spec: push-notifier/callers-degrade-when-the-notifier-is-down
#[test]
fn only_a_dead_token_answer_clears_the_token() {
    assert!(server::push::clears_token(SendResult::TokenInvalid));
    for kept in [
        SendResult::Sent,
        SendResult::NotSent,
        SendResult::RetryLater(Duration::from_secs(30)),
        SendResult::Rejected(push::RejectReason::NoCredentials),
    ] {
        assert!(
            !server::push::clears_token(kept),
            "{kept:?} keeps the token"
        );
    }
}

// spec: push-notifier/callers-degrade-when-the-notifier-is-down
#[tokio::test]
async fn with_the_notifier_down_the_message_is_accepted_and_queued() {
    let run = tempfile::tempdir().check("run dir");
    // Nothing listens here: the notifier is restarting.
    let socket = run.path().join("chat.sock");
    let mut w =
        world_on(TestServer::start_with_notifier_config(&notifier_config(&socket)).await).await;
    register_token(&w, &"b0".repeat(32)).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;

    say(&mut w.admin, &mut w.admin_stream, b"while it restarts").await;
    // The message was accepted and waits for the phone; the token is kept
    // (only_a_dead_token_answer_clears_the_token).
    let mut stream = reconnect(&w.conn, &mut w.phone).await;
    let envelope = receive(&mut stream, &mut w.phone).await;
    assert!(!envelope.ciphertext.is_empty());
}

// spec: server-runtime/wake-pings-go-through-the-notifier
#[test]
fn the_removed_push_flag_is_refused() {
    let out = Command::new(env!("CARGO_BIN_EXE_server"))
        .args([
            "--config",
            "/nonexistent/config.toml",
            "--push",
            "/nonexistent/push.toml",
        ])
        .output()
        .check("run the server");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("push now goes through the notifier"),
        "{text}"
    );
}

// spec: server-runtime/wake-pings-go-through-the-notifier
#[tokio::test]
async fn the_binary_starts_with_a_notifier_socket_and_stops_cleanly() {
    let socket_dir = tempfile::tempdir().check("socket dir");
    let socket = socket_dir.path().join("chat.sock");
    let home = Home::with(&notifier_config(&socket));
    let server = home.start();
    assert_eq!(
        logged(&server.log, "socket").as_deref(),
        Some(socket.display().to_string().as_str()),
        "{:#?}",
        server.log
    );
    server.signal("TERM");
    assert!(server.wait().await.success());
}
