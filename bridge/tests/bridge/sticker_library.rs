//! The sticker library through the bridge (change `sticker-library`): Dart saves
//! a cutout to the device-local library, lists it, and re-sends it as an ordinary
//! transparent `Image` with no re-encode. The library never leaves the device.

use crate::support::Check;
use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use bridge::api::types::{ChatBody, ChatMessage, CoreEvent, SendState, StickerSource};
use image::ImageFormat;

/// An opaque coloured disc in a transparent `edge`×`edge` RGBA canvas (R,G,B,A,
/// stride `edge`×4), as a platform `SegmentationSource` hands the bridge.
fn cutout(edge: u32) -> Vec<u8> {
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
    pixels
}

async fn wait_image(device: &mut Device) -> ChatMessage {
    match device
        .wait_event("an image message", |e| {
            matches!(e, CoreEvent::Message { message }
                if matches!(message.body, ChatBody::Image { .. }))
        })
        .await
    {
        CoreEvent::Message { message } => message,
        _ => unreachable!(),
    }
}

fn is_transparent_webp(bytes: &[u8]) -> bool {
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WEBP");
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::WebP)
        .check("decode")
        .to_rgba8();
    decoded.pixels().any(|px| px[3] < 20) && decoded.pixels().any(|px| px[3] > 200)
}

// spec: sticker-library/saved-sticker-library
// spec: sticker-library/a-saved-sticker-is-still-an-ordinary-image
#[tokio::test(flavor = "multi_thread")]
async fn save_list_and_reuse_a_sticker_through_the_bridge() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    for device in [&alice, &bob] {
        device
            .wait_until("both users in the group", |c| {
                c.members().is_ok_and(|m| {
                    m.iter().any(|d| d.user == user("alice"))
                        && m.iter().any(|d| d.user == user("bob"))
                })
            })
            .await;
    }

    let edge = 400;
    let id = alice
        .core
        .save_sticker_cutout(StickerSource::IosVision, cutout(edge), edge, edge, None)
        .await
        .check("save cutout");
    let saved = alice.core.saved_stickers().await.check("list");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id, id);

    // Fetch the stored WebP by id: transparent.
    let stored = alice.core.saved_sticker_image(id).await.check("image");
    assert!(is_transparent_webp(&stored));

    // Reuse it: goes out as one ordinary image blob, no re-encode.
    let msg = alice
        .core
        .send_saved_sticker_in(0, id)
        .await
        .check("send saved");
    alice
        .wait_event("accepted", |e| {
            matches!(e, CoreEvent::SendStatus { id: i, status: SendState::Accepted } if *i == msg)
        })
        .await;
    assert_eq!(server.blobs().len(), 1);

    let received = wait_image(&mut bob).await;
    let bytes = bob.core.download_image(received.id).await.check("download");
    assert!(is_transparent_webp(&bytes));

    // Delete empties the library.
    alice.core.delete_saved_sticker(id).await.check("delete");
    assert!(alice.core.saved_stickers().await.check("list").is_empty());
}
