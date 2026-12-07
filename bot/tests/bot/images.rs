//! native-clients: bots send and receive images as the core does.

use std::io::Cursor;

use bot::DEFAULT_TIMEOUT;
use client::{ChatId, MessageBody};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use crate::support::Check;
use crate::support::device::{self, Bot, member};
use crate::support::server::TestServer;

/// A picture as a PNG file, as a picker could hand it over.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let image = RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 120, 255])
    });
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .check("png");
    out
}

async fn pair(server: &TestServer) -> (Bot, Bot) {
    let admin = device::admin_with_group(server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&bob)];
    admin.wait_members(&everyone).await;
    bob.wait_members(&everyone).await;
    (admin, bob)
}

// spec: native-clients/bots-send-and-receive-images-as-the-core-does
#[tokio::test(flavor = "multi_thread")]
async fn image_round_trip_between_two_bots() {
    let server = TestServer::start().await;
    let (admin, mut bob) = pair(&server).await;

    let png = picture(64, 48);
    admin
        .driver
        .send_image(ChatId::MAIN, &png, Some("a sunset"))
        .await
        .check("send image");

    // The image arrives carrying its caption.
    let got = bob
        .driver
        .wait_message("a sunset", DEFAULT_TIMEOUT)
        .await
        .check("bob receives the image");
    assert!(
        matches!(got.body, MessageBody::Image(_)),
        "the received message is an image, got {:?}",
        got.body
    );

    // Bob downloads the decrypted bytes: a WebP (the core's image pipeline).
    let bytes = bob
        .driver
        .download_image(got.id)
        .await
        .check("download image");
    assert!(bytes.len() > 12, "the downloaded image has bytes");
    assert_eq!(&bytes[0..4], b"RIFF", "a WebP RIFF header");
    assert_eq!(&bytes[8..12], b"WEBP", "a WebP file");
}
