//! Forwarding a picture or a clip into another chat, against the real server
//! (change `save-resend-media`; client-runtime: Forward media, Gallery copy of a
//! picture).

use std::io::Cursor;

use crate::audio_pipeline::wav;
use crate::sticker_sound::noise;
use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::media::sticker::{sound_of, text_of};
use client::media::{GalleryImage, TextLayer};
use client::{
    CardDraft, ChatId, ClientError, Event, ImageBody, Mention, MentionTarget, Message, MessageBody,
    MessageId, VideoBody,
};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// The admin, Alice and Bob, all in the group and seeing each other.
async fn chat(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    (admin, alice, bob)
}

fn picture(w: u32, h: u32) -> Vec<u8> {
    let pixels = RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255])
    });
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(pixels)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .check("png");
    out
}

/// Bytes the core takes for a normalized MP4.
fn mp4(len: usize) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0x18];
    out.extend_from_slice(b"ftypisomiso2avc1mp41");
    out.resize(len, 0xAB);
    out
}

async fn wait_media(device: &mut Device, main: bool) -> Message {
    match device
        .wait_event("a picture or a video", |e| {
            matches!(e, Event::Message(m) if m.chat.is_main() == main
                && matches!(m.body, MessageBody::Image(_) | MessageBody::Video(_)))
        })
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

fn image_of(message: &Message) -> &ImageBody {
    match &message.body {
        MessageBody::Image(image) => image,
        other => panic!("expected an image, got {other:?}"),
    }
}

fn video_of(message: &Message) -> &VideoBody {
    match &message.body {
        MessageBody::Video(video) => video,
        other => panic!("expected a video, got {other:?}"),
    }
}

fn refused(result: Result<MessageId, ClientError>) {
    assert!(
        matches!(result, Err(ClientError::NoSuchMessage)),
        "{result:?}"
    );
}

// spec: client-runtime/forward-media
#[tokio::test(flavor = "multi_thread")]
async fn a_photo_and_a_clip_go_on_to_a_dm_as_new_messages() {
    let server = TestServer::start().await;
    let (_admin, mut alice, mut bob) = chat(&server).await;
    let dm = alice.client.open_dm(&user("bob")).await.check("open DM");

    // Alice's own photo, with a caption that mentions Bob.
    let at_bob = Mention {
        start: 0,
        len: 4,
        target: MentionTarget::User(user("bob")),
    };
    let sent = alice
        .client
        .send_image(&picture(320, 240), Some("@bob look"), &[at_bob])
        .await
        .check("send_image");
    let first = wait_media(&mut bob, true).await;
    alice.client.forward_media(sent, dm).await.check("forward");

    let got = wait_media(&mut bob, false).await;
    let image = image_of(&got);
    assert_eq!(image.caption.as_deref(), Some("@bob look"));
    assert!(got.mentions.is_empty(), "a forward carries no mention");
    assert_ne!(image.blob_id, image_of(&first).blob_id, "a fresh blob");
    assert_eq!(image.thumbhash, image_of(&first).thumbhash);
    let original = bob.client.download_image(first.id).await.check("download");
    let copy = bob.client.download_image(got.id).await.check("download");
    assert_eq!(copy, original, "the same picture, not encoded again");

    // Bob's clip, which Alice received and never opened.
    bob.client
        .send_video(&mp4(90_000), 7_000, 640, 360, &[], 0, 0, Some("hi"), &[])
        .await
        .check("send_video");
    let clip = wait_media(&mut alice, true).await;
    assert_eq!(alice.client.cached_video(clip.id).await.check("c"), None);
    alice
        .client
        .forward_media(clip.id, dm)
        .await
        .check("forward");

    let got = wait_media(&mut bob, false).await;
    let video = video_of(&got);
    assert_eq!((video.width, video.height), (640, 360));
    assert_eq!(video.duration_ms, 7_000);
    assert_eq!(video.caption.as_deref(), Some("hi"));
    let path = bob.client.download_video(got.id).await.check("download");
    assert_eq!(std::fs::read(path).check("read"), mp4(90_000));
}

// spec: client-runtime/forward-media
// spec: client-runtime/gallery-copy-of-a-picture
// spec: video-sticker/sound-in-a-video-sticker
#[tokio::test(flavor = "multi_thread")]
async fn a_video_sticker_goes_on_with_its_text_and_sound() {
    let server = TestServer::start().await;
    let (_admin, mut alice, mut bob) = chat(&server).await;
    let dm = bob.client.open_dm(&user("alice")).await.check("open DM");
    let text = TextLayer {
        edge: 64,
        pixels: vec![0; 64 * 64 * 4],
        words: "Good night".to_owned(),
    };
    let sent = alice
        .client
        .send_video_sticker_in(
            ChatId::MAIN,
            noise(64, 6),
            Some(text),
            Some(wav(500, 48_000, 1)),
        )
        .await
        .check("send_video_sticker_in");

    // Bob forwards it without having opened it.
    let received = wait_media(&mut bob, true).await;
    bob.client
        .forward_media(received.id, dm)
        .await
        .check("forward");
    let got = wait_media(&mut alice, false).await;
    let copy = alice.client.download_image(got.id).await.check("download");
    let original = alice.client.download_image(sent).await.check("own");
    assert_eq!(copy, original, "the same file");
    assert_eq!(text_of(&copy).as_deref(), Some("Good night"));
    assert!(sound_of(&copy).is_some());
    let heard = alice.client.sticker_sound(got.id).await.check("sound");
    assert!(heard.is_some_and(|path| path.exists()));

    // The gallery gets a still picture of the same size.
    let saved = bob.client.gallery_image(received.id).await.check("gallery");
    let (GalleryImage::Png(bytes) | GalleryImage::Jpeg(bytes)) = saved;
    let still = image::load_from_memory(&bytes).check("a picture");
    assert_eq!((still.width(), still.height()), (64, 64));
}

// spec: client-runtime/forward-media
// spec: client-runtime/gallery-copy-of-a-picture
#[tokio::test(flavor = "multi_thread")]
async fn a_text_a_card_and_deleted_or_expired_media_go_nowhere() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, mut bob) = chat(&server).await;
    let dm = bob.client.open_dm(&user("alice")).await.check("open DM");

    let text = bob.client.send_text("hello").check("send");
    refused(bob.client.forward_media(text, dm).await);
    let card = bob
        .client
        .send_card_in(ChatId::MAIN, CardDraft::default())
        .await
        .check("send card");
    refused(bob.client.forward_media(card, dm).await);
    refused(bob.client.forward_media(MessageId(9_999), dm).await);

    // A photo Bob has not opened: its gallery copy is downloaded first.
    let _card_at_alice = wait_media(&mut alice, true).await;
    let _card_at_admin = wait_media(&mut admin, true).await;
    alice
        .client
        .send_image(&picture(64, 48), None, &[])
        .await
        .check("send_image");
    let at_admin = wait_media(&mut admin, true).await;
    let at_bob = loop {
        let message = wait_media(&mut bob, true).await;
        if image_of(&message).card.is_none() {
            break message;
        }
    };
    let copy = bob.client.gallery_image(at_bob.id).await.check("copy");
    assert!(matches!(copy, GalleryImage::Jpeg(_)), "{copy:?}");

    // The admin deletes it: neither a copy nor a forward is left to make.
    admin
        .client
        .delete_message(ChatId::MAIN, at_admin.id)
        .check("delete");
    bob.wait_event("the tombstone", |e| {
        matches!(e, Event::Message(m)
            if m.id == at_bob.id && matches!(m.body, MessageBody::Deleted { .. }))
    })
    .await;
    refused(bob.client.forward_media(at_bob.id, dm).await);
    let copy = bob.client.gallery_image(at_bob.id).await;
    assert!(matches!(copy, Err(ClientError::NoSuchMessage)), "{copy:?}");

    // One the server no longer has, and Bob never opened.
    alice
        .client
        .send_image(&picture(64, 48), None, &[])
        .await
        .check("send_image");
    let late = wait_media(&mut bob, true).await;
    server
        .query(|db| db.execute("UPDATE blobs SET expires_at = 1", []))
        .await;
    server.sweep().await;
    let expired = bob.client.forward_media(late.id, dm).await;
    assert!(
        matches!(expired, Err(ClientError::MediaExpired)),
        "{expired:?}"
    );
    let state = bob.client.cached_image(late.id).await.check("cached");
    assert_eq!(state, None, "nothing is kept of expired media");
}
