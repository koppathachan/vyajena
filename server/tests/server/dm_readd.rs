//! group-membership: Re-add into a DM or named group (change `dm-welcome-recovery`),
//! the server's side. A device stuck out of a DM — a member of it on the server but
//! holding no usable local group — asks `Keys.RequestReadd` naming the DM's
//! `group_id`; the server checks membership against that group and tells the other
//! member (not an admin) to re-add it. The core end to end is in client/tests.

use crate::support::clients::TestDevice;
use crate::support::harness::{Conn, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, World, commit_envelope_in, offline, reconnect, wait_offline, world,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, pb, server_external_sender};

const DM_ID: &[u8] = b"alice-and-bob-dm";
const REASON: &str = "a DM Welcome could not be used";

fn dm_users() -> (&'static str, &'static str) {
    ("alice@chat", "bob@chat")
}

async fn v2_world() -> World {
    let w = world().await;
    w.laptop.upload_dm_key_packages(&w.conn, 10).await;
    w.phone.upload_dm_key_packages(&w.conn, 10).await;
    w
}

/// Alice's laptop opens the Alice–Bob DM.
async fn open_dm(w: &mut World) {
    let server = server_external_sender(&w.conn).await;
    let request = w
        .laptop
        .create_dm(DM_ID, &server, dm_users(), w.bob.pb_user_id());
    w.conn
        .dms()
        .create_dm(authed(w.laptop.token(), request))
        .await
        .check("CreateDm");
}

/// Alice's laptop adds Bob's phone to the DM, but the phone does NOT join (a core
/// that could not use its Welcome): the phone is a DM member on the server yet
/// holds no local DM group. Returns the Welcome's `server_seq`, which the phone
/// acks (as a core that refused the Welcome has).
async fn add_bob_without_joining(w: &mut World) -> u64 {
    let key_packages: Vec<Vec<u8>> = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            w.laptop.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(w.bob.pb_user_id()),
                device_ids: vec![],
                group_id: DM_ID.to_vec(),
            },
        ))
        .await
        .check("fetch for the DM")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect();
    assert_eq!(key_packages.len(), 1);
    let epoch = w.laptop.epoch();
    let (commit, welcome) = w.laptop.add(&key_packages);
    let seq = w
        .laptop_stream
        .accepted(commit_envelope_in(
            DM_ID,
            epoch,
            commit,
            Some((welcome, &[&w.phone])),
        ))
        .await;
    w.laptop.confirm();
    // The phone receives the Welcome but refuses it: it acks without joining.
    let got = w.phone_stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    assert_eq!(got.group_id, DM_ID);
    w.phone_stream.ack_in(DM_ID, got.server_seq).await;
    seq
}

/// `device` asks to be re-added into `group_id` with fresh KeyPackages.
async fn ask_in(
    conn: &Conn,
    device: &TestDevice,
    group_id: &[u8],
    refused_welcome_seq: u64,
) -> pb::ReaddOutcome {
    let key_packages: Vec<Vec<u8>> = (0..10).map(|_| device.key_package()).collect();
    conn.keys()
        .request_readd(authed(
            device.token(),
            pb::RequestReaddRequest {
                refused_welcome_seq,
                reason: REASON.into(),
                key_packages,
                last_resort_key_package: device.key_package(),
                group_id: group_id.to_vec(),
            },
        ))
        .await
        .check("RequestReadd")
        .into_inner()
        .outcome()
}

/// The next frames on `stream` after a DM re-add ask: the server's external Remove
/// of the stuck leaf in the DM, and the `RejoinNotice` for it, in either order.
async fn hears_rejoin(stream: &mut Stream) -> pb::DeviceRef {
    let mut rejoin = None;
    let mut proposal = false;
    while rejoin.is_none() || !proposal {
        match stream.next().await {
            Out::RejoinNotice(notice) => {
                assert_eq!(notice.group_id, DM_ID);
                rejoin = notice.device;
            }
            Out::Envelope(envelope) if envelope.kind == Kind::Proposal as i32 => {
                assert_eq!(envelope.group_id, DM_ID);
                assert_eq!(envelope.sender, None);
                stream.ack_in(DM_ID, envelope.server_seq).await;
                proposal = true;
            }
            other => panic!("expected a DM proposal and a rejoin notice, got {other:?}"),
        }
    }
    rejoin.check("rejoin device")
}

// spec: group-membership/re-add-into-a-dm-or-named-group
#[tokio::test]
async fn stuck_dm_member_is_re_added_by_the_peer() {
    let mut w = v2_world().await;
    open_dm(&mut w).await;
    let welcome_seq = add_bob_without_joining(&mut w).await;

    // Bob's phone is a DM member on the server but holds no local DM group. It asks
    // to be re-added, naming the DM — not the lobby.
    let outcome = ask_in(&w.conn, &w.phone, DM_ID, welcome_seq).await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);

    // Alice's laptop — the other DM member, NOT an admin — is told to re-add it.
    assert_eq!(
        hears_rejoin(&mut w.laptop_stream).await,
        w.phone.device_ref()
    );

    // The ask did not mark the phone globally inactive (it is fine in the lobby).
    let inactive: i64 = w
        .server
        .query(|db| db.query_row("SELECT count(*) FROM inactive_devices", [], |r| r.get(0)))
        .await;
    assert_eq!(inactive, 0, "a DM re-add must not mark the device inactive");
}

// spec: group-membership/re-add-into-a-dm-or-named-group
#[tokio::test]
async fn a_non_member_of_the_dm_cannot_ask_for_it() {
    let mut w = v2_world().await;
    open_dm(&mut w).await;
    // The admin is not in the Alice–Bob DM.
    let outcome = ask_in(&w.conn, &w.admin, DM_ID, 0).await;
    assert_eq!(outcome, pb::ReaddOutcome::NotAMember);
}

// spec: group-membership/re-add-into-a-dm-or-named-group
#[tokio::test]
async fn an_empty_group_id_is_still_the_lobby() {
    let mut w = world().await;
    w.phone_stream.sync().await;
    // Bob's phone is a lobby member; an empty group_id re-adds into the lobby as before.
    let outcome = ask_in(&w.conn, &w.phone, b"", 1).await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);
    // The admin is told to re-add the phone into the lobby, exactly as before.
    hears_rejoin_in_lobby(&mut w.admin_stream).await;
}

// spec: group-membership/a-re-add-request-costs-no-lobby-leaf
#[tokio::test]
async fn an_ask_by_the_lobbys_own_id_costs_no_leaf() {
    let mut w = world().await;
    w.phone_stream.sync().await;
    w.admin_stream = offline(&w.conn, &w.admin).await;
    wait_offline(&w.server, &w.admin).await;
    let outcome = ask_in(&w.conn, &w.phone, GROUP_ID, 1).await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);
    w.laptop_stream.sync().await;
    w.laptop_stream.assert_quiet().await;
    let phone = w.phone.device_id.to_vec();
    let leaves: i64 = w
        .server
        .query(move |db| {
            db.query_row(
                "SELECT count(*) FROM mls_members m JOIN mls_groups g ON g.group_id = m.group_id
                 WHERE g.kind = 'system' AND m.device_id = ?1",
                [phone],
                |row| row.get(0),
            )
        })
        .await;
    assert_eq!(leaves, 1);

    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    hears_rejoin_in_lobby(&mut w.admin_stream).await;
}

async fn hears_rejoin_in_lobby(stream: &mut Stream) {
    loop {
        match stream.next().await {
            Out::RejoinNotice(_) => return,
            Out::Envelope(e) if e.kind == Kind::Proposal as i32 => {
                stream.ack(e.server_seq).await;
            }
            other => panic!("expected a lobby proposal and rejoin notice, got {other:?}"),
        }
    }
}

// spec: message-delivery/commit-log
#[tokio::test]
async fn a_same_device_re_add_queues_one_delivery_not_two() {
    // A single commit that Removes and re-Adds the SAME still-active member (a
    // welcome-recovery re-add of a device the server still counts as a DM member):
    // the device is BOTH a recipient of the commit AND an added device. The server
    // must queue it exactly ONE delivery — its Welcome — never a duplicate
    // (device_id, server_seq), which the `deliveries` primary key rejects, failing
    // the whole write and tearing down the committer's stream (admin-flap
    // investigation 2026-11-29; change `dm-welcome-recovery`).
    let mut w = v2_world().await;
    open_dm(&mut w).await;
    let welcome_seq = add_bob_without_joining(&mut w).await;

    // Bob's phone asks to be re-added; the server issues its external Remove of the
    // stuck leaf and tells the laptop (the peer) to re-add.
    let outcome = ask_in(&w.conn, &w.phone, DM_ID, welcome_seq).await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);

    // The laptop receives the server's Remove proposal (and the rejoin notice) and
    // stores the proposal, so its next commit carries it.
    let mut got_rejoin = false;
    let mut got_proposal = false;
    while !got_rejoin || !got_proposal {
        match w.laptop_stream.next().await {
            Out::RejoinNotice(notice) => {
                assert_eq!(notice.group_id, DM_ID);
                got_rejoin = true;
            }
            Out::Envelope(e) if e.kind == Kind::Proposal as i32 => {
                assert_eq!(e.group_id, DM_ID);
                assert_eq!(e.sender, None);
                w.laptop.receive_proposal(&e.ciphertext);
                w.laptop_stream.ack_in(DM_ID, e.server_seq).await;
                got_proposal = true;
            }
            other => panic!("expected a DM proposal and a rejoin notice, got {other:?}"),
        }
    }

    // Laptop builds ONE commit: the server's Remove (consumed) + a fresh Add of the
    // same still-active device (a DM-capable KeyPackage the phone holds).
    let fresh = w.phone.dm_key_package();
    let epoch = w.laptop.epoch();
    let (commit, welcome) = w.laptop.commit_add_consuming_proposals(&fresh);
    let seq = w
        .laptop_stream
        .accepted(commit_envelope_in(
            DM_ID,
            epoch,
            commit,
            Some((welcome, &[&w.phone])),
        ))
        .await;
    w.laptop.confirm();

    // The phone gets its Welcome for the re-add — exactly one entry for the commit,
    // not a duplicate. (It also receives the server's external Remove proposal, which
    // a stuck device cannot use; drain it first.)
    let got = loop {
        let e = w.phone_stream.envelope().await;
        if e.kind == Kind::Welcome as i32 {
            break e;
        }
        assert_eq!(
            e.kind,
            Kind::Proposal as i32,
            "only the Remove proposal precedes the Welcome"
        );
        w.phone_stream.ack_in(DM_ID, e.server_seq).await;
    };
    assert_eq!(got.group_id, DM_ID);
    assert_eq!(got.server_seq, seq);
    w.phone_stream.ack_in(DM_ID, got.server_seq).await;
    w.phone_stream.assert_quiet().await;
}

// spec: group-membership/re-add-request-limit-per-group
#[tokio::test]
async fn the_daily_re_add_limit_counts_each_group_apart() {
    use protocol::group_membership::MAX_READD_REQUESTS_PER_DAY;
    let mut w = v2_world().await;
    open_dm(&mut w).await;
    let welcome_seq = add_bob_without_joining(&mut w).await;
    // Bob's phone uses up its asks for the DM...
    for _ in 0..MAX_READD_REQUESTS_PER_DAY {
        assert_eq!(
            ask_in(&w.conn, &w.phone, DM_ID, welcome_seq).await,
            pb::ReaddOutcome::Asked
        );
    }
    assert_eq!(
        ask_in(&w.conn, &w.phone, DM_ID, welcome_seq).await,
        pb::ReaddOutcome::LimitReached
    );
    // ...and may still ask for another group (the lobby) the same day.
    w.phone_stream.sync().await;
    assert_eq!(
        ask_in(&w.conn, &w.phone, b"", 0).await,
        pb::ReaddOutcome::Asked
    );
}

/// The laptop's next connect, after its peer's phone asked while it was away:
/// the DM proposal and the re-add prompt for the phone.
async fn laptop_away_while_phone_asks(w: &mut World, refused_seq: u64) {
    w.laptop_stream = offline(&w.conn, &w.laptop).await;
    wait_offline(&w.server, &w.laptop).await;
    assert_eq!(
        ask_in(&w.conn, &w.phone, DM_ID, refused_seq).await,
        pb::ReaddOutcome::Asked
    );
    w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
    assert_eq!(
        hears_rejoin(&mut w.laptop_stream).await,
        w.phone.device_ref()
    );
}

// spec: group-membership/re-add-into-a-dm-or-named-group
// spec: group-membership/advisory-prompts-are-not-repeated
#[tokio::test]
async fn an_offline_confirmer_is_prompted_once_per_ask() {
    let mut w = v2_world().await;
    open_dm(&mut w).await;
    let seq = add_bob_without_joining(&mut w).await;
    laptop_away_while_phone_asks(&mut w, seq).await;

    // Later connects in the same epoch carry no further prompt for that ask.
    for _ in 0..2 {
        w.laptop_stream = reconnect(&w.conn, &mut w.laptop).await;
        w.laptop_stream.sync().await;
        w.laptop_stream.assert_quiet().await;
    }

    // A fresh ask reaches the confirmer that was away once more.
    laptop_away_while_phone_asks(&mut w, seq).await;
}
