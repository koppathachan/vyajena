//! message-delivery: Commit log; server-runtime: Configuration (change
//! `commit-log-retention`). Marking a device undeliverable keeps its commit-log
//! entries, so a returning device catches up instead of wedging. `commit_log_ttl`
//! is the explicit bound that replaces inactivity removal: past it a lagging
//! device's commits are dropped without touching its membership.

use std::path::Path;
use std::time::Duration;

use rusqlite::params;

use crate::support::clients::TestDevice;
use crate::support::harness::TestServer;
use crate::support::messaging::{
    Stream, World, commit_envelope, offline, receive, reconnect, say, wait_offline, world,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, config_text};
use server::membership::GroupState;
use server::runtime::{Config, ConfigError};

const DAY: Duration = Duration::from_secs(24 * 3600);

async fn deliveries_of_kind(server: &TestServer, device: &TestDevice, kind: Kind) -> i64 {
    let id = device.device_id.to_vec();
    let kind = kind as i32;
    server
        .query(move |db| {
            db.query_row(
                "SELECT count(*) FROM deliveries d
                 JOIN envelopes e ON e.server_seq = d.server_seq
                 WHERE d.device_id = ?1 AND e.kind = ?2",
                params![id, kind],
                |r| r.get(0),
            )
        })
        .await
}

async fn envelope_exists(server: &TestServer, server_seq: u64) -> bool {
    let server_seq = server_seq as i64;
    server
        .query(move |db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM envelopes WHERE server_seq = ?1)",
                [server_seq],
                |r| r.get::<_, bool>(0),
            )
        })
        .await
}

async fn is_member(server: &TestServer, device: &TestDevice) -> bool {
    let id = device.device_id;
    server
        .state
        .store
        .call(|db| GroupState::main_members(db))
        .await
        .check("members")
        .iter()
        .any(|m| m.device_id == id)
}

async fn pi_removes(server: &TestServer, device: &TestDevice) -> i64 {
    let id = device.device_id.to_vec();
    server
        .query(move |db| {
            db.query_row(
                "SELECT count(*) FROM pi_removes WHERE device_id = ?1",
                [id],
                |r| r.get(0),
            )
        })
        .await
}

/// Bob's phone goes offline; the admin rotates its own leaf, so the phone is left
/// one commit behind in the log. The laptop receives and acks that commit, so
/// only the phone lags it. With `with_app_message`, the laptop then sends an
/// application message the phone also misses. Returns the commit's `server_seq`.
async fn phone_misses_a_commit(w: &mut World, with_app_message: bool) -> u64 {
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    let commit = w
        .admin_stream
        .accepted(commit_envelope(epoch, update, None))
        .await;
    w.admin.confirm();
    receive(&mut w.laptop_stream, &mut w.laptop).await;
    if with_app_message {
        say(&mut w.laptop, &mut w.laptop_stream, b"after the rotation").await;
    }
    commit
}

/// Advances the clock by `wait`, reconnects the online members so they are not
/// swept, and runs one sweep.
async fn sweep_after(w: &mut World, wait: Duration) {
    w.server.clock.advance(wait);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    w.server.sweep().await;
}

// spec: message-delivery/undeliverable-keeps-the-commit-chain
#[tokio::test]
async fn undeliverable_keeps_the_commit_chain() {
    let mut w = world().await;
    let commit = phone_misses_a_commit(&mut w, true).await;

    // Before the sweep the phone holds both a queued application entry and the
    // commit it has not yet acked.
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Application).await,
        1
    );
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Commit).await,
        1
    );

    // 30 days pass; the sweep marks the phone undeliverable.
    sweep_after(&mut w, 30 * DAY + Duration::from_secs(60)).await;

    // Its application entry expired; its commit-log entry is kept, so it can
    // still catch up on return. It stays a member.
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Application).await,
        0
    );
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Commit).await,
        1
    );
    assert!(envelope_exists(&w.server, commit).await);
    assert!(is_member(&w.server, &w.phone).await);
}

// spec: message-delivery/undeliverable-member-still-has-its-commits
#[tokio::test]
async fn returning_device_catches_up_without_a_readd() {
    let mut w = world().await;
    let commit = phone_misses_a_commit(&mut w, false).await;

    // The sweep marks the phone undeliverable; its commit is kept.
    sweep_after(&mut w, 30 * DAY + Duration::from_secs(60)).await;
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Commit).await,
        1
    );

    // Well within `commit_log_ttl` (60 days), the phone returns.
    w.server.clock.advance(3 * DAY);
    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;

    // One advisory "undeliverable since" notice — not an out-of-sync — then it
    // catches up on the kept commit.
    assert!(matches!(w.phone_stream.next().await, Out::RemovedNotice(_)));
    let envelope = w.phone_stream.envelope().await;
    assert_eq!(envelope.kind, Kind::Commit as i32);
    assert_eq!(envelope.server_seq, commit);
    w.phone.receive_commit(&envelope.ciphertext);
    w.phone_stream.ack(envelope.server_seq).await;

    // No out-of-sync: no gap notice and nothing else owed.
    w.phone_stream.sync().await;
    w.phone_stream.assert_quiet().await;

    // It is caught up to the group's epoch, still a member, nothing awaiting a
    // re-add.
    assert_eq!(w.phone.epoch(), w.admin.epoch());
    assert!(is_member(&w.server, &w.phone).await);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
}

// spec: message-delivery/commit-dropped-past-the-retention-bound
#[tokio::test]
async fn commit_dropped_past_the_ttl() {
    let mut w = world().await;
    let commit = phone_misses_a_commit(&mut w, false).await;

    // 61 days pass — past `commit_log_ttl` (60 days). The laptop already acked
    // the commit, so only the phone lags it.
    sweep_after(&mut w, 61 * DAY).await;

    // The phone's commit delivery is dropped; its membership is untouched (no
    // `pi_removes` row, still a member); and the now-orphaned envelope is GC'd.
    assert_eq!(
        deliveries_of_kind(&w.server, &w.phone, Kind::Commit).await,
        0
    );
    assert!(is_member(&w.server, &w.phone).await);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
    assert!(!envelope_exists(&w.server, commit).await);
}

// spec: message-delivery/commit-log
// spec: message-delivery/ordered-delivery-and-catch-up
#[tokio::test]
async fn a_months_backlog_of_commits_and_messages_arrives_in_order() {
    let mut w = world().await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;

    // Days 5 to 25: messages before and after a commit in every epoch, from two
    // senders. Then the phone is marked on day 30, and the group moves on.
    let mut expected: Vec<(u64, Option<Vec<u8>>)> = Vec::new();
    for round in 0..5u8 {
        w.server.clock.advance(5 * DAY);
        w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
        w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
        for n in 0..3u8 {
            let text = vec![b'a', round, n];
            let seq = say(&mut w.admin, &mut w.admin_stream, &text).await;
            receive(&mut w.laptop_stream, &mut w.laptop).await;
            expected.push((seq, Some(text)));
            let text = vec![b'l', round, n];
            let seq = say(&mut w.laptop, &mut w.laptop_stream, &text).await;
            receive(&mut w.admin_stream, &mut w.admin).await;
            expected.push((seq, Some(text)));
        }
        expected.push((admin_rotates(&mut w).await, None));
    }
    sweep_after(&mut w, 5 * DAY + Duration::from_secs(60)).await;
    say(&mut w.admin, &mut w.admin_stream, b"not kept").await;
    receive(&mut w.laptop_stream, &mut w.laptop).await;
    expected.push((admin_rotates(&mut w).await, None));

    // Back on day 34, it reads all of it, in the order it was accepted.
    w.server.clock.advance(4 * DAY);
    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert!(matches!(w.phone_stream.next().await, Out::RemovedNotice(_)));
    let mut got = Vec::new();
    for _ in &expected {
        let envelope = w.phone_stream.envelope().await;
        let text = if envelope.kind == Kind::Application as i32 {
            Some(w.phone.read_message(&envelope.ciphertext))
        } else {
            assert_eq!(envelope.kind, Kind::Commit as i32);
            w.phone.receive_commit(&envelope.ciphertext);
            None
        };
        w.phone_stream.ack(envelope.server_seq).await;
        got.push((envelope.server_seq, text));
    }
    assert_eq!(got, expected);
    assert!(got.is_sorted_by(|a, b| a.0 < b.0));
    assert_eq!(w.phone.epoch(), w.admin.epoch());
    w.phone_stream.sync().await;
    w.phone_stream.assert_quiet().await;
}

/// The admin commits an update of its own leaf, which the laptop follows.
/// Returns the commit's `server_seq`.
async fn admin_rotates(w: &mut World) -> u64 {
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    let seq = w
        .admin_stream
        .accepted(commit_envelope(epoch, update, None))
        .await;
    w.admin.confirm();
    receive(&mut w.laptop_stream, &mut w.laptop).await;
    seq
}

// spec: server-runtime/commit-log-ttl-shorter-than-queue-entry-ttl
#[test]
fn commit_log_ttl_must_exceed_queue_entry_ttl() {
    let text = format!(
        "{}\n[limits]\nqueue_entry_ttl = 604800\ncommit_log_ttl = 3600\n",
        config_text()
    );
    let error = Config::from_toml(&text, Path::new("/srv/server")).err();
    assert!(
        matches!(&error, Some(ConfigError::Invalid { field, .. }) if *field == "commit_log_ttl"),
        "expected an Invalid error naming commit_log_ttl, got {error:?}"
    );
}
