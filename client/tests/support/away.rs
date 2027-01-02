//! Devices that stay away long enough to be paused, and come back: moving the
//! server's clock past `inactivity_timeout` and reading what it made of it.

use std::time::Duration;

use super::Check;
use super::device::{self, Device, member, user};
use super::server::TestServer;
use client::{ChatId, ChatKind, ConnectionState, Event, MessageBody, MessageId};

pub const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Past `inactivity_timeout`.
pub const AWAY: Duration = Duration::from_secs(31 * 24 * 60 * 60);

pub async fn go_offline(server: &TestServer, device: &Device) {
    device.client.stop();
    server.wait_offline_recorded(&device.device_id()).await;
}

pub async fn start(device: &mut Device) {
    device.client.start().await.check("start");
    device.wait_connected().await;
}

/// Moves the server's clock, waits until `online` reconnected (see
/// `inactivity.rs`), and sweeps.
pub async fn pass(server: &TestServer, by: Duration, online: &mut [&mut Device]) {
    server.clock.advance(by);
    server.relay.cut();
    server.relay.restore();
    for device in online.iter_mut() {
        device
            .wait_event("the stream to be closed", |e| {
                matches!(e, Event::Connection(ConnectionState::Connecting))
            })
            .await;
        device.wait_connected().await;
        server.wait_connected(&device.device_id()).await;
    }
    server.sweep().await;
}

pub async fn count(server: &TestServer, sql: &'static str, id: [u8; 16]) -> i64 {
    server
        .query(move |db| db.query_row(sql, [id.as_slice()], |row| row.get(0)))
        .await
}

/// Waits until the server lists `device` as paused in exactly `groups` groups.
pub async fn wait_paused(server: &TestServer, device: &Device, groups: i64) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    let id = device.device_id();
    loop {
        let paused = count(
            server,
            "SELECT count(*) FROM paused_devices WHERE device_id = ?1",
            id,
        )
        .await;
        if paused == groups {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "paused in {paused} groups, not {groups}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub async fn leaves(server: &TestServer, device: &Device) -> i64 {
    count(
        server,
        "SELECT count(*) FROM mls_members WHERE device_id = ?1",
        device.device_id(),
    )
    .await
}

pub async fn lobby_epoch(server: &TestServer) -> i64 {
    server
        .query(|db| {
            db.query_row(
                "SELECT epoch FROM mls_groups WHERE kind = 'system'",
                [],
                |r| r.get(0),
            )
        })
        .await
}

pub fn has_text(device: &Device, text: &str) -> bool {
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

pub async fn wait_text(device: &Device, text: &str) {
    device
        .wait_until(&format!("the message {text:?}"), |_| has_text(device, text))
        .await;
}

pub async fn wait_accepted(device: &Device, id: MessageId) {
    device
        .wait_until("the message accepted", |c| {
            c.message(id)
                .ok()
                .flatten()
                .is_some_and(|m| m.accepted_at.is_some())
        })
        .await;
}

/// `device` says `text` in the lobby, the server takes it and `others` read it.
pub async fn says(device: &Device, text: &str, others: &[&Device]) {
    let id = device.client.send_text(text).check("send");
    wait_accepted(device, id).await;
    for other in others {
        wait_text(other, text).await;
    }
}

/// How often `device` asked to be added: a new one does so once.
pub fn asks(device: &Device) -> usize {
    device
        .events()
        .iter()
        .filter(|e| matches!(e, Event::ReaddRequested { .. }))
        .count()
}

/// Starts `device` and waits until it asked to be added back.
pub async fn start_and_ask(device: &mut Device) {
    let before = asks(device);
    start(device).await;
    device
        .wait_until("asked to be added back", |_| asks(device) > before)
        .await;
}

pub fn dm_with(device: &Device, peer: &str) -> Option<ChatId> {
    let wanted = user(peer);
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| {
            matches!(&c.kind, ChatKind::Dm { peer, waiting: false, closed: false }
                if *peer == wanted)
        })
        .map(|chat| chat.id)
}

/// The admin and Bob, plus Carol, in the lobby.
pub async fn three(server: &TestServer) -> (Device, Device, Device) {
    with_bob_and_carol(device::admin_with_group(server).await).await
}

/// [`three`] in the lobby `admin` made.
pub async fn with_bob_and_carol(admin: Device) -> (Device, Device, Device) {
    let bob = device::member_of_group(&admin, "bob").await;
    let carol = device::member_of_group(&admin, "carol").await;
    let everyone = [member(&admin), member(&bob), member(&carol)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    (admin, bob, carol)
}

/// [`three`], Bob's phone then paused in the lobby while the others were online.
pub async fn bob_paused(server: &TestServer) -> (Device, Device, Device) {
    let (mut admin, bob, mut carol) = three(server).await;
    go_offline(server, &bob).await;
    pass(server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(server, &bob, 1).await;
    (admin, bob, carol)
}

/// A second device of `identity`'s user, linked, started and in the lobby.
pub async fn linked(identity: &Device) -> Device {
    linked_as(identity, "Pixel 9").await
}

/// [`linked`], a device of `model`.
pub async fn linked_as(identity: &Device, model: &str) -> Device {
    let mut second = Device::of_model(super::manual_clock(), model).await;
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

/// The chat of the named group `name` on `device`, once it has it.
pub async fn group_chat(device: &Device, name: &str) -> ChatId {
    let find = |client: &client::Client| {
        client.chats().ok()?.into_iter().find_map(|chat| {
            matches!(&chat.kind, ChatKind::Group { name: Some(n), .. } if n == name)
                .then_some(chat.id)
        })
    };
    device
        .wait_until(&format!("the group {name:?}"), |c| find(c).is_some())
        .await;
    find(&device.client).check("the group")
}

/// Whether anybody was ever asked on `device` to add a device back.
pub fn prompted(device: &Device) -> bool {
    device
        .events()
        .iter()
        .any(|e| matches!(e, Event::ReaddPrompt { .. }))
}

/// Months go by: `online` are seen every few weeks, the rest are not.
pub async fn months_pass(server: &TestServer, months: u32, online: &mut [&mut Device]) {
    for _ in 0..months {
        // `commit_log_ttl` must not drop a commit a slow device still has to read.
        let epoch = u64::try_from(lobby_epoch(server).await).check("epoch");
        for device in online.iter() {
            device
                .wait_until("the lobby's epoch", |c| {
                    c.epoch().ok().flatten() >= Some(epoch)
                })
                .await;
        }
        pass(server, 27 * DAY, online).await;
    }
}

/// Waits until the server lists `device` as needing a person in `groups` groups.
pub async fn wait_needs_approval(server: &TestServer, device: &Device, groups: i64) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    loop {
        let marked = count(
            server,
            "SELECT count(*) FROM paused_devices WHERE device_id = ?1 AND needs_approval = 1",
            device.device_id(),
        )
        .await;
        if marked == groups {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "marked in {marked} groups, not {groups}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
