//! The host side of the app's integration test for a refused stranger (change
//! `invite-proof`), started by `app/integration_test/run.sh <device> stranger`.
//!
//! What it does, with the app (somebody who calls themselves Bob) on the other
//! side:
//!
//! 1. registers the admin, creates the group and an invite for `bob`, takes the
//!    invite secret and the owner out of it, as a host would that only knows the
//!    code from its database, and writes that to `$VYAJENA_PEER_DIR/invite.txt`;
//! 2. waits until the app's phone is listed as waiting without a proof, and
//!    checks for a while that nobody added it;
//! 3. refuses it, which removes the user, and writes `done`.

mod support;

use std::time::Duration;

use bridge::api::text::INVITE_PREFIX;
use bridge::api::types::WaitingReasonView;
use client::identity::Invite;
use client::identity::payload::{from_text, to_text};
use support::Check;
use support::device::{Device, user};
use support::server::ADMIN;

/// How long the peer waits for the app: building and installing the app
/// on a simulator takes minutes.
const APP_WAIT: Duration = Duration::from_secs(15 * 60);

/// How long the stranger stays on the waiting screen before the refusal.
const LEFT_WAITING: Duration = Duration::from_secs(15);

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

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the host side of app/integration_test; run by app/integration_test/run.sh"]
async fn app_peer_stranger() {
    support::init_logging();
    let bootstrap = env("VYAJENA_PEER_BOOTSTRAP");
    let out = std::path::PathBuf::from(env("VYAJENA_PEER_DIR"));

    let mut admin = Device::on_system_clock().await;
    let id = admin.core.register(bootstrap).await.check("register admin");
    assert_eq!(id, user(ADMIN));
    admin.core.start().await.check("start admin");
    admin.wait_connected().await;
    admin.core.create_group().await.check("create group");
    let real = admin
        .core
        .create_invite("bob".to_owned())
        .await
        .check("create invite")
        .text
        .check("invite text");
    let payload = real.strip_prefix(INVITE_PREFIX).check("the invite prefix");
    let mut known_to_the_host =
        Invite::decode(&from_text(payload).check("text")).check("an invite");
    known_to_the_host.secret = None;
    known_to_the_host.owner = None;
    publish(
        &out.join("invite.txt"),
        &to_text(&known_to_the_host.encode()),
    );

    admin
        .wait_until_for("the stranger waits", APP_WAIT, |c| {
            c.waiting_people().is_ok_and(|waiting| {
                waiting
                    .iter()
                    .any(|w| w.user == user("bob") && w.reason == WaitingReasonView::NoProof)
            })
        })
        .await;
    tokio::time::sleep(LEFT_WAITING).await;
    assert!(
        admin
            .core
            .members()
            .check("members")
            .iter()
            .all(|member| member.user != user("bob")),
        "nobody added the stranger"
    );
    admin
        .core
        .refuse_waiting(user("bob"))
        .await
        .check("refuse the stranger");
    publish(&out.join("done"), "done");
}
