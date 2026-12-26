//! Sound inside video stickers (change `sticker-text-sound`): a block of the WebP that
//! survives saving and sending again, and is ignored when it is not a short sound.

use crate::audio_pipeline::wav;
use crate::support::Check;
use crate::support::device::{self, member};
use crate::support::server::TestServer;
use client::media::audio::{encode, encode_part, is_ogg_opus, ogg_opus_ms};
use client::media::encode::webp_size;
use client::media::sticker::{sound_of, text_of};
use client::media::video_sticker::encode_frames;
use client::media::{ImageError, RgbaFrames, TextLayer};
use client::{ChatId, Event, MessageBody, MessageId};
use protocol::video_sticker::{MAX_BYTES, MAX_EDGE, MAX_FRAMES, MAX_SOUND_BYTES};

/// `count` frames of coarse noise, which do not compress well.
fn noise(edge: u32, count: u32) -> RgbaFrames {
    let pixels = (0..count)
        .flat_map(|frame| {
            (0..edge * edge).flat_map(move |at| {
                let (x, y) = (at % edge / 6, at / edge / 6);
                let n = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                    .wrapping_add(frame.wrapping_mul(83_492_791))
                    .wrapping_mul(0x5bd1_e995);
                let [_, r, g, b] = n.to_le_bytes();
                [r, g, b, 255]
            })
        })
        .collect();
    RgbaFrames { edge, pixels }
}

/// `webp` with a sound block of `data`.
fn with_sound(webp: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = webp.to_vec();
    out.extend(b"vySN");
    out.extend(u32::try_from(data.len()).expect("small").to_le_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    let size = u32::try_from(out.len() - 8).expect("small");
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

// spec: video-sticker/sound-in-a-video-sticker
#[test]
fn sound_travels_in_the_file_beside_the_text() {
    let edge = 64;
    let text = TextLayer {
        edge,
        pixels: vec![0; (edge * edge * 4) as usize],
        words: "Hi".to_owned(),
    };
    let sticker =
        encode_frames(&noise(edge, 4), Some(&text), Some(&wav(3_000, 44_100, 2))).expect("encode");
    let sound = sound_of(&sticker.webp).expect("a sound");
    assert!(is_ogg_opus(sound));
    let ms = ogg_opus_ms(sound).expect("a length");
    assert!((2_990..=3_000).contains(&ms), "it lasts {ms} ms");
    assert_eq!(text_of(&sticker.webp).as_deref(), Some("Hi"));
    assert_eq!(webp_size(&sticker.webp), Some((edge, edge)));
    let frames = webp::AnimDecoder::new(&sticker.webp).decode();
    assert_eq!(frames.expect("other readers skip the block").len(), 4);

    let silent = encode_frames(&noise(edge, 4), None, None).expect("encode");
    assert_eq!(sound_of(&silent.webp), None);
}

// spec: video-sticker/sound-in-a-video-sticker
#[test]
fn a_part_of_a_clip_does_not_click_at_its_ends() {
    // A constant level: the hardest possible cut at both ends.
    let mut loud = wav(1_000, 48_000, 1);
    for sample in loud[44..].chunks_exact_mut(2) {
        sample.copy_from_slice(&20_000i16.to_le_bytes());
    }
    let steps = |ogg: &[u8]| {
        let mut reader = opus_pure::OggOpusReader::new(std::io::Cursor::new(ogg)).expect("ogg");
        let mut decoder = opus_pure::OpusDecoder::new(48_000, 1).expect("decoder");
        let mut heard = vec![0.0f32];
        let mut frame = vec![0.0f32; 5_760];
        for packet in reader.packets() {
            let n = decoder
                .decode(&packet.expect("packet").data, 5_760, &mut frame)
                .expect("decode");
            heard.extend(&frame[..n]);
        }
        heard
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0f32, f32::max)
    };
    let part = steps(&encode_part(&loud).expect("encode").ogg);
    let whole = steps(&encode(&loud).expect("encode").ogg);
    assert!(
        part < whole / 3.0,
        "a step of {part}, {whole} without the fade"
    );
}

// spec: video-sticker/video-sticker-limits
#[test]
fn the_sound_counts_towards_the_size() {
    let frames = noise(MAX_EDGE, MAX_FRAMES as u32);
    let sticker = encode_frames(&frames, None, Some(&wav(3_000, 48_000, 1))).expect("encode");
    assert!(sticker.webp.len() <= MAX_BYTES);
    assert!(sound_of(&sticker.webp).is_some());
}

// spec: video-sticker/video-sticker-limits
#[test]
fn a_sound_outside_the_limits_is_refused() {
    let frames = noise(16, 2);
    for bad in [wav(3_100, 48_000, 1), wav(0, 48_000, 1), b"RIFF".to_vec()] {
        assert_eq!(
            encode_frames(&frames, None, Some(&bad)),
            Err(ImageError::BadSound)
        );
    }
}

// spec: video-sticker/sound-in-a-video-sticker
#[test]
fn a_block_that_is_not_a_short_sound_is_ignored() {
    let moving = encode_frames(&noise(32, 3), None, None)
        .expect("encode")
        .webp;
    let good = encode(&wav(1_000, 48_000, 1)).expect("opus").ogg;
    assert_eq!(sound_of(&with_sound(&moving, &good)), Some(&good[..]));

    let long = encode(&wav(4_000, 48_000, 1)).expect("opus").ogg;
    // The positions in the file claim less than its packets play.
    let mut lying = long.clone();
    let mut at = 0;
    while let Some(page) = lying[at..].windows(4).position(|w| w == b"OggS") {
        at += page;
        lying[at + 6..at + 14].copy_from_slice(&1_000u64.to_le_bytes());
        at += 4;
    }
    let mut large = good.clone();
    large.resize(MAX_SOUND_BYTES + 1, 0);
    let cut = &good[..good.len() / 2];
    for bad in [
        b"not a sound".as_slice(),
        b"",
        b"OggS",
        &long,
        &lying,
        &large,
    ] {
        assert_eq!(sound_of(&with_sound(&moving, bad)), None);
    }
    // A file that ends early is either shorter or no sound, never a failure.
    let _ = sound_of(&with_sound(&moving, cut));

    let still = encode_frames(&noise(32, 1), None, None)
        .expect("encode")
        .webp;
    assert_eq!(
        sound_of(&with_sound(&still, &good)),
        None,
        "a still picture"
    );
}

// spec: video-sticker/sound-in-a-video-sticker
// spec: client-runtime/sticker-layers-and-blocks
#[tokio::test(flavor = "multi_thread")]
async fn bob_saves_a_sticker_with_sound_and_the_admin_hears_it_until_it_is_deleted() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    let sticker_from = |name: &'static str| {
        move |e: &Event| {
            matches!(e, Event::Message(m)
                if m.sender.to_string().starts_with(name) && matches!(m.body, MessageBody::Image(_)))
        }
    };
    let id_of = |event: Event| match event {
        Event::Message(m) => m.id,
        _ => MessageId(0),
    };
    let sent = alice
        .client
        .send_video_sticker_in(ChatId::MAIN, noise(64, 6), None, Some(wav(500, 48_000, 1)))
        .await
        .check("send_video_sticker_in");
    assert!(
        alice
            .client
            .sticker_sound(sent)
            .await
            .check("own")
            .is_some()
    );

    let received = id_of(bob.wait_event("the sticker", sticker_from("alice")).await);
    let before = bob.client.sticker_sound(received).await.check("sound");
    assert_eq!(before, None, "not downloaded yet");
    bob.client.download_image(received).await.check("download");
    let kept = bob
        .client
        .save_sticker_from_message(received)
        .await
        .check("save_sticker_from_message");
    bob.client
        .send_saved_sticker(kept)
        .await
        .check("send_saved_sticker");

    let id = id_of(
        admin
            .wait_event("the sticker again", sticker_from("bob"))
            .await,
    );
    admin.client.download_image(id).await.check("download");
    let path = admin.client.sticker_sound(id).await.check("sound");
    let path = path.expect("it can be heard");
    let ogg = std::fs::read(&path).expect("a file");
    assert_eq!(ogg_opus_ms(&ogg), Some(500));

    admin
        .client
        .delete_message(ChatId::MAIN, id)
        .check("delete");
    admin
        .wait_until("the sound file is gone", |_| !path.exists())
        .await;
    assert_eq!(admin.client.sticker_sound(id).await.check("sound"), None);
}
