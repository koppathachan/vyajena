//! Deleting media wipes the decrypted copy from the device media cache (change
//! `delete-wipes-local-media`): a honoured media delete erases the blob's
//! plaintext so a "deleted" image can no longer be re-shown, outright in the
//! lobby and named groups and behind the Reveal gate in a DM
//! (client-runtime: Deleted media is wiped from the cache; message-deletion:
//! Deleted media leaves no readable local copy, Receiver may reveal in a DM).

use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{ChatId, ClientError, Event, Message, MessageBody, MessageId, SendStatus};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// The admin, Alice and Bob, all in the group and seeing each other.
async fn group(server: &TestServer) -> (Device, Device, Device) {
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
    let image = RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 120, 255])
    });
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .check("encode png");
    out
}

async fn wait_image(device: &mut Device) -> Message {
    match device
        .wait_event(
            "an image",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Image(_))),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

/// Waits for `id` to become a tombstone and returns `(by_admin, revealable)`.
async fn wait_tombstone(device: &mut Device, id: MessageId) -> bool {
    let message = match device
        .wait_event("a tombstone", |e| {
            matches!(e, Event::Message(m)
                if m.id == id && matches!(m.body, MessageBody::Deleted { .. }))
        })
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    };
    match message.body {
        MessageBody::Deleted { by_admin } => by_admin,
        _ => unreachable!(),
    }
}

/// The blob id of an image message, as hex.
fn blob_hex(message: &Message) -> String {
    let MessageBody::Image(image) = &message.body else {
        panic!("not an image message");
    };
    image.blob_id.iter().map(|b| format!("{b:02x}")).collect()
}

/// The path the decrypted WebP of `hex` is cached at on `device`.
fn cache_file(device: &Device, hex: &str) -> PathBuf {
    device.data_dir().join("media").join(format!("{hex}.webp"))
}

// spec: message-deletion/deleted-media-leaves-no-readable-local-copy
// spec: client-runtime/deleted-media-is-wiped-from-the-cache
#[tokio::test(flavor = "multi_thread")]
async fn a_group_delete_erases_the_cached_plaintext_on_every_device() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, mut bob) = group(&server).await;

    // Alice sends an image; the admin and Bob receive it and open it, so each
    // caches the decrypted WebP.
    let sent = alice
        .client
        .send_image(&picture(64, 64), Some("a photo"), &[])
        .await
        .check("send image");
    let admin_image = wait_image(&mut admin).await;
    let bob_image = wait_image(&mut bob).await;
    let hex = blob_hex(&admin_image);

    admin
        .client
        .download_image(admin_image.id)
        .await
        .check("admin downloads");
    bob.client
        .download_image(bob_image.id)
        .await
        .check("bob downloads");
    // Alice, the sender, keeps her own copy too.
    assert!(cache_file(&admin, &hex).is_file(), "admin cached it");
    assert!(cache_file(&bob, &hex).is_file(), "bob cached it");
    assert!(cache_file(&alice, &hex).is_file(), "alice kept her own");

    // The admin deletes the image.
    admin
        .client
        .delete_message(ChatId::MAIN, admin_image.id)
        .check("admin delete");

    // Every honest device wipes its decrypted copy.
    let by_admin = wait_tombstone(&mut bob, bob_image.id).await;
    assert!(by_admin, "the admin deleted Alice's image: by the admin");
    wait_tombstone(&mut admin, admin_image.id).await;
    wait_tombstone(&mut alice, sent).await;

    assert!(!cache_file(&admin, &hex).exists(), "admin's copy erased");
    assert!(!cache_file(&bob, &hex).exists(), "bob's copy erased");
    assert!(
        !cache_file(&alice, &hex).exists(),
        "alice's own copy erased"
    );

    // The deleted image cannot be re-shown: the body is a tombstone, so there
    // is no image to re-fetch.
    assert!(
        bob.client
            .cached_image(bob_image.id)
            .await
            .check("cached")
            .is_none(),
        "no plaintext to re-show after a group delete"
    );
}

// spec: message-deletion/deleting-a-message-in-a-dm
// spec: client-runtime/deleted-media-is-wiped-from-the-cache
#[tokio::test(flavor = "multi_thread")]
async fn a_dm_delete_erases_the_image_with_no_reveal() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = group(&server).await;

    let chat = alice.client.open_dm(&user("bob")).await.check("open DM");
    let sent = alice
        .client
        .send_image_in(chat, &picture(48, 48), Some("just you"), &[])
        .await
        .check("send DM image");
    let bob_image = wait_image(&mut bob).await;
    let hex = blob_hex(&bob_image);
    bob.client
        .download_image(bob_image.id)
        .await
        .check("bob downloads");
    assert!(cache_file(&bob, &hex).is_file(), "bob cached the DM image");

    // Alice deletes her own DM image.
    alice
        .client
        .delete_message(chat, sent)
        .check("delete own DM image");

    // A delete is final in a DM too: Bob's decrypted copy is erased and the
    // tombstone offers no reveal.
    let by_admin = wait_tombstone(&mut bob, bob_image.id).await;
    assert!(!by_admin);
    assert!(
        !cache_file(&bob, &hex).exists(),
        "the DM image plaintext is erased, not kept"
    );
    assert!(
        bob.client
            .cached_image(bob_image.id)
            .await
            .check("cached")
            .is_none(),
        "no plaintext to re-show after a DM delete"
    );
}

/// Every file in the media cache of `device`, whatever it holds.
fn cached_files(device: &Device) -> Vec<PathBuf> {
    match std::fs::read_dir(device.data_dir().join("media")) {
        Ok(entries) => entries.map(|e| e.check("entry").path()).collect(),
        Err(_) => Vec::new(),
    }
}

/// Bytes the core takes for a normalized MP4, too many for one HTTP/2 window.
fn long_clip() -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0x18];
    out.extend_from_slice(b"ftypisomiso2avc1mp41");
    out.resize(4_500_000, 0xAB);
    out
}

async fn wait_video(device: &mut Device) -> Message {
    match device
        .wait_event(
            "a video",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Video(_))),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

/// When `device` first shows message `id` as deleted.
async fn deleted_at(device: &Device, id: MessageId) -> Instant {
    loop {
        let shown = device.client.history(50).check("history");
        if shown
            .iter()
            .any(|m| m.id == id && matches!(m.body, MessageBody::Deleted { .. }))
        {
            return Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

// spec: client-runtime/deleted-media-is-wiped-from-the-cache
// spec: client-runtime/forward-media
#[tokio::test(flavor = "multi_thread")]
async fn a_delete_that_arrives_during_a_download_leaves_no_plaintext() {
    let server = TestServer::start().await;
    let (mut admin, alice, mut bob) = group(&server).await;
    let dm = bob.client.open_dm(&user("alice")).await.check("open DM");

    for forward in [false, true] {
        alice
            .client
            .send_video(&long_clip(), 7_000, 640, 360, &[], 0, 0, None, &[])
            .await
            .check("send_video");
        let at_admin = wait_video(&mut admin).await;
        let at_bob = wait_video(&mut bob).await;

        // The clip takes several round trips, the delete only one, so the delete
        // overtakes it.
        server.relay.delay(Duration::from_millis(500));
        admin
            .client
            .delete_message(ChatId::MAIN, at_admin.id)
            .check("admin delete");
        let download = async {
            let ended = if forward {
                bob.client.forward_media(at_bob.id, dm).await.map(|_| ())
            } else {
                bob.client.download_video(at_bob.id).await.map(|_| ())
            };
            (ended, Instant::now())
        };
        let ((ended, finished), deleted) = tokio::join!(download, deleted_at(&bob, at_bob.id));
        assert!(deleted < finished, "deleted while it downloads");
        server.relay.delay(Duration::ZERO);
        wait_tombstone(&mut bob, at_bob.id).await;
        assert_eq!(cached_files(&bob), Vec::<PathBuf>::new());
        assert!(
            matches!(ended, Err(ClientError::NoSuchMessage)),
            "{ended:?}"
        );
    }
}

// spec: client-runtime/deleted-media-is-wiped-from-the-cache
#[tokio::test(flavor = "multi_thread")]
async fn clearing_or_resending_an_unsent_picture_leaves_no_old_copy() {
    let server = TestServer::start().await;
    let (_admin, mut alice, _bob) = group(&server).await;
    server.relay.cut();

    let unsent = alice
        .client
        .send_image(&picture(64, 64), None, &[])
        .await
        .check("send image");
    assert_eq!(cached_files(&alice).len(), 1);
    alice
        .client
        .delete_message(ChatId::MAIN, unsent)
        .check("clear");
    assert_eq!(cached_files(&alice), Vec::<PathBuf>::new());

    // One that could not go out in time is sent again as a new message.
    let failed = alice
        .client
        .send_image(&picture(64, 64), None, &[])
        .await
        .check("send image");
    alice
        .clock
        .advance(protocol::blob_store::BLOB_TTL + Duration::from_secs(1));
    server.relay.restore();
    alice
        .wait_event("the failure", |e| {
            matches!(e, Event::SendStatus { id, status: SendStatus::Failed { .. } } if *id == failed)
        })
        .await;
    server.relay.cut();
    alice.client.resend_image(failed).await.check("resend");
    assert_eq!(cached_files(&alice).len(), 1, "only the new blob's copy");
}
