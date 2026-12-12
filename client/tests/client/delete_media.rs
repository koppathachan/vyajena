//! Deleting media wipes the decrypted copy from the device media cache (change
//! `delete-wipes-local-media`): a honoured media delete erases the blob's
//! plaintext so a "deleted" image can no longer be re-shown, outright in the
//! lobby and named groups and behind the Reveal gate in a DM
//! (client-runtime: Deleted media is wiped from the cache; message-deletion:
//! Deleted media leaves no readable local copy, Receiver may reveal in a DM).

use std::io::Cursor;
use std::path::PathBuf;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::{ChatId, Event, Message, MessageBody, MessageId};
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
