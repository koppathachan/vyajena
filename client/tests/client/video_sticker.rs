//! Video stickers (change `video-stickers`): the frames of a clip become one
//! animated WebP with transparent corners, which is sent, saved and sent again as
//! any other sticker.

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::media::encode::{thumbhash_is_transparent, webp_size};
use client::media::video_sticker::encode_frames;
use client::media::{ImageError, RgbaFrames};
use client::{ChatId, Event, ImageBody, MessageBody, MessageId, SendStatus};
use protocol::video_sticker::{MAX_BYTES, MAX_EDGE, MAX_FRAMES, SMALLER_EDGES};

/// `count` frames of a bright square that moves over a plain background.
fn clip(edge: u32, count: usize) -> RgbaFrames {
    let mut pixels = Vec::new();
    for frame in 0..count as u32 {
        let left = frame * edge / 48;
        for y in 0..edge {
            for x in 0..edge {
                let inside = (left..left + edge / 4).contains(&x) && y > edge / 2;
                pixels.extend(if inside {
                    [250, 210, 40, 255]
                } else {
                    [30, 90, 130, 255]
                });
            }
        }
    }
    RgbaFrames { edge, pixels }
}

/// `count` frames of noise with blocks of `block` pixels: the smaller, the worse
/// it compresses.
fn noise(edge: u32, count: usize, block: u32) -> RgbaFrames {
    let mut pixels = Vec::new();
    for frame in 0..count as u32 {
        for y in 0..edge {
            for x in 0..edge {
                let mut n = (x / block)
                    .wrapping_mul(73_856_093)
                    .wrapping_add((y / block).wrapping_mul(19_349_663))
                    .wrapping_add(frame.wrapping_mul(83_492_791));
                n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
                n ^= n >> 15;
                let [r, g, b, _] = n.to_le_bytes();
                pixels.extend([r, g, b, 255]);
            }
        }
    }
    RgbaFrames { edge, pixels }
}

fn frames_of(webp: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let decoded = webp::AnimDecoder::new(webp).decode().expect("decode");
    (0..decoded.len())
        .filter_map(|i| decoded.get_frame(i))
        .map(|f| (f.get_time_ms(), f.get_image().to_vec()))
        .collect()
}

// spec: client-runtime/video-sticker-encode
// spec: video-sticker/video-sticker-is-an-animated-image
#[test]
fn frames_become_a_loop_with_transparent_corners() {
    let sticker = encode_frames(&clip(MAX_EDGE, MAX_FRAMES), None, None).expect("encode");
    assert_eq!((sticker.width, sticker.height), (MAX_EDGE, MAX_EDGE));
    assert_eq!(webp_size(&sticker.webp), Some((MAX_EDGE, MAX_EDGE)));
    assert!(sticker.webp.len() <= MAX_BYTES);
    assert!(thumbhash_is_transparent(&sticker.thumbhash));

    let anim = sticker.webp.windows(4).position(|w| w == b"ANIM");
    let anim = anim.expect("an animation");
    assert_eq!(
        sticker.webp[anim + 12..anim + 14],
        [0, 0],
        "it loops without end"
    );

    let frames = frames_of(&sticker.webp);
    assert_eq!(frames.len(), MAX_FRAMES);
    let last = frames.last().expect("a frame").0;
    assert!((2_990..=3_000).contains(&last), "it lasts {last} ms");
    assert_ne!(frames[0].1, frames[20].1, "it moves");
    let edge = MAX_EDGE as usize;
    let alpha = |x: usize, y: usize| frames[20].1[(y * edge + x) * 4 + 3];
    for (x, y) in [(0, 0), (edge - 1, 0), (0, edge - 1), (edge - 1, edge - 1)] {
        assert_eq!(alpha(x, y), 0);
    }
    assert_eq!(alpha(edge / 2, 0), 255);
    assert_eq!(alpha(edge / 2, edge / 2), 255);
}

// spec: video-sticker/video-sticker-limits
#[test]
fn a_busy_clip_still_fits() {
    let busy = encode_frames(&noise(MAX_EDGE, MAX_FRAMES, 6), None, None).expect("encode");
    assert!(busy.webp.len() <= MAX_BYTES);
    assert!(
        SMALLER_EDGES.contains(&busy.width),
        "it needed a smaller size"
    );
    assert_eq!(frames_of(&busy.webp).len(), MAX_FRAMES);
}

// spec: video-sticker/video-sticker-limits
#[test]
fn a_clip_that_cannot_fit_is_refused() {
    assert_eq!(
        encode_frames(&noise(256, MAX_FRAMES, 1), None, None),
        Err(ImageError::TooLarge)
    );
}

// spec: video-sticker/video-sticker-limits
#[test]
fn frames_outside_the_limits_are_refused() {
    let mut cut_short = clip(16, 3);
    cut_short.pixels.pop();
    for bad in [
        clip(16, MAX_FRAMES + 1),
        clip(16, 0),
        clip(MAX_EDGE + 1, 1),
        cut_short,
        RgbaFrames {
            edge: 0,
            pixels: vec![0; 4],
        },
    ] {
        assert_eq!(
            encode_frames(&bad, None, None),
            Err(ImageError::BadFrames),
            "{bad:?}"
        );
    }
    assert!(encode_frames(&clip(16, 1), None, None).is_ok());
}

async fn wait_image(device: &mut Device, chat: ChatId) -> (MessageId, ImageBody) {
    let event = device
        .wait_event("an image message", |e| {
            matches!(e, Event::Message(m)
                if m.chat == chat && !m.outgoing && matches!(m.body, MessageBody::Image(_)))
        })
        .await;
    match event {
        Event::Message(m) => match m.body {
            MessageBody::Image(image) => (m.id, *image),
            _ => unreachable!(),
        },
        _ => unreachable!(),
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

// spec: video-sticker/video-sticker-is-an-animated-image
// spec: client-runtime/video-sticker-encode
#[tokio::test(flavor = "multi_thread")]
async fn bob_saves_a_video_sticker_and_sends_the_same_bytes_again() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }

    let frames = clip(160, 24);
    let saved = alice
        .client
        .save_video_sticker(frames.clone(), None, None)
        .await
        .check("save_video_sticker");
    let made = alice.client.saved_sticker_webp(saved).await.check("webp");
    let id = alice
        .client
        .send_video_sticker_in(ChatId::MAIN, frames, None, None)
        .await
        .check("send_video_sticker_in");
    wait_accepted(&mut alice, id).await;
    assert_eq!(server.blobs().len(), 1);

    let (received, image) = wait_image(&mut bob, ChatId::MAIN).await;
    assert!(thumbhash_is_transparent(&image.thumbhash));
    assert_eq!(image.caption, None);
    let kept = bob
        .client
        .save_sticker_from_message(received)
        .await
        .check("save_sticker_from_message");
    let kept_webp = bob.client.saved_sticker_webp(kept).await.check("webp");
    assert_eq!(kept_webp, made, "Bob keeps the bytes Alice made");

    let again = bob
        .client
        .send_saved_sticker(kept)
        .await
        .check("send_saved_sticker");
    wait_accepted(&mut bob, again).await;
    let (back, _) = wait_image(&mut alice, ChatId::MAIN).await;
    let webp = alice.client.download_image(back).await.check("download");
    assert_eq!(webp, made, "sent again as it is");
    assert_eq!(frames_of(&webp).len(), 24);
}
