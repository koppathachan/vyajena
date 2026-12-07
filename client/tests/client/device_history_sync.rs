//! device-history-sync: peer-to-peer, E2EE history backfill to a freshly linked
//! device, end to end against the real server (change `device-history-sync`). A
//! device of a user that joins a group with no earlier local history asks its own
//! online devices for a bounded window; a source device seals it to the joiner
//! and the server relays ciphertext only.

use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use crate::support::{Check, contains, database_bytes};
use client::{Event, MessageBody};

/// Waits until any chat on `device` holds the text `text`.
async fn wait_text(device: &Device, text: &str) {
    let wanted = MessageBody::Text(text.to_owned());
    device
        .wait_until(&format!("the message {text:?}"), |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    c.history_in(chat.id, 500)
                        .is_ok_and(|h| h.iter().any(|m| m.body == wanted))
                })
            })
        })
        .await;
}

/// Whether `device` currently holds the text `text` in any chat.
fn has_text(device: &Device, text: &str) -> bool {
    let wanted = MessageBody::Text(text.to_owned());
    device.client.chats().is_ok_and(|chats| {
        chats.iter().any(|chat| {
            device
                .client
                .history_in(chat.id, 500)
                .is_ok_and(|h| h.iter().any(|m| m.body == wanted))
        })
    })
}

async fn wait_accepted(device: &Device, id: client::MessageId) {
    device
        .wait_until("the message accepted", |c| {
            c.message(id)
                .ok()
                .flatten()
                .is_some_and(|m| m.accepted_at.is_some())
        })
        .await;
}

/// A second device of `identity`'s user, linked, started and in the lobby.
async fn linked(identity: &Device) -> Device {
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = identity
        .client
        .approve_link(&request)
        .await
        .check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    second
}

/// The server's on-disk database file (same directory as the blob store).
fn server_database(server: &TestServer) -> std::path::PathBuf {
    server
        .blob_dir()
        .parent()
        .check("the server directory")
        .join("server.sqlite")
}

// device-history-sync: An online source device serves a bounded E2EE bundle.
// device-history-sync: A joining device requests history for groups it lacks.
// spec: device-history-sync/online-source-serves-a-bounded-bundle
// spec: device-history-sync/a-joining-device-requests-and-merges-history
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_device_backfills_history_from_an_online_own_device() {
    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;

    // Build some lobby history on the phone before any second device exists.
    for i in 0..3 {
        let id = phone.client.send_text(&format!("before {i}")).check("send");
        wait_accepted(&phone, id).await;
    }

    // A second device links and joins the lobby at the current epoch, with no
    // earlier local history. It requests a backfill, which the phone serves.
    let jelly = linked(&phone).await;
    for i in 0..3 {
        wait_text(&jelly, &format!("before {i}")).await;
    }

    // The server never saw the plaintext: the backfilled text is not in its
    // database (the bundle is relayed as HPKE ciphertext and not retained).
    let db = database_bytes(&server_database(&server));
    for i in 0..3 {
        assert!(
            !contains(&db, format!("before {i}").as_bytes()),
            "the plaintext of 'before {i}' reached the server database"
        );
    }
}

// device-history-sync: A joining device requests history for groups it lacks,
// and the join never blocks on the backfill; it retries when a source reconnects.
// spec: device-history-sync/backfill-never-blocks-the-join
#[tokio::test(flavor = "multi_thread")]
async fn backfill_never_blocks_the_join_and_retries_when_a_source_reconnects() {
    let server = TestServer::start().await;
    let mut phone = device::admin_with_group(&server).await;
    for i in 0..2 {
        let id = phone.client.send_text(&format!("h{i}")).check("send");
        wait_accepted(&phone, id).await;
    }

    // Approve the link while the phone is online and wait until the add-commit
    // has landed (the phone sees the new device as a member), so the Welcome is
    // queued on the server. Then take the phone offline before the second device
    // starts, so no source can answer its history request.
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = phone.client.approve_link(&request).await.check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    phone.wait_members(&[member(&phone), member(&second)]).await;
    phone.client.stop();
    server.wait_offline_recorded(&phone.device_id()).await;

    // The join completes from the queued Welcome and is not blocked on history.
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    // The lobby is usable at once: a message the second device sends is accepted.
    let id = second.client.send_text("from the new device").check("send");
    wait_accepted(&second, id).await;
    // No source was online, so no earlier history has arrived yet.
    assert!(
        !has_text(&second, "h0"),
        "history arrived with no source online"
    );

    // The source comes back online. The joiner persisted a history floor, so
    // when it next connects it re-requests the backfill — even across a restart,
    // when the in-memory ephemeral keypair is gone — and the phone now serves it.
    phone.client.start().await.check("restart phone");
    phone.wait_connected().await;
    second.restart().await;
    second.wait_connected().await;
    for i in 0..2 {
        wait_text(&second, &format!("h{i}")).await;
    }
}
