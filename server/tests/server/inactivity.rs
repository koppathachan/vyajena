//! group-membership: Inactive devices are kept out; Automatic re-add;
//! key-directory: Replenishment signal. Over `Messaging.Connect`, with the
//! manual clock standing in for a month in a drawer.

use std::time::{Duration, SystemTime};

use crate::support::clients::{TestDevice, TestUser};
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{
    Stream, World, commit_envelope, fetch, offline, receive, reconnect, say, wait_offline, world,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, create_invite, invite_user, pb, register};
use server::membership::GroupState;

const DAY: Duration = Duration::from_secs(24 * 3600);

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

async fn inactive_count(server: &TestServer) -> i64 {
    server
        .query(|db| db.query_row("SELECT count(*) FROM inactive_devices", [], |r| r.get(0)))
        .await
}

/// Bob's phone goes offline; five days later it misses the admin's message M.
/// The admin, the laptop and `others` keep connecting. 30 days and a minute after
/// it left, the sweep marks the phone inactive; M is still queued for it. Returns
/// when it was marked.
async fn phone_in_drawer(
    w: &mut World,
    others: &mut [(&mut TestDevice, &mut Stream)],
) -> SystemTime {
    w.phone_stream = offline(&w.conn, &w.phone).await;
    wait_offline(&w.server, &w.phone).await;
    w.server.clock.advance(5 * DAY);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    for (device, stream) in others.iter_mut() {
        **stream = reconnect(&w.conn, device).await;
    }
    say(
        &mut w.admin,
        &mut w.admin_stream,
        b"M, which the phone misses",
    )
    .await;
    receive(&mut w.laptop_stream, &mut w.laptop).await;
    for (device, stream) in others.iter_mut() {
        receive(stream, device).await;
    }
    w.server.clock.advance(25 * DAY + Duration::from_secs(60));
    w.server.sweep().await;
    w.server.clock_now()
}

/// Bob's phone, back on `w.phone_stream`, reads M.
async fn reads_m(w: &mut World) {
    let m = w.phone_stream.envelope().await;
    assert_eq!(m.kind, Kind::Application as i32);
    assert_eq!(
        w.phone.read_message(&m.ciphertext),
        b"M, which the phone misses"
    );
    w.phone_stream.ack(m.server_seq).await;
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: group-membership/liveness-never-ends-a-membership
#[tokio::test]
async fn phone_left_in_a_drawer_is_undeliverable() {
    let mut w = world().await;
    let marked_at = phone_in_drawer(&mut w, &mut []).await;

    // Undeliverable: what is queued for it stays, nothing more is queued, and
    // the missed-since stamp says from when.
    assert_eq!(inactive_count(&w.server).await, 1);
    assert_eq!(queued(&w.server, &w.phone).await, 1);
    let missed: i64 = w
        .server
        .query(|db| {
            db.query_row("SELECT missed_since FROM inactive_devices", [], |r| {
                r.get(0)
            })
        })
        .await;
    assert_eq!(missed, server::runtime::clock::unix_millis(marked_at));

    // Liveness never ends a membership: the server owes no Remove, so no
    // `pi_removes` row, and the phone stays a member. The members reconnect and
    // hear no proposal; a new message is simply not queued for the phone.
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
    assert!(is_member(&w.server, &w.phone).await);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    say(&mut w.laptop, &mut w.laptop_stream, b"M2").await;
    assert_eq!(queued(&w.server, &w.phone).await, 1);
    assert!(is_member(&w.server, &w.phone).await);
}

/// Commits the pending change of `w.admin`, which `commit` built, and returns
/// its `server_seq`.
async fn admin_commits(w: &mut World, epoch: u64, commit: Vec<u8>) -> u64 {
    let seq = w
        .admin_stream
        .accepted(commit_envelope(epoch, commit, None))
        .await;
    w.admin.confirm();
    seq
}

// The phone is undeliverable while the lobby moves on: a commit, then the
// server's own Remove proposal for a re-keyed user. It returns between that
// proposal and the commit that refers to it, and follows every step.
// spec: message-delivery/handshakes-issued-while-undeliverable
// spec: message-delivery/undeliverable-member-still-has-its-commits
#[tokio::test]
async fn handshakes_issued_while_undeliverable_are_waiting_on_return() {
    let mut w = world().await;
    let marked_at = phone_in_drawer(&mut w, &mut []).await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;

    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    let first = admin_commits(&mut w, epoch, update).await;
    say(&mut w.admin, &mut w.admin_stream, b"not kept for the phone").await;
    let invite = create_invite(&w.conn, &w.admin, "alice").await.invite;
    let alice = TestUser::new("alice");
    register(
        &w.conn,
        &invite.check("invite").code,
        &alice,
        &alice.new_device(),
    )
    .await
    .check("Register (re-key)");
    let proposal = receive(&mut w.admin_stream, &mut w.admin).await;
    assert_eq!(proposal.kind, Kind::Proposal as i32);
    assert_eq!(inactive_count(&w.server).await, 1);

    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert_eq!(removed_since(w.phone_stream.next().await), marked_at);
    reads_m(&mut w).await;
    let got = receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!((got.kind, got.server_seq), (Kind::Commit as i32, first));
    let got = receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!(
        (got.kind, got.server_seq),
        (Kind::Proposal as i32, proposal.server_seq)
    );

    let epoch = w.admin.epoch();
    let commit = w.admin.commit_pending();
    let second = admin_commits(&mut w, epoch, commit).await;
    let got = receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!((got.kind, got.server_seq), (Kind::Commit as i32, second));
    assert_eq!(w.phone.epoch(), w.admin.epoch());

    w.phone_stream.sync().await;
    w.phone_stream.assert_quiet().await;
    assert_eq!(queued(&w.server, &w.phone).await, 0);
}

// A device that never returns costs at most `commit_log_ttl` of handshakes.
// spec: message-delivery/commit-dropped-past-the-retention-bound
#[tokio::test]
async fn handshakes_issued_while_undeliverable_expire_too() {
    let mut w = world().await;
    phone_in_drawer(&mut w, &mut []).await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    admin_commits(&mut w, epoch, update).await;
    // M and the commit.
    assert_eq!(queued(&w.server, &w.phone).await, 2);

    w.server.clock.advance(59 * DAY);
    w.server.sweep().await;
    assert_eq!(queued(&w.server, &w.phone).await, 1);
    w.server.clock.advance(2 * DAY);
    w.server.sweep().await;
    assert_eq!(queued(&w.server, &w.phone).await, 0);
    assert!(is_member(&w.server, &w.phone).await);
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

fn removed_since(frame: Out) -> SystemTime {
    match frame {
        Out::RemovedNotice(notice) => {
            assert_eq!(notice.group_id, crate::support::messaging::GROUP_ID);
            SystemTime::try_from(notice.missed_since.check("missed_since")).check("time")
        }
        other => panic!("expected a removed notice, got {other:?}"),
    }
}

fn rejoin_for(frame: Out) -> pb::DeviceRef {
    match frame {
        Out::RejoinNotice(notice) => {
            assert_eq!(notice.group_id, crate::support::messaging::GROUP_ID);
            notice.device.check("device")
        }
        other => panic!("expected a rejoin notice, got {other:?}"),
    }
}

// spec: group-membership/admin-is-told-when-a-member-goes-inactive
// spec: group-membership/inactive-devices-are-kept-out
#[tokio::test]
async fn back_from_holiday_the_phone_is_a_member_and_nobody_was_prompted() {
    let mut w = world().await;
    let marked_at = phone_in_drawer(&mut w, &mut []).await;
    w.server.clock.advance(DAY);
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;

    // Bob's phone comes back after 31 days. It is still a member — inactivity
    // never removed it — it is told it was undeliverable, with the since-when,
    // and it reads what was queued before that.
    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert_eq!(removed_since(w.phone_stream.next().await), marked_at);
    reads_m(&mut w).await;
    assert!(is_member(&w.server, &w.phone).await);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);

    w.admin_stream.sync().await;
    w.admin_stream.assert_quiet().await;
}

// group-resync G3: the "undeliverable" notice is durable. A device offline when
// the sweep marked it is still told, with the since-when, on its next connect.
// spec: group-membership/inactive-devices-are-kept-out
#[tokio::test]
async fn undeliverable_while_offline_is_told_on_next_connect() {
    let mut w = world().await;
    let marked_at = phone_in_drawer(&mut w, &mut []).await;

    // The phone was offline the whole time and was never removed. On its next
    // connect the server delivers the undeliverable notice with the since-when,
    // so the app can show it instead of leaving the user with no indication.
    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert_eq!(removed_since(w.phone_stream.next().await), marked_at);
    assert!(is_member(&w.server, &w.phone).await);
}

// The admin re-adds the phone on its own accord before it is back: the phone is
// active again, yet it still hears, once, since when messages were not kept, and
// hears it before the Welcome.
// spec: direct-messages/inactivity-across-groups
#[tokio::test]
async fn re_added_while_away_is_still_told_on_next_connect() {
    let mut w = world().await;
    let marked_at = phone_in_drawer(&mut w, &mut []).await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;

    let key_packages = fetch(&w.conn, &w.admin, &w.bob).await;
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.readd(w.phone.leaf(), &key_packages[0]);
    let seq = w
        .admin_stream
        .accepted(commit_envelope(epoch, commit, Some((welcome, &[&w.phone]))))
        .await;
    w.admin.confirm();
    assert_eq!(inactive_count(&w.server).await, 0);

    w.phone.authenticate(&w.conn).await;
    w.phone_stream = Stream::open(&w.conn, &w.phone).await;
    assert_eq!(removed_since(w.phone_stream.next().await), marked_at);
    reads_m(&mut w).await;
    let envelope = w.phone_stream.envelope().await;
    assert_eq!(envelope.kind, Kind::Welcome as i32);
    assert_eq!(envelope.server_seq, seq);
    w.phone_stream.ack(seq).await;

    w.phone_stream = reconnect(&w.conn, &mut w.phone).await;
    w.phone_stream.sync().await;
    w.phone_stream.assert_quiet().await;
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: group-membership/admin-is-told-when-a-member-goes-inactive
#[tokio::test]
async fn nobody_is_prompted_about_a_quiet_phone_on_connect() {
    let mut w = world().await;
    phone_in_drawer(&mut w, &mut []).await;
    w.server.clock.advance(DAY);
    // The admin's and laptop's streams idle out; the phone stays away.
    wait_offline(&w.server, &w.admin).await;
    wait_offline(&w.server, &w.laptop).await;
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;

    // Neither Alice's laptop nor the admin, who was offline at the sweep, hears
    // of the still-away phone, on connect or at a later sweep.
    w.server.sweep().await;
    for stream in [&mut w.laptop_stream, &mut w.admin_stream] {
        stream.sync().await;
        stream.assert_quiet().await;
    }
    assert!(is_member(&w.server, &w.phone).await);
    assert_eq!(pi_removes(&w.server, &w.phone).await, 0);
}

// spec: key-directory/replenishment-signal
#[tokio::test]
async fn low_water_mark_notice_when_the_count_drops_from_5_to_4() {
    let w = world().await;
    let (carol, phone) = invite_user(&w.conn, &w.admin, "carol").await;
    phone.upload_key_packages(&w.conn, 5).await;
    let mut stream = Stream::open(&w.conn, &phone).await;
    stream.sync().await;
    stream.assert_quiet().await;

    for remaining in [4, 3] {
        crate::support::messaging::fetch(&w.conn, &w.admin, &carol).await;
        match stream.next().await {
            Out::LowKeyPackages(low) => assert_eq!(low.remaining, remaining),
            other => panic!("expected a low-KeyPackages notice, got {other:?}"),
        }
    }
}

// spec: key-directory/replenishment-signal
#[tokio::test]
async fn device_low_on_keypackages_is_told_when_it_connects() {
    let w = world().await;
    let (_, phone) = invite_user(&w.conn, &w.admin, "carol").await;
    phone.upload_key_packages(&w.conn, 2).await;
    let mut stream = Stream::open(&w.conn, &phone).await;
    match stream.next().await {
        Out::LowKeyPackages(low) => assert_eq!(low.remaining, 2),
        other => panic!("expected a low-KeyPackages notice, got {other:?}"),
    }
}

/// Bob's phone asks to be added to the lobby again while the admin is away; the
/// admin's next connect carries the prompt for it (Re-add into a DM or named
/// group).
async fn admin_prompted_on_connect(w: &mut World) {
    w.admin_stream = offline(&w.conn, &w.admin).await;
    wait_offline(&w.server, &w.admin).await;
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
    w.admin_stream = Stream::open(&w.conn, &w.admin).await;
    assert_eq!(
        rejoin_for(w.admin_stream.next().await),
        w.phone.device_ref()
    );
}

// spec: group-membership/advisory-prompts-are-not-repeated
#[tokio::test]
async fn reconnecting_does_not_repeat_the_re_add_prompt() {
    let mut w = world().await;
    admin_prompted_on_connect(&mut w).await;

    // The lobby's epoch stays the same: later connects carry no prompt for the
    // phone, however often the admin reconnects.
    for _ in 0..3 {
        w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
        w.admin_stream.sync().await;
        w.admin_stream.assert_quiet().await;
    }
    assert!(is_member(&w.server, &w.phone).await);
}

// spec: group-membership/advisory-prompts-are-not-repeated
#[tokio::test]
async fn a_new_epoch_prompts_again() {
    let mut w = world().await;
    admin_prompted_on_connect(&mut w).await;

    // A commit moves the lobby to its next epoch while the phone still waits to
    // be added again: the admin is prompted once more on its next connect, and
    // only once.
    let epoch = w.admin.epoch();
    let update = w.admin.self_update();
    w.admin_stream
        .accepted(crate::support::messaging::commit_envelope(
            epoch, update, None,
        ))
        .await;
    w.admin.confirm();

    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    assert_eq!(
        rejoin_for(w.admin_stream.next().await),
        w.phone.device_ref()
    );
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    w.admin_stream.sync().await;
    w.admin_stream.assert_quiet().await;
}

async fn pending_remove(server: &TestServer, device: &TestDevice) -> bool {
    let id = device.device_id.to_vec();
    server
        .query(move |db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM pi_removes WHERE device_id = ?1)",
                [id],
                |r| r.get(0),
            )
        })
        .await
}

// spec: group-membership/leftover-inactivity-removes-are-not-re-add-asks
#[tokio::test]
async fn a_leftover_inactivity_remove_stops_prompting_after_the_upgrade() {
    let mut w = world().await;
    let lobby = crate::support::messaging::GROUP_ID.to_vec();
    let (phone, laptop) = (w.phone.device_id.to_vec(), w.laptop.device_id.to_vec());
    // A server from before liveness-split left a pending inactivity Remove of
    // Bob's phone (never revoked, still in the tree), and the laptop is revoked
    // with its Remove pending.
    w.server
        .query(move |db| {
            db.execute(
                "INSERT INTO pi_removes (device_id, group_id, proposed_epoch) VALUES (?1, ?2, 0)",
                rusqlite::params![phone, lobby],
            )?;
            db.execute(
                "INSERT INTO pi_removes (device_id, group_id, proposed_epoch) VALUES (?1, ?2, 0)",
                rusqlite::params![laptop, lobby],
            )?;
            db.execute(
                "UPDATE devices SET revoked_at = 1 WHERE device_id = ?1",
                [laptop],
            )
        })
        .await;
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    assert_eq!(
        rejoin_for(w.admin_stream.next().await),
        w.phone.device_ref(),
        "the leftover row reads as a re-add ask before the upgrade"
    );

    // The upgrade runs the migration on the old rows; later migrations keep
    // the schema, so only its statement runs again here.
    w.server
        .query(|db| {
            db.execute_batch("DELETE FROM advisory_prompts;")?;
            db.execute_batch(include_str!(
                "../../src/store/migrations/0028_drop_leftover_inactivity_removes.sql"
            ))
        })
        .await;
    w.server.restart().await;
    w.conn = w.server.connect().await;

    assert!(!pending_remove(&w.server, &w.phone).await);
    assert!(pending_remove(&w.server, &w.laptop).await);
    assert!(is_member(&w.server, &w.phone).await);
    // The admin hears only the revoked laptop's reissued Remove, no re-add ask.
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    match w.admin_stream.next().await {
        Out::Envelope(envelope) => {
            assert_eq!(envelope.kind, pb::envelope::Kind::Proposal as i32);
        }
        other => panic!("expected the revoked laptop's Remove, got {other:?}"),
    }
    w.admin_stream.assert_quiet().await;
}
