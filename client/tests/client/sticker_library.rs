//! The device-local sticker library end to end against the real server (change
//! `sticker-library`): save a cutout, reuse it without re-encoding (it goes out
//! as an ordinary transparent `Image`), save a received sticker, manage the
//! library. The library never leaves the device; only a send or export does.

use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::media::{RgbaCutout, SegmentationSource};
use client::{Event, MessageBody, MessageId, SendStatus};
use image::ImageFormat;

/// The admin, Alice and Bob, all in the group and seeing each other.
async fn chat(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [
        device::member(&admin),
        device::member(&alice),
        device::member(&bob),
    ];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    (admin, alice, bob)
}

/// An opaque coloured disc in a mostly-transparent `edge`×`edge` RGBA canvas,
/// straight alpha, R,G,B,A, stride `edge`×4 — what a `SegmentationSource` hands
/// the core. Different `edge`s encode to different bytes (distinct content hash).
fn sticker_cutout(edge: u32) -> RgbaCutout {
    let (c, r) = (edge as f32 / 2.0, edge as f32 / 2.0 * 0.6);
    let mut pixels = vec![0u8; (edge * edge * 4) as usize];
    for y in 0..edge {
        for x in 0..edge {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            if dx * dx + dy * dy <= r * r {
                let i = ((y * edge + x) * 4) as usize;
                pixels[i] = 30;
                pixels[i + 1] = 160;
                pixels[i + 2] = 220;
                pixels[i + 3] = 255;
            }
        }
    }
    RgbaCutout {
        source: SegmentationSource::IosVision,
        width: edge,
        height: edge,
        pixels,
    }
}

async fn wait_accepted(device: &mut Device, id: MessageId) {
    device
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

async fn wait_image(device: &mut Device) -> client::Message {
    match device
        .wait_event(
            "an image message",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Image(_))),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

fn is_transparent_webp(webp: &[u8]) -> bool {
    let decoded = image::load_from_memory_with_format(webp, ImageFormat::WebP)
        .check("decode webp")
        .to_rgba8();
    decoded.pixels().any(|px| px[3] < 20) && decoded.pixels().any(|px| px[3] > 200)
}

// spec: sticker-library/saved-sticker-library
// spec: sticker-library/a-saved-sticker-is-still-an-ordinary-image
#[tokio::test(flavor = "multi_thread")]
async fn save_a_cutout_then_reuse_it_as_an_ordinary_image() {
    let server = TestServer::start().await;
    let (_admin, mut alice, mut bob) = chat(&server).await;

    // Save a cutout to the library; it lists once.
    let sticker = alice
        .client
        .save_sticker_cutout(sticker_cutout(400), None)
        .await
        .check("save cutout");
    assert_eq!(
        alice.client.list_saved_stickers().await.check("list").len(),
        1
    );

    // Saving the same bytes again is deduplicated: same id, still one sticker.
    let again = alice
        .client
        .save_sticker_cutout(sticker_cutout(400), None)
        .await
        .check("save again");
    assert_eq!(again, sticker);
    assert_eq!(
        alice.client.list_saved_stickers().await.check("list").len(),
        1
    );

    // Reuse it: it goes out as one ordinary image blob (upload-then-send), with
    // no re-cutout or re-encode.
    let id = alice
        .client
        .send_saved_sticker(sticker)
        .await
        .check("send saved");
    wait_accepted(&mut alice, id).await;
    assert_eq!(server.blobs().len(), 1);

    // Bob — who knows nothing of the library — receives a plain transparent image.
    let received = wait_image(&mut bob).await;
    let webp = bob
        .client
        .download_image(received.id)
        .await
        .check("download");
    assert!(
        is_transparent_webp(&webp),
        "the reused sticker is transparent"
    );

    // Delete it: the library empties, and the message Bob got is untouched.
    alice
        .client
        .delete_saved_sticker(sticker)
        .await
        .check("delete");
    assert!(
        alice
            .client
            .list_saved_stickers()
            .await
            .check("list")
            .is_empty()
    );
}

// spec: sticker-library/saved-sticker-library
#[tokio::test(flavor = "multi_thread")]
async fn reorder_puts_a_sticker_to_the_front() {
    let server = TestServer::start().await;
    let (_admin, alice, _bob) = chat(&server).await;

    let first = alice
        .client
        .save_sticker_cutout(sticker_cutout(400), None)
        .await
        .check("save first");
    let second = alice
        .client
        .save_sticker_cutout(sticker_cutout(300), None)
        .await
        .check("save second");

    // Newest first.
    let order: Vec<i64> = alice
        .client
        .list_saved_stickers()
        .await
        .check("list")
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(order, vec![second, first]);

    // Reorder to put the first one in front.
    alice
        .client
        .reorder_saved_stickers(vec![first, second])
        .await
        .check("reorder");
    let order: Vec<i64> = alice
        .client
        .list_saved_stickers()
        .await
        .check("list")
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(order, vec![first, second]);
}

// spec: sticker-library/save-a-sticker
// spec: sticker-library/the-library-stays-on-the-device
#[tokio::test(flavor = "multi_thread")]
async fn save_a_received_sticker_keeps_an_independent_copy() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = chat(&server).await;

    // Alice sends a sticker; Bob receives it.
    alice
        .client
        .send_sticker(sticker_cutout(360))
        .await
        .check("send sticker");
    let received = wait_image(&mut bob).await;

    // Bob saves it to his own library from the message.
    let saved = bob
        .client
        .save_sticker_from_message(received.id)
        .await
        .check("save from message");
    assert_eq!(
        bob.client.list_saved_stickers().await.check("list").len(),
        1
    );

    // The saved copy is an independent, transparent WebP Bob can fetch by id.
    let webp = bob
        .client
        .saved_sticker_webp(saved)
        .await
        .check("saved webp");
    assert!(
        is_transparent_webp(&webp),
        "the saved sticker is transparent"
    );
}
