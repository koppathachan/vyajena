//! client-runtime: No envelope is skipped. End to end against the real server: a
//! device that cannot use its database for a while, as an iPhone that locks its
//! files with its screen, misses nothing that was sent meanwhile.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::locked_files;
use crate::support::server::TestServer;
use client::{ChatId, ChatKind, Client, Event, MessageBody};

fn change_database(device: &Device, sql: &str) {
    let db = rusqlite::Connection::open(device.data_dir().join(client::DATABASE_FILE))
        .check("open database");
    db.busy_timeout(Duration::from_secs(30))
        .check("busy timeout");
    db.execute_batch(sql).check("change the database");
}

const REFUSE_WRITES: &str = "
    CREATE TRIGGER refuse_messages BEFORE INSERT ON messages
    BEGIN SELECT RAISE(ABORT, 'locked'); END;
    CREATE TRIGGER refuse_groups BEFORE UPDATE ON dm_groups
    BEGIN SELECT RAISE(ABORT, 'locked'); END;";
const ALLOW_WRITES: &str = "DROP TRIGGER refuse_messages; DROP TRIGGER refuse_groups;";

fn dm(client: &Client, peer: &str) -> Option<ChatId> {
    client
        .chats()
        .ok()?
        .into_iter()
        .find_map(|chat| match chat.kind {
            ChatKind::Dm {
                peer: p,
                waiting: false,
                closed: false,
            } if p == user(peer) => Some(chat.id),
            _ => None,
        })
}

fn texts(device: &Device, chat: ChatId) -> Vec<String> {
    device
        .client
        .history_in(chat, 50)
        .check("history")
        .into_iter()
        .filter_map(|m| match m.body {
            MessageBody::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// Alice and Bob in a DM that both can write in.
async fn in_a_dm(server: &TestServer) -> (Device, Device, Device, ChatId, ChatId) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    let alices = alice.client.open_dm(&user("bob")).await.check("open DM");
    alice
        .wait_until("Bob is in the DM", |c| dm(c, "bob").is_some())
        .await;
    bob.wait_until("the DM", |c| dm(c, "alice").is_some()).await;
    let bobs = dm(&bob.client, "alice").check("Bob's DM");
    (admin, alice, bob, alices, bobs)
}

async fn say(from: &Device, chat: ChatId, text: &str) {
    from.client
        .send_message_in(chat, text, &[], None)
        .check("send");
}

async fn receives(to: &Device, chat: ChatId, text: &str) {
    to.wait_until("the message", |c| {
        c.history_in(chat, 50).is_ok_and(|messages| {
            messages
                .iter()
                .any(|m| m.body == MessageBody::Text(text.to_owned()))
        })
    })
    .await;
}

/// Long enough for more tries than the core allows an envelope it cannot apply,
/// with waits that double from 250 ms.
const OUTAGE: Duration = Duration::from_secs(6);

fn refused(device: &Device) -> bool {
    device
        .events()
        .iter()
        .any(|e| matches!(e, Event::Unreadable { .. } | Event::CommitRefused { .. }))
}

// spec: client-runtime/no-envelope-is-skipped
#[tokio::test(flavor = "multi_thread")]
async fn messages_sent_while_the_files_are_locked_arrive_after_the_unlock() {
    locked_files::install();
    let server = TestServer::start().await;
    let (_admin, alice, mut bob, alices, bobs) = in_a_dm(&server).await;
    say(&alice, alices, "before").await;
    receives(&bob, bobs, "before").await;
    bob.sees_within_quiet(|_| false).await;

    let lock = locked_files::lock(bob.data_dir());
    say(&alice, alices, "first").await;
    tokio::time::sleep(OUTAGE).await;
    assert!(lock.unlock() > 0, "the lock refused nothing");
    say(&alice, alices, "second").await;

    receives(&bob, bobs, "second").await;
    assert_eq!(texts(&bob, bobs), ["before", "first", "second"]);
    assert!(!refused(&bob));
    bob.restart().await;
    assert_eq!(texts(&bob, bobs), ["before", "first", "second"]);
}

// spec: client-runtime/no-envelope-is-skipped
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_cannot_be_stored_or_refused_is_not_passed_over() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob, alices, bobs) = in_a_dm(&server).await;
    say(&alice, alices, "before").await;
    receives(&bob, bobs, "before").await;
    bob.sees_within_quiet(|_| false).await;

    change_database(&bob, REFUSE_WRITES);
    say(&alice, alices, "first").await;
    tokio::time::sleep(OUTAGE).await;
    change_database(&bob, ALLOW_WRITES);
    say(&alice, alices, "second").await;

    receives(&bob, bobs, "second").await;
    assert_eq!(texts(&bob, bobs), ["before", "first", "second"]);
}

// spec: client-runtime/no-envelope-is-skipped
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_read_before_an_envelope_is_processed_does_not_pass_it_over() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob, alices, bobs) = in_a_dm(&server).await;
    bob.sees_within_quiet(|_| false).await;

    change_database(&bob, "ALTER TABLE held_lobbies RENAME TO away;");
    say(&alice, alices, "first").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    change_database(&bob, "ALTER TABLE away RENAME TO held_lobbies;");
    say(&alice, alices, "second").await;

    receives(&bob, bobs, "second").await;
    assert_eq!(texts(&bob, bobs), ["first", "second"]);
}
