//! read-state-sync and client-runtime: a user's read marks and unseen mentions
//! converge across their own devices, zero-knowledge to the server (change
//! `cross-device-read-state`). Rules as fast tests (the push coalescer, the
//! store's monotonic merge); the live push and the catch-up at the next connect
//! as one flow each, against the real server.
//!
//! Cast: the admin (`akira`) with a phone and a tablet, and Bob, in the lobby.

use std::time::{Duration, Instant};

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::engine::step::ReadPush;
use client::store::{IncomingMessage, InsertOutcome, MAIN_CHAT};
use client::{ChatId, Event, Mention, MentionTarget, MessageId};
use protocol::read_state_sync::PUSH_DELAY;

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

/// The admin's phone, its linked tablet and Bob, all in the lobby.
async fn cast(server: &TestServer) -> (Device, Device, Device) {
    let phone = device::admin_with_group(server).await;
    let bob = device::member_of_group(&phone, "bob").await;
    let tablet = linked(&phone).await;
    let everyone = [member(&phone), member(&bob), member(&tablet)];
    for device in [&phone, &bob, &tablet] {
        device.wait_members(&everyone).await;
    }
    (phone, tablet, bob)
}

/// Bob says `texts` in the lobby, the first one mentioning the admin.
async fn bob_says(bob: &Device, admin: &Device, texts: &[&str]) {
    let mut last = None;
    for (i, text) in texts.iter().enumerate() {
        let mentions = if i == 0 {
            vec![Mention {
                target: MentionTarget::User(admin.user()),
                start: 0,
                len: 6,
            }]
        } else {
            Vec::new()
        };
        last = Some(bob.client.send_message(text, &mentions, None).check("send"));
    }
    let id = last.check("a message");
    bob.wait_until("accepted", |c| {
        c.message(id)
            .ok()
            .flatten()
            .is_some_and(|m| m.accepted_at.is_some())
    })
    .await;
}

fn lobby_unread(client: &client::Client) -> Option<u32> {
    client
        .chats()
        .ok()?
        .into_iter()
        .find(|chat| chat.id == ChatId::MAIN)
        .map(|chat| chat.unread)
}

async fn wait_lobby(device: &Device, unread: u32, mentions: usize) {
    device
        .wait_until(&format!("{unread} unread, {mentions} mentions"), |c| {
            lobby_unread(c) == Some(unread)
                && c.unseen_mentions().is_ok_and(|m| m.len() == mentions)
        })
        .await;
}

/// Every table's row count on the server.
async fn row_counts(server: &TestServer) -> Vec<(String, i64)> {
    server
        .query(|db| {
            let tables: Vec<String> = db
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut counts = Vec::new();
            for table in tables {
                let count: i64 =
                    db.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| {
                        row.get(0)
                    })?;
                counts.push((table, count));
            }
            Ok(counts)
        })
        .await
}

/// The row counts once deliveries and acks have settled.
async fn settled_row_counts(server: &TestServer) -> Vec<(String, i64)> {
    let mut last = row_counts(server).await;
    loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = row_counts(server).await;
        if now == last {
            return now;
        }
        last = now;
    }
}

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
// spec: client-runtime/read-cursor-and-mentions-converge-across-devices
#[tokio::test(flavor = "multi_thread")]
async fn reading_on_the_phone_clears_the_tablet_and_the_server_keeps_nothing() {
    let server = TestServer::start().await;
    let (phone, mut tablet, bob) = cast(&server).await;
    bob_says(&bob, &phone, &["@akira look", "two", "three"]).await;
    for device in [&phone, &tablet] {
        wait_lobby(device, 3, 1).await;
    }
    let before = settled_row_counts(&server).await;

    phone.client.mark_chat_read(ChatId::MAIN).check("read");

    // The tablet's badge and mention clear, and it tells the app the chat was
    // read so its notifications go too.
    wait_lobby(&tablet, 0, 0).await;
    tablet
        .wait_event(
            "the lobby read elsewhere",
            |e| matches!(e, Event::ChatRead { chat } if *chat == ChatId::MAIN),
        )
        .await;
    assert_eq!(lobby_unread(&phone.client), Some(0));

    // The server relayed ciphertext and stored nothing for it.
    assert_eq!(row_counts(&server).await, before);
}

// spec: read-state-sync/a-device-catches-up-when-it-next-overlaps-with-an-own-device
// spec: read-state-sync/read-state-merges-monotonically-and-idempotently
#[tokio::test(flavor = "multi_thread")]
async fn a_tablet_that_was_off_catches_up_when_it_reconnects() {
    let server = TestServer::start().await;
    let (phone, mut tablet, bob) = cast(&server).await;
    bob_says(&bob, &phone, &["@akira one", "two"]).await;
    for device in [&phone, &tablet] {
        wait_lobby(device, 2, 1).await;
    }

    tablet.client.stop();
    server.wait_disconnected(&tablet.device_id()).await;
    phone.client.mark_chat_read(ChatId::MAIN).check("read");
    tokio::time::sleep(PUSH_DELAY * 2).await;
    // Nobody to tell: the tablet is off and keeps its own state meanwhile.
    assert_eq!(lobby_unread(&tablet.client), Some(2));

    tablet.client.start().await.check("start");
    tablet.wait_connected().await;
    wait_lobby(&tablet, 0, 0).await;
    // The tablet's answer back to the phone changes nothing there.
    assert_eq!(lobby_unread(&phone.client), Some(0));
}

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
#[test]
fn reads_within_the_push_delay_go_out_in_one_push() {
    let start = Instant::now();
    let mut push = ReadPush::new();
    assert!(!push.is_pending());
    assert!(push.take_due(start + PUSH_DELAY).is_empty());

    push.read(7, start);
    push.read(3, start + PUSH_DELAY / 2);
    push.read(7, start + PUSH_DELAY / 2);
    assert!(push.is_pending());
    assert!(push.take_due(start + PUSH_DELAY / 2).is_empty());
    assert_eq!(push.take_due(start + PUSH_DELAY), vec![3, 7]);
    assert!(!push.is_pending());

    // A later read starts a new window from its own time.
    let later = start + PUSH_DELAY * 5;
    push.read(1, later);
    assert!(push.take_due(later).is_empty());
    assert_eq!(push.take_due(later + PUSH_DELAY), vec![1]);
}

// spec: read-state-sync/read-state-merges-monotonically-and-idempotently
// spec: client-runtime/read-cursor-and-mentions-converge-across-devices
#[test]
fn a_received_mark_moves_forward_only_and_clears_mentions_below_it() {
    let dir = crate::support::temp_dir();
    let keys = client::keystore::MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    let at = crate::support::start_time();
    let text = client::messaging::encode_text("hi", at).check("encode");
    let mut ids: Vec<MessageId> = Vec::new();
    for seq in [10u64, 20, 30, 40, 50, 60] {
        let incoming = IncomingMessage {
            server_seq: seq,
            msg_id: [u8::try_from(seq).check("seq"); 16],
            sender_user: "bob@s",
            sender_device: [2; 16],
            content: &text,
            accepted_at: at,
            received_at: at,
            mentions_me: seq == 30 || seq == 60,
        };
        let InsertOutcome::Inserted(id) = store.insert_incoming(&incoming).check("insert") else {
            panic!("a duplicate");
        };
        ids.push(id);
    }

    // A mark between messages lands on the newest one at or below it.
    store
        .mark_chat_read_through_seq(MAIN_CHAT, 45)
        .check("merge");
    assert_eq!(store.read_mark_seq(MAIN_CHAT).check("seq"), 40);
    assert_eq!(store.unread_in(MAIN_CHAT).check("unread"), 2);
    assert_eq!(
        store
            .clear_mentions_through_read_mark(MAIN_CHAT)
            .check("clear"),
        1
    );
    assert_eq!(
        store.unseen_mentions().check("mentions"),
        vec![*ids.last().check("last")]
    );

    // An older mark, or the same one again, changes nothing.
    for seq in [20, 40, 45] {
        store
            .mark_chat_read_through_seq(MAIN_CHAT, seq)
            .check("merge");
        assert_eq!(store.read_mark_seq(MAIN_CHAT).check("seq"), 40);
        assert_eq!(
            store
                .clear_mentions_through_read_mark(MAIN_CHAT)
                .check("clear"),
            0
        );
    }
    assert_eq!(store.unread_in(MAIN_CHAT).check("unread"), 2);
}
