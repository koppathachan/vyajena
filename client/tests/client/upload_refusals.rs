//! client-runtime: Refused uploads fail promptly (change
//! `fix-device-send-wedge`). A blob the server refuses with
//! `RESOURCE_EXHAUSTED` fails after a bounded number of tries with the
//! server's reason, instead of a 7-day hourglass; the chat goes on.

use std::io::Cursor;
use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::{Client, MessageBody, MessageId, SendStatus};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

fn picture() -> Vec<u8> {
    let image = RgbaImage::from_fn(64, 48, |x, y| Rgba([x as u8 * 3, y as u8 * 5, 90, 255]));
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .check("png");
    out
}

fn status(client: &Client, id: MessageId) -> Option<SendStatus> {
    client.message(id).ok().flatten().and_then(|m| m.status)
}

/// Waits up to `within` for `f` on `device`'s client.
async fn wait_long(device: &Device, what: &str, within: Duration, f: impl Fn(&Client) -> bool) {
    let deadline = tokio::time::Instant::now() + within;
    while !f(&device.client) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}; events: {:?}",
            device.events()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// spec: client-runtime/refused-uploads-fail-promptly
#[tokio::test(flavor = "multi_thread")]
async fn an_upload_limit_fails_the_picture_with_the_servers_reason() {
    // One upload an hour per device: Alice's second picture is refused with
    // RESOURCE_EXHAUSTED "too many uploads from this device".
    let server = TestServer::start_with("[limits]\nmax_uploads_per_device_per_hour = 1\n").await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    for d in [&admin, &alice] {
        d.wait_members(&[member(&admin), member(&alice)]).await;
    }
    let first = alice
        .client
        .send_image(&picture(), None, &[])
        .await
        .check("send_image");
    wait_long(
        &alice,
        "the first picture accepted",
        Duration::from_secs(20),
        |c| matches!(status(c, first), Some(SendStatus::Accepted)),
    )
    .await;
    let id = alice
        .client
        .send_image(&picture(), None, &[])
        .await
        .check("send_image");
    // Ten tries, 3 s apart: failed well within a minute, not in seven days.
    wait_long(&alice, "the picture failed", Duration::from_secs(60), |c| {
        matches!(status(c, id), Some(SendStatus::Failed { .. }))
    })
    .await;
    let Some(SendStatus::Failed { reason }) = status(&alice.client, id) else {
        unreachable!()
    };
    assert!(reason.contains("picture"), "{reason}");
    assert!(reason.contains("too many uploads"), "{reason}");
    assert_eq!(server.blobs().len(), 1, "only the first picture's blob");

    // The chat goes on behind it.
    let text = alice.client.send_text("still here").check("send");
    wait_long(&alice, "the text accepted", Duration::from_secs(20), |c| {
        matches!(status(c, text), Some(SendStatus::Accepted))
    })
    .await;
    wait_long(&admin, "the text arrives", Duration::from_secs(20), |c| {
        c.history(20).is_ok_and(|h| {
            h.iter()
                .any(|m| m.body == MessageBody::Text("still here".into()))
        })
    })
    .await;
}
