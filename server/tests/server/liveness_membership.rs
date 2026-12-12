//! group-membership: Liveness never shrinks a group; Inactive devices are kept
//! out (change `membership-liveness-split`). Inactivity marks a device
//! undeliverable — its queue is dropped — but it stays a member: no MLS Remove,
//! no `pi_removes` row, `mls_members` unchanged. Only a revoked or re-keyed leaf
//! leaves a group (covered in revoked_leaves.rs). The small-group collapse that
//! motivated the change cannot recur: an offline peer survives the owner's own
//! commit.

use std::time::Duration;

use rusqlite::params;

use crate::support::Check;
use crate::support::clients::TestDevice;
use crate::support::harness::TestServer;
use crate::support::messaging::{
    World, commit_envelope, offline, reconnect, say, wait_offline, world,
};
use protocol::device_identity::DeviceId;
use server::membership::GroupState;

const DAY: Duration = Duration::from_secs(24 * 3600);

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

async fn queued(server: &TestServer, device: &TestDevice) -> i64 {
    let id = device.device_id.to_vec();
    server
        .query(move |db| {
            db.query_row(
                "SELECT count(*) FROM deliveries WHERE device_id = ?1",
                [id],
                |r| r.get(0),
            )
        })
        .await
}

async fn inactive_count(server: &TestServer) -> i64 {
    server
        .query(|db| db.query_row("SELECT count(*) FROM inactive_devices", [], |r| r.get(0)))
        .await
}

/// Inserts `n` queued application entries for `device`, so the next accept tips
/// its queue over the 1,000 cap.
async fn fill_queue(server: &TestServer, device: DeviceId, n: i64) {
    let at = server::runtime::clock::unix_millis(server.clock_now());
    server
        .state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            let last: i64 =
                tx.query_row("SELECT last_server_seq FROM sequence", [], |r| r.get(0))?;
            for seq in last + 1..=last + n {
                tx.execute(
                    "INSERT INTO envelopes (server_seq, msg_id, kind, epoch, ciphertext, accepted_at)
                     VALUES (?1, randomblob(16), 1, 1, x'00', ?2)",
                    params![seq, at],
                )?;
                tx.execute(
                    "INSERT INTO deliveries (device_id, server_seq, welcome) VALUES (?1, ?2, 0)",
                    params![device.as_slice(), seq],
                )?;
            }
            tx.execute("UPDATE sequence SET last_server_seq = ?1", params![last + n])?;
            tx.commit()?;
            Ok(())
        })
        .await
        .check("fill queue");
}

/// Bob's phone goes offline; 7 days and a minute pass; the sweep runs.
async fn drawer_week(w: &mut World) {
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    w.server.clock.advance(7 * DAY + Duration::from_secs(60));
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    w.server.sweep().await;
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: group-membership/liveness-never-shrinks-a-group
#[tokio::test]
async fn inactivity_never_removes() {
    let mut w = world().await;
    drawer_week(&mut w).await;

    // Undeliverable: marked inactive, its queue dropped.
    assert_eq!(inactive_count(&w.server).await, 1);
    assert_eq!(queued(&w.server, &w.phone).await, 0);

    // Still a member: no Remove was owed, so no `pi_removes` row and the leaf
    // stays in the tree.
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
    assert!(is_member(&w.server, &w.phone).await);
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: group-membership/liveness-never-shrinks-a-group
#[tokio::test]
async fn full_queue_device_is_undeliverable_but_still_a_member() {
    let mut w = world().await;
    drop(w.phone_stream);
    fill_queue(&w.server, w.phone.device_id, 1_000).await;

    // One more accepted message tips the phone's queue over the cap.
    say(&mut w.admin, &mut w.admin_stream, b"one too many").await;

    assert_eq!(inactive_count(&w.server).await, 1);
    assert_eq!(queued(&w.server, &w.phone).await, 0);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
    assert!(is_member(&w.server, &w.phone).await);
}

// spec: group-membership/liveness-never-shrinks-a-group
#[tokio::test]
async fn small_group_survives_offline_peer() {
    let mut w = world().await;
    drawer_week(&mut w).await;
    assert_eq!(inactive_count(&w.server).await, 1);

    // The owner (the admin) commits its own leaf rotation while the peer is
    // offline — the step that, under the old model, carried the server's
    // inactivity Remove and collapsed the group.
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    w.admin_stream
        .accepted(commit_envelope(epoch, update, None))
        .await;
    w.admin.confirm();

    // Every device is still a member, the offline phone included, and no Remove
    // was ever owed.
    assert!(is_member(&w.server, &w.admin).await);
    assert!(is_member(&w.server, &w.laptop).await);
    assert!(is_member(&w.server, &w.phone).await);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
}
