//! push-notifier: One send call over local sockets; The notifier never learns
//! why. Real sockets, the callers' LocalSocketNotifier, and fake APNs.

use std::path::Path;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use notifier::{Core, Role, bind, serve};
use protocol::push_notifier::{SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES};
use push::{
    Credentials, LocalSocketNotifier, Notifier, Payload, Providers, PushSettings, RejectReason,
    SendResult, Target, pb,
};

use crate::push_support::{
    FakeServer, Reply, apns_key, apns_token, credentials_dir, options, write_key,
};
use crate::support::FakeDeliver;

fn bob() -> Target {
    Target::Token(pb::PushToken {
        platform: pb::PushPlatform::Apns as i32,
        token: apns_token(0x0b),
    })
}

async fn wait_for(path: &Path) {
    for _ in 0..500 {
        if path.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} never appeared", path.display());
}

// spec: push-notifier/one-send-call-over-local-sockets
#[tokio::test]
async fn the_chat_server_wakes_bobs_phone_and_the_referee_sends_a_sealed_push() {
    let apns = FakeServer::start().await;
    let fcm = FakeServer::start().await;
    let sandbox = FakeServer::start().await;
    apns.respond(|_| Reply::new(200, ""));
    let dir = credentials_dir();
    write_key(dir.path(), "AuthKey_ABC123DEFG.p8", &apns_key().0);
    let settings = PushSettings::from_toml(
        "credentials_dir = \".\"\napns_team_id = \"XMVHK3YASX\"\napns_topic = \"com.purplechaamba.vyajena\"\n",
        dir.path(),
    )
    .expect("settings");
    let options = options(&fcm, &apns, &sandbox);
    let providers = Providers::new(
        Credentials::load(dir.path()).expect("credentials"),
        &settings,
        &options,
    )
    .expect("providers");
    let core = Arc::new(Core::new(Arc::new(providers), options.max_wait).expect("core"));

    let run = tempfile::tempdir().expect("run dir");
    let chat_path = run.path().join("chat.sock");
    let game_path = run.path().join("game.sock");
    let sockets = vec![
        (Role::Chat, bind(&chat_path).expect("chat")),
        (Role::Game, bind(&game_path).expect("game")),
    ];
    use std::os::unix::fs::PermissionsExt;
    for path in [&chat_path, &game_path] {
        let mode = std::fs::metadata(path)
            .expect("socket")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o660);
    }
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve(sockets, core, async move {
        let _ = stopped.await;
    }));

    let chat = LocalSocketNotifier::new(&chat_path);
    assert_eq!(
        chat.send(bob(), Payload::Wake { queued: 2 }).await,
        SendResult::Sent
    );
    let sent = apns.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, format!("/3/device/{}", apns_token(0x0b)));
    assert_eq!(sent[0].header("apns-collapse-id"), Some("wake"));
    assert_eq!(
        sent[0].json(),
        serde_json::json!({ "aps": { "alert": { "body": "New message" }, "sound": "default", "mutable-content": 1 }, "queued": 2 })
    );

    let kid = vec![1u8; SEALED_PUSH_KID_BYTES];
    let ciphertext = vec![2u8; SEALED_PUSH_CIPHERTEXT_BYTES];
    let game = LocalSocketNotifier::new(&game_path);
    assert_eq!(
        game.send(
            bob(),
            Payload::Sealed {
                kid: kid.clone(),
                ciphertext: ciphertext.clone()
            }
        )
        .await,
        SendResult::Sent
    );
    // The chat socket cannot send what the game socket sends.
    assert_eq!(
        chat.send(
            bob(),
            Payload::Sealed {
                kid: kid.clone(),
                ciphertext: ciphertext.clone()
            }
        )
        .await,
        SendResult::Rejected(RejectReason::Role)
    );
    let sent = apns.requests();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].header("apns-collapse-id"), Some("game"));
    assert_eq!(
        sent[1].json(),
        serde_json::json!({
            "aps": { "alert": { "body": "Game update" }, "sound": "default", "mutable-content": 1 },
            "k": URL_SAFE_NO_PAD.encode(&kid),
            "e": URL_SAFE_NO_PAD.encode(&ciphertext),
        })
    );

    let _ = stop.send(());
    server.await.expect("join").expect("serve");
}

// spec: push-notifier/the-notifier-never-learns-why
#[tokio::test]
async fn a_request_carries_only_a_token_and_a_payload() {
    // Destructured with no `..`: a field added to SendRequest stops this test
    // from compiling.
    let request = notifier::pb::SendRequest {
        target: crate::support::token(notifier::pb::PushPlatform::Apns, crate::support::BOB_PHONE),
        payload: Some(notifier::pb::send_request::Payload::Wake(
            notifier::pb::WakePayload { queued: 1 },
        )),
    };
    let notifier::pb::SendRequest { target, payload } = request;
    let notifier::pb::Target { to } = target.expect("target");
    assert!(matches!(to, Some(notifier::pb::target::To::Token(_))));
    let Some(notifier::pb::send_request::Payload::Wake(notifier::pb::WakePayload { queued })) =
        payload
    else {
        panic!("a wake")
    };
    assert_eq!(queued, 1);

    // What reaches delivery over a real socket is the token and the payload.
    let fake = FakeDeliver::new(push::Delivery::Sent);
    let core = Arc::new(Core::new(fake.clone(), Duration::from_secs(60)).expect("core"));
    let run = tempfile::tempdir().expect("run dir");
    let path = run.path().join("chat.sock");
    let sockets = vec![(Role::Chat, bind(&path).expect("bind"))];
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve(sockets, core, async move {
        let _ = stopped.await;
    }));
    assert_eq!(
        LocalSocketNotifier::new(&path)
            .send(bob(), Payload::Wake { queued: 1 })
            .await,
        SendResult::Sent
    );
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0.token, apns_token(0x0b));
    assert_eq!(calls[0].1, Payload::Wake { queued: 1 });
    let _ = stop.send(());
    server.await.expect("join").expect("serve");
}

/// The process's listening TCP/UDP sockets, as `lsof` (macOS) or `/proc`
/// (Linux) reports them.
fn inet_listeners(pid: u32) -> Vec<String> {
    if cfg!(target_os = "linux") {
        let mut inodes = Vec::new();
        for fd in std::fs::read_dir(format!("/proc/{pid}/fd"))
            .expect("fds")
            .flatten()
        {
            if let Ok(link) = std::fs::read_link(fd.path()) {
                let link = link.to_string_lossy().into_owned();
                if let Some(inode) = link
                    .strip_prefix("socket:[")
                    .and_then(|l| l.strip_suffix(']'))
                {
                    inodes.push(inode.to_owned());
                }
            }
        }
        let mut found = Vec::new();
        for table in ["tcp", "tcp6", "udp", "udp6"] {
            let text =
                std::fs::read_to_string(format!("/proc/{pid}/net/{table}")).unwrap_or_default();
            for line in text.lines().skip(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() > 9 && inodes.iter().any(|i| i == cols[9]) {
                    found.push(format!("{table} {line}"));
                }
            }
        }
        found
    } else {
        let out = Command::new("lsof")
            .args(["-nP", "-a", "-p", &pid.to_string(), "-i"])
            .output()
            .expect("lsof");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect()
    }
}

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// spec: push-notifier/one-send-call-over-local-sockets
#[tokio::test]
async fn the_daemon_listens_on_its_unix_sockets_only_and_stops_on_sigterm() {
    let root = tempfile::tempdir().expect("root");
    let config = root.path().join("push.toml");
    // No credentials folder: every platform answers NO_CREDENTIALS, so nothing
    // leaves the machine.
    std::fs::write(
        &config,
        "credentials_dir = \"creds\"\napns_team_id = \"XMVHK3YASX\"\napns_topic = \"com.purplechaamba.vyajena\"\nchat_socket = \"chat.sock\"\ngame_socket = \"game.sock\"\n",
    )
    .expect("config");
    let mut daemon = Daemon(
        Command::new(env!("CARGO_BIN_EXE_vyajena-notify"))
            .arg("--config")
            .arg(&config)
            .spawn()
            .expect("spawn"),
    );
    let chat = root.path().join("chat.sock");
    wait_for(&chat).await;
    wait_for(&root.path().join("game.sock")).await;
    assert_eq!(
        LocalSocketNotifier::new(&chat)
            .send(bob(), Payload::Wake { queued: 1 })
            .await,
        SendResult::Rejected(RejectReason::NoCredentials)
    );
    let listeners = inet_listeners(daemon.0.id());
    assert!(listeners.is_empty(), "{listeners:?}");

    let status = Command::new("kill")
        .args(["-TERM", &daemon.0.id().to_string()])
        .status()
        .expect("kill");
    assert!(status.success());
    for _ in 0..500 {
        if let Some(exit) = daemon.0.try_wait().expect("wait") {
            assert!(exit.success(), "{exit:?}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the daemon did not stop on SIGTERM");
}
