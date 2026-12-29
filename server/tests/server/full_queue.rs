//! group-membership: Inactive devices are kept out; message-delivery: Per-device
//! queues (change `quiet-devices-self-rejoin`). A device whose queue fills is
//! marked undeliverable: nobody is prompted, what is queued stays queued, and it
//! drains when it returns.

use std::time::Duration;

use rusqlite::params;
use server::runtime::admin_reset;

use crate::support::clients::TestDevice;
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, World, add_over_stream, commit_envelope, envelope, offline, receive,
    reconnect, say, wait_offline, world, world_on,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, link_device, pb, server_external_sender};

const DAY: Duration = Duration::from_secs(24 * 3600);

/// The world on a server whose queues hold 3 application entries.
async fn small_queue_world() -> World {
    world_on(TestServer::start_with_config("[limits]\nqueue_cap = 3\n").await).await
}

/// Alice's tablet, linked and in the lobby, with its stream already closed.
async fn tablet_offline(w: &mut World) -> TestDevice {
    let mut tablet = link_device(&w.conn, &w.alice, &w.laptop).await;
    tablet.upload_key_packages(&w.conn, 10).await;
    let mut stream = Stream::open(&w.conn, &tablet).await;
    let key_packages: Vec<Vec<u8>> = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            w.laptop.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(w.alice.pb_user_id()),
                device_ids: vec![tablet.device_id.to_vec()],
                group_id: Vec::new(),
            },
        ))
        .await
        .check("FetchKeyPackages")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect();
    add_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        &key_packages,
        &mut [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
        &mut [(&mut tablet, &mut stream)],
    )
    .await;
    stream.sync().await;
    stream = offline(&w.conn, &tablet).await;
    wait_offline(&w.server, &tablet).await;
    drop(stream);
    tablet
}

/// How many `RejoinNotice` frames `stream` holds once it is up to date.
async fn rejoin_notices(stream: &mut Stream) -> usize {
    stream.sync().await;
    let mut found = 0;
    for frame in stream.take_frames() {
        if matches!(frame, Out::RejoinNotice(_)) {
            found += 1;
        }
    }
    found
}

async fn undeliverable(server: &TestServer, device: &TestDevice) -> bool {
    let id = device.device_id.to_vec();
    server
        .query(move |db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM inactive_devices WHERE device_id = ?1)",
                [id],
                |r| r.get(0),
            )
        })
        .await
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: direct-messages/inactivity-across-groups
#[tokio::test]
async fn a_full_queue_prompts_nobody() {
    let mut w = small_queue_world().await;
    let tablet = tablet_offline(&mut w).await;

    for n in 0..4u8 {
        say(&mut w.phone, &mut w.phone_stream, &[n]).await;
        for (device, stream) in [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.laptop, &mut w.laptop_stream),
        ] {
            stream.acknowledge_message(device).await;
        }
    }
    assert!(undeliverable(&w.server, &tablet).await);

    assert_eq!(rejoin_notices(&mut w.admin_stream).await, 0);
    assert_eq!(rejoin_notices(&mut w.laptop_stream).await, 0);
    w.server.sweep().await;
    assert_eq!(rejoin_notices(&mut w.admin_stream).await, 0);
    assert_eq!(rejoin_notices(&mut w.laptop_stream).await, 0);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    assert_eq!(rejoin_notices(&mut w.admin_stream).await, 0);
    assert_eq!(rejoin_notices(&mut w.laptop_stream).await, 0);
}

/// The `server_seq` of every entry queued for `device`, in order.
async fn queued(server: &TestServer, device: &TestDevice) -> Vec<u64> {
    let id = device.device_id.to_vec();
    server
        .query(move |db| {
            let mut stmt = db.prepare(
                "SELECT server_seq FROM deliveries WHERE device_id = ?1 ORDER BY server_seq",
            )?;
            let rows = stmt.query_map([id], |r| r.get::<_, i64>(0))?;
            rows.map(|r| r.map(|n| n as u64)).collect()
        })
        .await
}

// spec: message-delivery/per-device-queues
// spec: group-membership/inactive-devices-are-kept-out
#[tokio::test]
async fn a_full_device_keeps_its_queue_and_reads_it_while_new_messages_come() {
    let mut w = small_queue_world().await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    let mut kept = Vec::new();
    for text in [b"1", b"2", b"3"] {
        kept.push(say(&mut w.admin, &mut w.admin_stream, text).await);
    }
    say(&mut w.admin, &mut w.admin_stream, b"4, not kept").await;
    assert!(undeliverable(&w.server, &w.phone).await);
    assert_eq!(queued(&w.server, &w.phone).await, kept);

    // Back, with a full queue it has not read yet: what is sent meanwhile is
    // queued behind it, and the phone is not marked again.
    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert!(matches!(w.phone_stream.next().await, Out::RemovedNotice(_)));
    for text in [b"5", b"6"] {
        kept.push(say(&mut w.admin, &mut w.admin_stream, text).await);
    }
    assert!(!undeliverable(&w.server, &w.phone).await);
    for (seq, text) in kept.iter().zip([b"1", b"2", b"3", b"5", b"6"]) {
        let got = w.phone_stream.envelope().await;
        assert_eq!(got.server_seq, *seq);
        assert_eq!(w.phone.read_message(&got.ciphertext), text);
        w.phone_stream.ack(got.server_seq).await;
    }
    w.phone_stream.sync().await;
    assert!(queued(&w.server, &w.phone).await.is_empty());
    assert!(!undeliverable(&w.server, &w.phone).await);
}

// spec: message-delivery/per-device-queues
#[tokio::test]
async fn a_connected_device_that_never_acks_is_still_bounded() {
    let mut w = small_queue_world().await;
    for n in 0..6u8 {
        say(&mut w.admin, &mut w.admin_stream, &[n]).await;
    }
    assert!(!undeliverable(&w.server, &w.phone).await);
    assert_eq!(queued(&w.server, &w.phone).await.len(), 6);
    say(&mut w.admin, &mut w.admin_stream, b"one too many").await;
    assert!(undeliverable(&w.server, &w.phone).await);
    assert_eq!(queued(&w.server, &w.phone).await.len(), 6);
}

/// Asserts that every device's stored queue length is what a count of its
/// application entries says, and returns `device`'s.
async fn checked_length(server: &TestServer, device: &TestDevice, step: &str) -> i64 {
    let id = device.device_id.to_vec();
    let (lengths, own) = server
        .query(move |db| {
            let mut stmt = db.prepare(
                "SELECT v.device_id, coalesce(q.length, 0),
                        (SELECT count(*) FROM deliveries d
                         JOIN envelopes e ON e.server_seq = d.server_seq
                         WHERE d.device_id = v.device_id AND e.kind = 1)
                 FROM devices v LEFT JOIN application_queue q ON q.device_id = v.device_id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?;
            let lengths: Vec<_> = rows.collect::<Result<_, _>>()?;
            let own = lengths
                .iter()
                .find(|(device, ..)| *device == id)
                .map(|(_, stored, _)| *stored);
            Ok((lengths, own))
        })
        .await;
    for (_, stored, counted) in lengths {
        assert_eq!(stored, counted, "after {step}");
    }
    own.check("the device's row")
}

// spec: message-delivery/per-device-queues
#[tokio::test]
async fn the_stored_queue_length_matches_a_count_on_every_path() {
    const NAMED: &[u8] = b"weekend-named-gr";
    let mut w = world().await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    assert_eq!(checked_length(&w.server, &w.phone, "the start").await, 0);

    let first = say(&mut w.admin, &mut w.admin_stream, b"1").await;
    say(&mut w.admin, &mut w.admin_stream, b"2").await;
    let doomed = envelope(
        Kind::Application,
        w.admin.epoch(),
        w.admin.message(b"doomed"),
    );
    let doomed_id = doomed.msg_id.clone();
    w.admin_stream.accepted(doomed).await;
    assert_eq!(checked_length(&w.server, &w.phone, "three sends").await, 3);

    // The delete itself is queued, the message it names is not any more.
    let mut delete = envelope(
        Kind::Application,
        w.admin.epoch(),
        w.admin.message(b"<delete>"),
    );
    delete.deletes = Some(pb::DeleteTarget {
        target_sender: Some(w.admin.device_ref()),
        target_msg_id: doomed_id,
    });
    w.admin_stream.accepted(delete).await;
    assert_eq!(checked_length(&w.server, &w.phone, "a retract").await, 3);

    // A commit is queued but not counted.
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    w.admin_stream
        .accepted(commit_envelope(epoch, update, None))
        .await;
    w.admin.confirm();
    assert_eq!(queued(&w.server, &w.phone).await.len(), 4);
    assert_eq!(checked_length(&w.server, &w.phone, "a commit").await, 3);

    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert_eq!(w.phone_stream.envelope().await.server_seq, first);
    w.phone_stream.ack(first).await;
    w.phone_stream.sync().await;
    assert_eq!(checked_length(&w.server, &w.phone, "an ack").await, 2);

    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    w.server.clock.advance(31 * DAY);
    w.server.sweep().await;
    assert_eq!(queued(&w.server, &w.phone).await.len(), 1);
    assert_eq!(checked_length(&w.server, &w.phone, "expiry").await, 0);
    w.server.clock.advance(30 * DAY);
    w.server.sweep().await;
    assert!(queued(&w.server, &w.phone).await.is_empty());
    assert_eq!(
        checked_length(&w.server, &w.phone, "commit-log expiry").await,
        0
    );

    // A named group closes with an entry still queued in it.
    w.phone_stream = reconnect(&w.conn, &mut w.phone).await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    say(&mut w.admin, &mut w.admin_stream, b"in the lobby").await;
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(NAMED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
    let phone = w.phone.device_id.to_vec();
    w.server
        .query(move |db| {
            let seq: i64 = db.query_row(
                "UPDATE sequence SET last_server_seq = last_server_seq + 1
                 RETURNING last_server_seq",
                [],
                |r| r.get(0),
            )?;
            db.execute(
                "INSERT INTO envelopes
                    (server_seq, msg_id, kind, epoch, ciphertext, accepted_at, group_id)
                 VALUES (?1, randomblob(16), 1, 0, x'00', 0, ?2)",
                params![seq, NAMED],
            )?;
            db.execute(
                "INSERT INTO deliveries (device_id, server_seq, welcome) VALUES (?1, ?2, 0)",
                params![phone, seq],
            )
        })
        .await;
    assert_eq!(checked_length(&w.server, &w.phone, "two groups").await, 2);
    w.conn
        .admin()
        .close_group(authed(
            w.admin.token(),
            pb::CloseGroupRequest {
                group_id: NAMED.to_vec(),
            },
        ))
        .await
        .check("CloseGroup");
    assert_eq!(checked_length(&w.server, &w.phone, "a close").await, 1);

    // Bob deletes his account: his phone is revoked and its queue dropped.
    w.conn
        .devices()
        .delete_account(authed(w.phone.token(), pb::DeleteAccountRequest {}))
        .await
        .check("DeleteAccount");
    assert_eq!(checked_length(&w.server, &w.phone, "a deletion").await, 0);

    // Alice is removed: her laptop is revoked, and its queue left to expire.
    let before = checked_length(&w.server, &w.laptop, "the laptop's queue").await;
    assert!(before > 0);
    w.conn
        .admin()
        .remove_user(authed(
            w.admin.token(),
            pb::RemoveUserRequest {
                user_id: Some(w.alice.pb_user_id()),
            },
        ))
        .await
        .check("RemoveUser");
    let after = checked_length(&w.server, &w.laptop, "a removal").await;
    assert_eq!(after, before);

    // The lobby is seeded anew with those entries still queued.
    let report = admin_reset::reset_admin(
        &w.server.state.store,
        &w.server.state.config,
        w.server.clock_now(),
    )
    .await
    .check("admin reset");
    assert!(report.lobby_reseeded);
    assert_eq!(checked_length(&w.server, &w.laptop, "a reseed").await, 0);
}

// spec: message-delivery/per-device-queues
#[tokio::test]
async fn an_upgrade_counts_the_queues_it_finds() {
    let mut w = world().await;
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    say(&mut w.admin, &mut w.admin_stream, b"1").await;
    say(&mut w.admin, &mut w.admin_stream, b"2").await;
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    w.admin_stream
        .accepted(commit_envelope(epoch, update, None))
        .await;
    w.admin.confirm();
    for _ in 0..3 {
        receive(&mut w.laptop_stream, &mut w.laptop).await;
    }
    w.laptop_stream.sync().await;

    // The database as the version before the stored lengths left it.
    w.server
        .query(|db| {
            db.execute_batch(
                "DROP TRIGGER deliveries_queue_length_insert;
                 DROP TRIGGER deliveries_queue_length_delete;
                 DROP TABLE application_queue;",
            )?;
            db.execute_batch(include_str!(
                "../../src/store/migrations/0034_queue_lengths.sql"
            ))
        })
        .await;
    assert_eq!(checked_length(&w.server, &w.phone, "the upgrade").await, 2);
    assert_eq!(checked_length(&w.server, &w.laptop, "the upgrade").await, 0);
    say(&mut w.admin, &mut w.admin_stream, b"3").await;
    assert_eq!(checked_length(&w.server, &w.phone, "a send").await, 3);
}

// spec: group-membership/re-add-into-a-dm-or-named-group
// spec: group-membership/inactive-devices-are-kept-out
#[tokio::test]
async fn an_explicit_ask_still_prompts_the_admin() {
    let mut w = small_queue_world().await;
    w.phone_stream.sync().await;
    let response = w
        .conn
        .keys()
        .request_readd(authed(
            w.phone.token(),
            pb::RequestReaddRequest {
                refused_welcome_seq: 0,
                reason: "a commit could not be applied".into(),
                key_packages: (0..5).map(|_| w.phone.key_package()).collect(),
                last_resort_key_package: w.phone.key_package(),
                group_id: Vec::new(),
            },
        ))
        .await
        .check("RequestReadd")
        .into_inner();
    assert_eq!(response.outcome(), pb::ReaddOutcome::Asked);
    match w.admin_stream.next().await {
        Out::RejoinNotice(notice) => {
            assert_eq!(notice.group_id, GROUP_ID);
            assert_eq!(notice.device, Some(w.phone.device_ref()));
        }
        other => panic!("expected a rejoin notice, got {other:?}"),
    }
}
