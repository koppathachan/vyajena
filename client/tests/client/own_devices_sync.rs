//! One user with several devices, end to end against the real server (change
//! `fix-device-send-wedge`). The owner's second phone silently stopped sending
//! while it still received. This covers the cause found (two cores on one
//! database) and the defences: one running core per database, no commit
//! skipped, a device behind a DM recovering by itself, and one wedged chat not
//! holding the others.

use std::sync::Arc;
use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::{ADMIN, TestServer};
use client::{ChatId, ChatKind, Client, ClientConfig, ClientError, Event, MessageBody, MessageId};
use client::{ConnectionState, SendStatus};

const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const HOUR: Duration = Duration::from_secs(60 * 60);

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

async fn wait_accepted(device: &Device, id: MessageId) {
    device
        .wait_until("the message accepted", |c| {
            c.message(id)
                .ok()
                .flatten()
                .is_some_and(|m| m.accepted_at.is_some())
        })
        .await;
}

async fn wait_dm_ready(device: &Device, peer: &str) -> ChatId {
    let wanted = user(peer);
    device
        .wait_until("the DM with its peer in it", |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    matches!(&chat.kind, ChatKind::Dm { peer, waiting: false, closed: false }
                        if *peer == wanted)
                })
            })
        })
        .await;
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| matches!(&c.kind, ChatKind::Dm { peer: p, .. } if *p == wanted))
        .check("the DM")
        .id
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

/// How many messages `device` could not read or commits it refused.
fn broken(device: &Device) -> usize {
    device
        .events()
        .iter()
        .filter(|e| matches!(e, Event::Unreadable { .. } | Event::CommitRefused { .. }))
        .count()
}

/// The admin's phone, a second linked device of the admin (the "jelly"), and
/// Carol, all in one DM; with each one's chat id for it.
struct World {
    phone: Device,
    jelly: Device,
    peer: Device,
    dm: ChatId,
    jdm: ChatId,
    pdm: ChatId,
}

async fn world(server: &TestServer) -> World {
    let phone = device::admin_with_group(server).await;
    let jelly = linked(&phone).await;
    let peer = device::member_of_group(&phone, "carol").await;
    for d in [&phone, &jelly, &peer] {
        d.wait_members(&[member(&phone), member(&jelly), member(&peer)])
            .await;
    }
    let dm = phone.client.open_dm(&user("carol")).await.check("open");
    let id = phone
        .client
        .send_message_in(dm, "hello", &[], None)
        .check("send");
    wait_accepted(&phone, id).await;
    wait_text(&peer, "hello").await;
    let jdm = wait_dm_ready(&jelly, "carol").await;
    let pdm = wait_dm_ready(&peer, ADMIN).await;
    World {
        phone,
        jelly,
        peer,
        dm,
        jdm,
        pdm,
    }
}

impl World {
    /// Each of the three sends in the DM; each reads the other two.
    async fn all_talk(&self, tag: &str) {
        let a = self
            .phone
            .client
            .send_message_in(self.dm, &format!("p{tag}"), &[], None)
            .check("send");
        let b = self
            .jelly
            .client
            .send_message_in(self.jdm, &format!("j{tag}"), &[], None)
            .check("send");
        let c = self
            .peer
            .client
            .send_message_in(self.pdm, &format!("w{tag}"), &[], None)
            .check("send");
        wait_accepted(&self.phone, a).await;
        wait_accepted(&self.jelly, b).await;
        wait_accepted(&self.peer, c).await;
        for (device, from) in [
            (&self.phone, ["j", "w"]),
            (&self.jelly, ["p", "w"]),
            (&self.peer, ["p", "j"]),
        ] {
            for f in from {
                wait_text(device, &format!("{f}{tag}")).await;
            }
        }
    }

    fn assert_nothing_broken(&self) {
        for (name, d) in [
            ("phone", &self.phone),
            ("jelly", &self.jelly),
            ("peer", &self.peer),
        ] {
            assert_eq!(broken(d), 0, "{name}: {:?}", d.events());
        }
    }
}

// spec: group-membership/own-leaf-rotation
// spec: client-runtime/local-message-store
// spec: message-delivery/strict-epoch-rule
#[tokio::test(flavor = "multi_thread")]
async fn own_devices_restarting_mid_rotation_stay_in_sync() {
    let server = TestServer::start().await;
    let mut w = world(&server).await;
    for round in 0..8u64 {
        for d in [&w.phone, &w.jelly, &w.peer] {
            d.clock.advance(WEEK + HOUR);
        }
        let _ = w
            .jelly
            .client
            .send_message_in(w.jdm, &format!("x{round}"), &[], None)
            .check("send");
        tokio::time::sleep(Duration::from_millis(20 + 37 * round % 200)).await;
        w.jelly.restart().await;
        tokio::time::sleep(Duration::from_millis(37 * round % 150)).await;
        w.phone.restart().await;
        w.all_talk(&round.to_string()).await;
    }
    w.assert_nothing_broken();
}

/// A second `Client` on `device`'s data folder (what a leftover Android
/// headless-wake core is), started.
async fn twin(device: &Device) -> Client {
    let mut twin = Client::open(
        ClientConfig::new(device.data_dir(), Arc::new(device.keys.clone()))
            .with_clock(Arc::new(device.clock.clone())),
    )
    .await
    .check("open twin");
    let _ = twin.take_events();
    twin.start().await.check("start twin");
    twin
}

// spec: client-runtime/one-running-core-per-database
#[tokio::test(flavor = "multi_thread")]
async fn a_second_core_on_the_same_database_takes_over_and_nothing_breaks() {
    let server = TestServer::start().await;
    let mut w = world(&server).await;
    // The leftover core starts on the jelly's database: the jelly's own engine
    // stops first (it hears it is disconnected), so only one engine ever runs.
    let ghost = twin(&w.jelly).await;
    w.jelly
        .wait_event("the old engine stopped", |e| {
            matches!(e, Event::Connection(ConnectionState::Disconnected))
        })
        .await;
    for round in 0..3u64 {
        for d in [&w.phone, &w.jelly, &w.peer] {
            d.clock.advance(WEEK + HOUR);
        }
        let id = w
            .phone
            .client
            .send_message_in(w.dm, &format!("g{round}"), &[], None)
            .check("send");
        wait_accepted(&w.phone, id).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // Back to the app's core: it takes over from the leftover one.
    w.jelly.client.start().await.check("start again");
    w.all_talk("after").await;
    drop(ghost);
    w.all_talk("after the ghost").await;
    w.assert_nothing_broken();
}

// spec: client-runtime/one-running-core-per-database
#[tokio::test(flavor = "multi_thread")]
async fn a_core_another_process_holds_is_not_started() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    admin.client.stop();
    // Let the stopped engine's task end and release the folder.
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Another process holds the folder's engine lock.
    let other = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(admin.data_dir().join("engine.lock"))
        .check("open the lock file");
    other.try_lock().check("lock it");
    assert!(matches!(
        admin.client.start().await,
        Err(ClientError::CoreBusy)
    ));
    // Once it is gone, the core starts.
    drop(other);
    admin.client.start().await.check("start");
    admin.wait_connected().await;
}

// spec: client-runtime/no-commit-is-skipped
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_that_cannot_be_written_is_delivered_again_not_skipped() {
    let server = TestServer::start().await;
    let mut w = world(&server).await;
    // Another writer holds the jelly's database: its next write fails.
    let path = w.jelly.data_dir().join(client::DATABASE_FILE);
    let blocker = rusqlite::Connection::open(&path).check("open");
    blocker
        .execute_batch("BEGIN IMMEDIATE")
        .check("hold the write lock");
    // The phone rotates its leaf in the DM: a commit the jelly cannot merge now.
    w.phone.clock.advance(WEEK);
    w.jelly
        .wait_event("the link dropped after the failed merge", |e| {
            matches!(e, Event::Connection(ConnectionState::Connecting))
        })
        .await;
    blocker.execute_batch("ROLLBACK").check("release");
    drop(blocker);
    w.jelly.wait_connected().await;
    // The commit was delivered again and applied: the phone's next message,
    // in the new epoch, is readable, and so is everything after.
    w.all_talk("after").await;
    w.assert_nothing_broken();
}

/// Starts `device` and waits until connected.
async fn start(device: &mut Device) {
    device.client.start().await.check("start");
    device.wait_connected().await;
}

/// The server's epoch of the (one) DM.
async fn dm_epoch(server: &TestServer) -> i64 {
    server
        .query(|db| {
            db.query_row("SELECT epoch FROM mls_groups WHERE kind = 'dm'", [], |r| {
                r.get(0)
            })
        })
        .await
}

// spec: group-membership/orphaned-device-self-recovery
// spec: client-runtime/send-status
#[tokio::test(flavor = "multi_thread")]
async fn a_second_device_behind_a_dm_recovers_and_its_other_chats_go_on() {
    let server = TestServer::start().await;
    let World {
        mut phone,
        jelly,
        mut peer,
        dm,
        jdm,
        pdm,
    } = world(&server).await;
    // The jelly's database as it is now; then the phone rotates its leaf in
    // the DM and the jelly applies and acks that commit.
    jelly.client.stop();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let snapshot = jelly.snapshot();
    jelly.client.start().await.check("start");
    let before = dm_epoch(&server).await;
    phone.clock.advance(WEEK);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while dm_epoch(&server).await == before {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the DM never rotated"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let id = phone
        .client
        .send_message_in(dm, "after rotation", &[], None)
        .check("send");
    wait_accepted(&phone, id).await;
    wait_text(&jelly, "after rotation").await;
    // The jelly loses that write (its database goes back to the snapshot): it
    // holds the DM one epoch behind, and the server will not send that commit
    // again.
    jelly.client.stop();
    let mut restored = jelly.restored(snapshot.path()).await;
    drop(jelly);
    // Nobody who could re-add it is online yet.
    phone.client.stop();
    peer.client.stop();
    server.wait_offline_recorded(&phone.device_id()).await;
    server.wait_offline_recorded(&peer.device_id()).await;
    // A message the phone sent in the newer epoch reaches the jelly.
    let late = phone
        .client
        .send_message_in(dm, "lunch?", &[], None)
        .check("send offline");
    start(&mut phone).await;
    wait_accepted(&phone, late).await;
    phone.client.stop();
    server.wait_offline_recorded(&phone.device_id()).await;
    // The server holds no state of the DM, so the jelly cannot put itself back
    // (self-rejoin is in `self_rejoin.rs`) and has to ask.
    server
        .query(|db| db.execute("DELETE FROM group_infos", []))
        .await;

    start(&mut restored).await;
    restored
        .wait_event(
            "the DM is out of sync",
            |e| matches!(e, Event::OutOfSync { chat } if *chat == jdm),
        )
        .await;
    let held = restored
        .client
        .send_message_in(jdm, "on my way", &[], None)
        .check("send held");
    restored
        .wait_event(
            "the held message is out of sync",
            |e| matches!(e, Event::SendStatus { id, status: SendStatus::OutOfSync } if *id == held),
        )
        .await;
    // The re-add is requested in the tick, but the ReaddRequested event only
    // arrives after the server round-trip, so wait for it rather than assume it
    // has already landed by the time the OutOfSync events are observed — its order
    // relative to them is not fixed.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while !restored
        .events()
        .iter()
        .any(|e| matches!(e, Event::ReaddRequested { .. }))
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "never asked to be re-added: {:?}",
            restored.events()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Its lobby is fine: a message there is accepted while the DM waits.
    let lobby = restored.client.send_text("hi all").check("lobby send");
    wait_accepted(&restored, lobby).await;
    assert!(
        restored
            .client
            .message(held)
            .check("held")
            .check("some")
            .accepted_at
            .is_none()
    );

    // Carol and the phone come back; one of them is prompted and, on
    // confirming, re-adds the jelly to the DM (manual re-add, no auto-commit),
    // and "on my way" goes out with its msg_id and is read.
    start(&mut peer).await;
    start(&mut phone).await;
    let prompt = phone
        .wait_event("a re-add prompt for the DM", |e| {
            matches!(e, Event::ReaddPrompt { .. })
        })
        .await;
    let Event::ReaddPrompt { chat, device, .. } = prompt else {
        unreachable!()
    };
    phone
        .client
        .confirm_readd(chat, device)
        .check("confirm re-add");
    restored
        .wait_event("rejoined the DM", |e| matches!(e, Event::Rejoined))
        .await;
    wait_accepted(&restored, held).await;
    wait_text(&peer, "on my way").await;
    wait_text(&phone, "on my way").await;
    let w = World {
        phone,
        jelly: restored,
        peer,
        dm,
        jdm,
        pdm,
    };
    w.all_talk("healed").await;
}

// spec: client-runtime/one-running-core-per-database
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_right_after_the_old_core_is_dropped_never_finds_it_busy() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    // The old engine's guard is dropped on another worker while the new start
    // looks for it: the start must wait for it, never fail with CoreBusy.
    for _ in 0..200 {
        admin.restart().await;
    }
}
