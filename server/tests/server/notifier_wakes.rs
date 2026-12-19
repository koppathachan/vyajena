//! server-runtime: Wake pings go through the notifier; push-notifier: Callers
//! degrade when the notifier is down. The server's `[notifier] socket` reaches a
//! notifier on a temp socket with fake delivery behind it.

use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use notifier::{Core, Role, bind, serve};
use push::{Deliver, Delivery, Payload};

use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{
    WAIT, World, offline, receive, reconnect, say, wait_offline, world_on,
};
use crate::support::{Check, pb};

struct Fake {
    calls: Mutex<Vec<(push::pb::PushToken, Payload)>>,
    answer: Mutex<Delivery>,
}

#[tonic::async_trait]
impl Deliver for Fake {
    async fn deliver(&self, token: &push::pb::PushToken, payload: &Payload) -> Delivery {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((token.clone(), payload.clone()));
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Fake {
    fn calls(&self) -> Vec<(push::pb::PushToken, Payload)> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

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

async fn stored_token(w: &World) -> Option<String> {
    let phone = w.phone.device_id;
    w.server
        .query(move |conn| {
            conn.query_row(
                "SELECT push_token FROM devices WHERE device_id = ?1",
                [phone.as_slice()],
                |row| row.get(0),
            )
        })
        .await
}

// spec: server-runtime/wake-pings-go-through-the-notifier
#[tokio::test]
async fn an_offline_phone_is_woken_through_the_notifier_socket_and_a_dead_token_is_cleared() {
    let fake = Arc::new(Fake {
        calls: Mutex::new(Vec::new()),
        answer: Mutex::new(Delivery::Sent),
    });
    let run = tempfile::tempdir().check("run dir");
    let socket = run.path().join("chat.sock");
    let core = Arc::new(Core::new(fake.clone(), Duration::from_secs(60)).check("core"));
    tokio::spawn(serve(
        vec![(Role::Chat, bind(&socket).check("bind"))],
        core,
        std::future::pending(),
    ));

    let mut w =
        world_on(TestServer::start_with_notifier_config(&notifier_config(&socket)).await).await;
    let bob_phone = "b0".repeat(32);
    register_token(&w, &bob_phone).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;

    say(&mut w.admin, &mut w.admin_stream, b"dinner at 8?").await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while fake.calls().is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no wake reached the notifier"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0.token, bob_phone);
    assert_eq!(calls[0].0.platform, pb::PushPlatform::Apns as i32);
    assert_eq!(calls[0].1, Payload::Wake { queued: 1 });

    // The notifier says the token is dead: the server clears it.
    *fake.answer.lock().unwrap_or_else(PoisonError::into_inner) = Delivery::TokenInvalid;
    w.server.clock.advance(Duration::from_secs(61));
    say(&mut w.admin, &mut w.admin_stream, b"second").await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while stored_token(&w).await.is_some() {
        assert!(tokio::time::Instant::now() < deadline, "token not cleared");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// spec: push-notifier/callers-degrade-when-the-notifier-is-down
#[tokio::test]
async fn with_the_notifier_down_the_message_is_accepted_and_queued_and_the_wake_dropped() {
    let run = tempfile::tempdir().check("run dir");
    // Nothing listens here: the notifier is restarting.
    let socket = run.path().join("chat.sock");
    let mut w =
        world_on(TestServer::start_with_notifier_config(&notifier_config(&socket)).await).await;
    register_token(&w, &"b0".repeat(32)).await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;

    say(&mut w.admin, &mut w.admin_stream, b"while it restarts").await;
    // The token is kept (a dropped wake is not a dead token), and the message
    // waits for the phone.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(stored_token(&w).await.is_some());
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
            "/etc/vyajena/push.toml",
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
