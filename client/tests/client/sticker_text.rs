//! Text drawn into stickers and their smaller limits (change `sticker-text-sound`).

use crate::support::Check;
use crate::support::device::{self, member};
use crate::support::server::TestServer;
use client::media::encode::{encode, encode_cutout, thumbhash_is_transparent, webp_size};
use client::media::sticker::{encode_import, text_of, within_limits};
use client::media::video_sticker::encode_frames;
use client::media::{
    EncodedImage, ImageError, RgbaCutout, RgbaFrames, SegmentationSource, TextLayer,
};
use client::{ChatId, Event, MessageBody};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use protocol::photo_sticker::{MAX_BYTES, MAX_EDGE};
use protocol::video_sticker;
use std::io::Cursor;

const BLUE: Rgba<u8> = Rgba([30, 60, 200, 255]);
const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// A blue subject that fills `width`×`height`.
fn subject(width: u32, height: u32) -> RgbaCutout {
    RgbaCutout {
        source: SegmentationSource::IosVision,
        width,
        height,
        pixels: RgbaImage::from_pixel(width, height, BLUE).into_raw(),
    }
}

/// A layer whose "text" is a white bar over the lowest tenth.
fn bar(edge: u32, words: &str) -> TextLayer {
    let layer = RgbaImage::from_fn(edge, edge, |_, y| {
        if y >= edge * 9 / 10 {
            WHITE
        } else {
            Rgba([0; 4])
        }
    });
    TextLayer {
        edge,
        pixels: layer.into_raw(),
        words: words.to_owned(),
    }
}

/// `count` blue frames in which one square moves: equal frames are stored once.
fn clip(edge: u32, count: u32) -> RgbaFrames {
    let pixels = (0..count)
        .flat_map(|frame| {
            RgbaImage::from_fn(edge, edge, |x, y| {
                let left = 60 + frame * 10;
                if (left..left + 20).contains(&x) && (90..110).contains(&y) {
                    Rgba([250, 210, 40, 255])
                } else {
                    BLUE
                }
            })
            .into_raw()
        })
        .collect();
    RgbaFrames { edge, pixels }
}

fn decoded(webp: &[u8]) -> RgbaImage {
    image::load_from_memory_with_format(webp, ImageFormat::WebP)
        .expect("decode")
        .to_rgba8()
}

fn is_white(pixel: &Rgba<u8>) -> bool {
    pixel.0.iter().all(|c| *c > 220)
}

fn png(image: RgbaImage) -> Vec<u8> {
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("png");
    png
}

/// `webp` with a block of `data` added at its end.
fn with_block(webp: &[u8], name: &[u8; 4], len: u32, data: &[u8]) -> Vec<u8> {
    let mut out = webp.to_vec();
    out.extend(name);
    out.extend(len.to_le_bytes());
    out.extend(data);
    let size = u32::try_from(out.len() - 8).expect("small");
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

// spec: photo-sticker/text-drawn-into-a-sticker
#[test]
fn text_is_part_of_the_picture_at_the_size_it_was_laid_out() {
    // A small, wide subject: the square around it has room above and below.
    let sticker =
        encode_cutout(&subject(100, 50), Some(&bar(MAX_EDGE, "Good night"))).expect("encode");
    let picture = decoded(&sticker.webp);
    assert_eq!(picture.width(), MAX_EDGE, "the subject grows to the layer");
    assert_eq!(
        picture.height(),
        MAX_EDGE * 3 / 4,
        "nothing is above the subject, so that part is cut away"
    );
    let bottom = picture.height() - 10;
    assert!(is_white(picture.get_pixel(256, bottom)));
    assert!(picture.get_pixel(256, 100)[2] > 150, "the subject");
    assert_eq!(text_of(&sticker.webp).as_deref(), Some("Good night"));
    assert_eq!(
        webp_size(&sticker.webp),
        Some((sticker.width, sticker.height))
    );

    // A picture without any transparency has no room for text in its file at first.
    let full = encode_cutout(&subject(300, 300), Some(&bar(MAX_EDGE, "Hi"))).expect("encode");
    assert_eq!(text_of(&full.webp).as_deref(), Some("Hi"));
    assert_eq!(decoded(&full.webp).dimensions(), (MAX_EDGE, MAX_EDGE));
}

// spec: client-runtime/sticker-layers-and-blocks
#[test]
fn text_is_on_every_frame_and_over_the_round_corners() {
    let edge = 200;
    let sticker = encode_frames(&clip(edge, 6), Some(&bar(edge, "ശുഭരാത്രി")), None).expect("encode");
    let anim = webp::AnimDecoder::new(&sticker.webp)
        .decode()
        .expect("decode");
    assert_eq!(anim.len(), 6);
    for i in 0..anim.len() {
        let frame = anim.get_frame(i).expect("a frame").get_image().to_vec();
        let picture = RgbaImage::from_raw(edge, edge, frame).expect("whole");
        assert!(is_white(picture.get_pixel(100, 192)));
        assert!(is_white(picture.get_pixel(3, 192)), "over the corner");
        assert_eq!(picture.get_pixel(2, 2)[3], 0, "the upper corner is round");
    }
    assert!(thumbhash_is_transparent(&sticker.thumbhash));
    assert_eq!(text_of(&sticker.webp).as_deref(), Some("ശുഭരാത്രി"));
}

// spec: client-runtime/sticker-layers-and-blocks
#[test]
fn a_bad_layer_is_refused() {
    let mut short = bar(64, "hi");
    short.pixels.pop();
    let too_long = "a".repeat(61);
    for layer in [
        short,
        bar(64, " "),
        bar(64, &too_long),
        bar(MAX_EDGE + 1, "hi"),
    ] {
        assert_eq!(
            encode_cutout(&subject(64, 64), Some(&layer)),
            Err(ImageError::BadText)
        );
    }
    let frames = RgbaFrames {
        edge: 64,
        pixels: vec![255; 64 * 64 * 4],
    };
    assert_eq!(
        encode_frames(&frames, Some(&bar(32, "hi")), None),
        Err(ImageError::BadText),
        "the layer has another size than the frames"
    );
}

// spec: photo-sticker/text-drawn-into-a-sticker
#[test]
fn stored_text_that_is_not_ours_is_ignored() {
    let plain = encode_cutout(
        &RgbaCutout {
            pixels: {
                let mut subject = RgbaImage::from_pixel(64, 64, BLUE);
                subject.put_pixel(0, 5, Rgba([0; 4]));
                subject.into_raw()
            },
            ..subject(64, 64)
        },
        None,
    )
    .expect("encode")
    .webp;
    assert_eq!(text_of(&plain), None);
    let good = with_block(&plain, b"vyTX", 2, b"hi");
    assert_eq!(text_of(&good).as_deref(), Some("hi"));
    let after_another = with_block(&with_block(&plain, b"ABCD", 3, b"xyz\0"), b"vyTX", 2, b"hi");
    assert_eq!(text_of(&after_another).as_deref(), Some("hi"));

    let long = "a".repeat(300);
    for (len, data) in [
        (2, &[0xff, 0xfe][..]),
        (300, long.as_bytes()),
        (3, b"a\nb\0"),
        (200, b"cut off"),
        (u32::MAX, b"hi"),
        (0, b""),
    ] {
        assert_eq!(text_of(&with_block(&plain, b"vyTX", len, data)), None);
    }
    for cut in [0, 4, 12, 15, 21] {
        assert_eq!(text_of(&good[..cut]), None);
    }
}

// spec: photo-sticker/sticker-limits
#[test]
fn an_import_is_small_and_gets_round_corners_only_when_it_has_no_transparency() {
    for (width, height) in [(1600, 1600), (1600, 900), (700, 2000), (3000, 500)] {
        let photo = RgbaImage::from_fn(width, height, |x, y| {
            Rgba([(x / 8) as u8, (y / 8) as u8, 90, 255])
        });
        let sticker = encode_import(&png(photo)).expect("import");
        assert_eq!(sticker.width.max(sticker.height), MAX_EDGE);
        assert!(sticker.webp.len() <= MAX_BYTES);
        assert!(
            thumbhash_is_transparent(&sticker.thumbhash),
            "{width}x{height} is drawn as a sticker"
        );
        let picture = decoded(&sticker.webp);
        assert_eq!(picture.get_pixel(0, 0)[3], 0);
        assert_eq!(
            picture.get_pixel(sticker.width / 2, sticker.height / 2)[3],
            255
        );
    }

    let mut cut_out = RgbaImage::new(300, 300);
    for (x, y, pixel) in cut_out.enumerate_pixels_mut() {
        if x >= 100 || y >= 200 {
            *pixel = BLUE;
        }
    }
    let kept = decoded(&encode_import(&png(cut_out)).expect("import").webp);
    assert_eq!(kept.dimensions(), (300, 300));
    assert_eq!(kept.get_pixel(299, 299)[3], 255, "its corner stays");
}

// spec: photo-sticker/sticker-limits
#[test]
fn a_large_sticker_from_a_chat_is_kept_smaller_with_its_text() {
    let mut old = RgbaImage::from_pixel(1500, 1000, BLUE);
    for (x, y, pixel) in old.enumerate_pixels_mut() {
        if x < 500 && y < 500 {
            *pixel = Rgba([0; 4]);
        }
    }
    let mut old = encode(&png(old)).expect("as older versions sent it");
    assert_eq!(old.width, 1500);
    old.webp = with_block(&old.webp, b"vyTX", 2, b"hi");
    let kept = within_limits(old).expect("keep");
    assert_eq!((kept.width, kept.height), (MAX_EDGE, 341));
    assert_eq!(decoded(&kept.webp).get_pixel(20, 20)[3], 0);
    assert_eq!(text_of(&kept.webp).as_deref(), Some("hi"));

    let small = encode_cutout(&subject(200, 100), Some(&bar(MAX_EDGE, "hi"))).expect("encode");
    assert_eq!(within_limits(small.clone()).expect("keep"), small);
}

// spec: photo-sticker/sticker-limits
#[test]
fn an_animated_sticker_from_a_chat_is_kept_as_it_is() {
    let made = encode_frames(&clip(video_sticker::MAX_EDGE, 3), None, None).expect("encode");
    let other = EncodedImage {
        width: 2048,
        height: 2048,
        ..made
    };
    assert!(within_limits(other.clone()).expect("keep") == other);
}

// spec: photo-sticker/text-drawn-into-a-sticker
// spec: photo-sticker/stickers-have-no-caption
#[tokio::test(flavor = "multi_thread")]
async fn bob_gets_the_text_in_the_picture_and_no_caption() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    alice
        .client
        .send_sticker_in(
            ChatId::MAIN,
            subject(300, 300),
            Some(bar(MAX_EDGE, "Good night")),
        )
        .await
        .check("send_sticker_in");
    let event = bob
        .wait_event(
            "the sticker",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Image(_))),
        )
        .await;
    let Event::Message(message) = event else {
        unreachable!()
    };
    let MessageBody::Image(image) = message.body else {
        unreachable!()
    };
    assert_eq!(image.caption, None);
    let webp = bob
        .client
        .download_image(message.id)
        .await
        .check("download");
    assert_eq!(text_of(&webp).as_deref(), Some("Good night"));
    assert!(is_white(decoded(&webp).get_pixel(256, 500)));
}
