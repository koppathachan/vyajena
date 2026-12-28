//! The host side of the app's quiet-devices scenario (change
//! `quiet-devices-self-rejoin` task 7.7): the phones of the admin, Carol and Dan,
//! driven through the bridge's `Core` against the temp server that
//! `app/integration_test/run.sh <device> quiet` starts, where a device is quiet
//! after seconds. It is ignored by `cargo test`.
//!
//! What it does, with the app (Bob) on the other side:
//!
//! 1. invites Carol and Dan, whose phones join, and Bob, whose phone it adds;
//!    says "before" in the lobby, and Carol's phone leaves for good;
//! 2. waits until Bob's phone, now offline, is paused, says "while away", which
//!    Dan reads, and goes offline with Dan, so nobody is there to help Bob back;
//! 3. comes back for Bob's "I am back", which nobody was asked about, makes Bob a
//!    server admin and turns the return setting off;
//! 4. waits until Bob evicted Carol's phone and Carol is out, then writes `done`.

mod support;

use std::time::Duration;

use bridge::api::types::{ChatBody, CoreEvent, SendState};
use support::Check;
use support::device::{Device, user};
use support::server::ADMIN;

/// How long the peer waits for the app: building and installing the app
/// on a simulator takes minutes.
const APP_WAIT: Duration = Duration::from_secs(15 * 60);

/// How long nobody is online: Bob's phone comes back meanwhile. Less than the
/// scenario's `inactivity_timeout`, so Bob's phone pauses neither.
const ADMIN_AWAY: Duration = Duration::from_secs(17);

/// The lobby's chat id.
const LOBBY: i64 = 0;

fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} is not set (run app/integration_test/run.sh)"))
}

/// Writes `text` to `path` in one step (the script polls for the file).
fn publish(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).check("write");
    std::fs::rename(&tmp, path).check("rename");
}

async fn invite(admin: &Device, username: &str) -> String {
    let invite = admin.core.create_invite(username.to_owned()).await;
    invite.check("create invite").text.check("invite text")
}

async fn joined(admin: &Device, username: &str) -> Device {
    let text = invite(admin, username).await;
    let mut device = Device::on_system_clock().await;
    device.core.register(text).await.check("register");
    device.core.start().await.check("start");
    device
        .wait_event("in the group", |e| matches!(e, CoreEvent::JoinedGroup))
        .await;
    device
}

async fn say(admin: &mut Device, text: &str) {
    let sent = admin.core.send_text(text.to_owned()).check("send");
    admin
        .wait_event("the message accepted", |e| {
            matches!(e, CoreEvent::SendStatus { id, status: SendState::Accepted } if *id == sent)
        })
        .await;
}

async fn wait_away(admin: &Device, username: &str, is_away: bool) {
    let wanted = user(username);
    admin
        .wait_until_for(&format!("{username} away: {is_away}"), APP_WAIT, |c| {
            c.away_members(LOBBY)
                .is_ok_and(|away| away.contains(&wanted) == is_away)
        })
        .await;
}

// spec: device-pause/a-quiet-device-is-paused
// spec: device-pause/evict-a-device
// spec: self-rejoin/a-device-returns-without-help
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the host side of app/integration_test; run by app/integration_test/run.sh"]
async fn app_peer_quiet() {
    support::init_logging();
    let bootstrap = env("VYAJENA_PEER_BOOTSTRAP");
    let out = std::path::PathBuf::from(env("VYAJENA_PEER_DIR"));

    let mut admin = Device::on_system_clock().await;
    let id = admin.core.register(bootstrap).await.check("register admin");
    assert_eq!(id, user(ADMIN));
    admin.core.start().await.check("start admin");
    admin.wait_connected().await;
    admin.core.create_group().await.check("create group");
    let mut carol = joined(&admin, "carol").await;
    let dan = joined(&admin, "dan").await;
    publish(&out.join("invite.txt"), &invite(&admin, "bob").await);
    eprintln!("app_peer_quiet: invite for bob written; waiting for the app");

    admin
        .wait_until_for("bob's phone added", APP_WAIT, |c| {
            c.members()
                .is_ok_and(|m| m.iter().any(|d| d.user == user("bob")))
        })
        .await;
    say(&mut admin, "before").await;
    carol.core.stop();

    wait_away(&admin, "bob", true).await;
    wait_away(&admin, "carol", true).await;
    say(&mut admin, "while away").await;
    admin.core.stop();
    dan.core.stop();
    eprintln!("app_peer_quiet: bob's phone is paused; nobody is online");

    tokio::time::sleep(ADMIN_AWAY).await;
    dan.core.start().await.check("start dan again");
    admin.core.start().await.check("start admin again");
    admin
        .wait_event_for("bob's \"I am back\"", APP_WAIT, |e| {
            matches!(e, CoreEvent::Message { message }
                if message.sender == user("bob")
                    && message.body == ChatBody::Text { text: "I am back".to_owned() })
        })
        .await;
    wait_away(&admin, "bob", false).await;
    assert!(
        !admin
            .events()
            .iter()
            .any(|e| matches!(e, CoreEvent::ReaddPrompt { .. })),
        "a person was asked about bob's phone"
    );
    admin
        .core
        .promote_server_admin(user("bob"))
        .await
        .check("promote bob");
    admin
        .core
        .set_auto_return(LOBBY, false)
        .await
        .check("turn the return setting off");
    say(&mut admin, "you are an admin now").await;
    eprintln!("app_peer_quiet: bob is back and a server admin");

    wait_away(&admin, "carol", false).await;
    carol.core.start().await.check("start carol again");
    carol
        .wait_event("carol's phone is out", |e| matches!(e, CoreEvent::Removed))
        .await;
    publish(&out.join("done"), "done");
}
