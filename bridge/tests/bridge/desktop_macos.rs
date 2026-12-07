//! desktop-macos (macOS Phase 1): the runtime invariants a desktop client must
//! hold, exercised through the bridge `Core` as the macOS app drives it —
//!   - a desktop joins only as a secondary device (never self-bootstraps),
//!   - it stays live by holding the stream open and catches up on reconnect
//!     with no push path,
//!   - the outbound video path is withheld, while video is still received.
//!
//! The server and the wire contract are unchanged; these only drive the core.

use crate::support::Check;
use crate::support::device::{self, Device, user};
use crate::support::server::{ADMIN, TestServer};
use bridge::api::error::CoreErrorKind;
use bridge::api::types::{ChatBody, ChatMessage, CoreEvent, SendState};

/// Bytes that look like a normalized MP4 (an `ftyp` box), as the native plugin
/// would hand the core; the core never demuxes it (as in `video.rs`).
fn mp4(len: usize) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0x18];
    out.extend_from_slice(b"ftyp");
    out.extend_from_slice(b"isomiso2avc1mp41");
    if len > out.len() {
        out.resize(len, 0xAB);
    }
    out
}

/// A first frame as RGBA for the ThumbHash.
fn frame(width: u32, height: u32) -> Vec<u8> {
    (0..(width * height))
        .flat_map(|i| {
            let v = (i % 255) as u8;
            [v, 255 - v, 64, 255]
        })
        .collect()
}

fn text_of(message: &ChatMessage) -> &str {
    match &message.body {
        ChatBody::Text { text } => text,
        _ => "<non-text>",
    }
}

fn history(device: &Device) -> Vec<String> {
    device
        .core
        .history(100)
        .check("history")
        .iter()
        .map(|m| text_of(m).to_owned())
        .collect()
}

async fn wait_text(device: &mut Device, text: &str) {
    device
        .wait_event(
            &format!("the message {text:?}"),
            |e| matches!(e, CoreEvent::Message { message } if text_of(message) == text),
        )
        .await;
}

async fn wait_video(device: &mut Device) -> ChatMessage {
    let event = device
        .wait_event("a video message", |e| {
            matches!(e, CoreEvent::Message { message }
                if matches!(message.body, ChatBody::Video { .. }))
        })
        .await;
    match event {
        CoreEvent::Message { message } => message,
        _ => unreachable!(),
    }
}

async fn wait_accepted(device: &mut Device, id: i64) {
    device
        .wait_event("accepted", |e| {
            matches!(e, CoreEvent::SendStatus { id: i, status: SendState::Accepted } if *i == id)
        })
        .await;
}

// spec: desktop-macos-runtime/desktop-joins-only-as-a-secondary-device
#[tokio::test(flavor = "multi_thread")]
async fn a_macos_device_joins_only_as_a_secondary_device() {
    let server = TestServer::start().await;
    // Alice's enrolled "phone".
    let phone = device::admin_with_group(&server).await;

    // A fresh desktop core has no identity and does not bootstrap on its own:
    // with no enrolled device of its user, it waits to be added.
    let mut mac = Device::new().await;
    assert!(
        mac.core.device_id().check("device id").is_none(),
        "a fresh desktop has no identity until it is linked — it must not self-bootstrap"
    );

    // It joins only through the existing device-add (link) flow, authored by the
    // already-enrolled phone — never by registering a new identity.
    let request = mac.core.link_request().await.check("link request");
    let approval = phone
        .core
        .approve_link(request)
        .await
        .check("phone approves");
    let id = mac
        .core
        .complete_link(approval)
        .await
        .check("complete link");
    assert_eq!(id, user(ADMIN), "the desktop joins as the same user");

    mac.core.start().await.check("start mac");
    mac.wait_event("joined", |e| matches!(e, CoreEvent::JoinedGroup))
        .await;

    // The phone (which authored the Add) now sees two devices for the one user,
    // under the unchanged commit-authority check.
    phone
        .wait_until("the user's two devices", |core| {
            core.members()
                .is_ok_and(|members| members.iter().filter(|m| m.user == user(ADMIN)).count() == 2)
        })
        .await;
    assert!(
        mac.core.device_id().check("device id").is_some(),
        "the desktop has an identity once linked"
    );
}

// spec: desktop-macos-runtime/persistent-connection-without-push
#[tokio::test(flavor = "multi_thread")]
async fn reconnect_sweeps_messages_missed_while_offline() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut mac = device::member_of_group(&admin, "mac").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    mac.wait_until("mac sees bob", |c| {
        c.members()
            .is_ok_and(|m| m.iter().any(|d| d.user == user("bob")))
    })
    .await;

    // The desktop loses its connection (a network drop). There is no push path
    // in v1 — recovery relies only on reconnect + sweep.
    mac.core.stop();

    // Bob sends while the desktop is offline; wait until they are on the server.
    let one = bob.core.send_text("one".to_owned()).check("send one");
    wait_accepted(&mut bob, one).await;
    let two = bob.core.send_text("two".to_owned()).check("send two");
    wait_accepted(&mut bob, two).await;

    // The desktop reconnects; the sweep catches up the two it missed, in order,
    // with none dropped.
    mac.core.start().await.check("reconnect");
    wait_text(&mut mac, "one").await;
    wait_text(&mut mac, "two").await;
    let seen = history(&mac);
    let one_at = seen.iter().position(|t| t == "one").check("saw one");
    let two_at = seen.iter().position(|t| t == "two").check("saw two");
    assert!(one_at < two_at, "messages arrive in order: {seen:?}");
}

// spec: desktop-macos-runtime/no-outbound-video-on-desktop-in-v1
#[tokio::test(flavor = "multi_thread")]
async fn desktop_withholds_video_send_but_still_receives_and_plays_video() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut mac = device::member_of_group(&admin, "mac").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    mac.wait_until("mac sees bob", |c| {
        c.members()
            .is_ok_and(|m| m.iter().any(|d| d.user == user("bob")))
    })
    .await;

    // Mark this core as the desktop client (the macOS app does this at startup).
    assert!(!mac.core.is_desktop());
    mac.core.set_desktop(true);
    assert!(mac.core.is_desktop());

    // The outbound video path is withheld in the core, and nothing is uploaded.
    let refused = mac
        .core
        .send_video(
            mp4(50_000),
            12_000,
            854,
            480,
            frame(16, 16),
            16,
            16,
            None,
            vec![],
        )
        .await;
    assert_eq!(
        refused.err().map(|e| e.kind),
        Some(CoreErrorKind::VideoUnsupported),
        "the desktop exposes no path to send a video"
    );
    assert!(server.blobs().is_empty(), "nothing was uploaded");

    // But the desktop receives and plays video others send (bob is not desktop).
    let sent = bob
        .core
        .send_video(
            mp4(80_000),
            9_000,
            640,
            480,
            frame(16, 16),
            16,
            16,
            None,
            vec![],
        )
        .await
        .check("bob sends a video");
    wait_accepted(&mut bob, sent).await;
    let received = wait_video(&mut mac).await;
    let path = mac
        .core
        .download_video(received.id)
        .await
        .check("the desktop downloads the clip");
    assert!(path.ends_with(".mp4"), "{path}");

    // Non-video sends are unaffected: text still goes out from the desktop.
    let hi = mac
        .core
        .send_text("hi from the mac".to_owned())
        .check("send text");
    wait_accepted(&mut mac, hi).await;
}
