//! group-membership: Revoked devices leave every group (change
//! `evict-revoked-leaves`), the server's side. A re-invite re-keys a present
//! user: their old device is revoked and its leaf, signed under the old identity
//! key, no longer verifies. While that leaf sits in a group's tree every Welcome
//! built on the tree is refused, so the server issues its external Remove of the
//! leaf in every group at once, reissues it each epoch (and at the sweep, which
//! also heals a database from before this change), and announces the user's new
//! device to a DM only once the old leaf has left it. The core end to end is in
//! client/tests/reinvite_dms.rs.

use crate::support::clients::{TestDevice, TestUser};
use crate::support::harness::authed;
use crate::support::messaging::{Stream, World, add_over_stream, commit_envelope_in, fetch, world};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, create_invite, pb, register, server_external_sender};
use rusqlite::params;

const DM_ID: &[u8] = b"alice-and-bob-dm";

fn dm_users() -> (&'static str, &'static str) {
    ("alice@chat", "bob@chat")
}

/// The admin, Alice's laptop and Bob's phone in the lobby, and the Alice–Bob DM
/// with both devices in it on the server (the laptop's DM group is its current
/// one).
async fn world_with_dm() -> World {
    let mut w = world().await;
    w.laptop.upload_dm_key_packages(&w.conn, 10).await;
    w.phone.upload_dm_key_packages(&w.conn, 10).await;
    let server = server_external_sender(&w.conn).await;
    let request = w
        .laptop
        .create_dm(DM_ID, &server, dm_users(), w.bob.pb_user_id());
    w.conn
        .dms()
        .create_dm(authed(w.laptop.token(), request))
        .await
        .check("CreateDm");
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
    w.laptop_stream
        .accepted(commit_envelope_in(
            DM_ID,
            epoch,
            commit,
            Some((welcome, &[&w.phone])),
        ))
        .await;
    w.laptop.confirm();
    let got = w.phone_stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    w.phone_stream.ack_in(DM_ID, got.server_seq).await;
    w.laptop_stream.sync().await;
    w.laptop_stream.forget_join_notices();
    w
}

/// The admin re-invites present Bob; his reinstalled phone registers with a
/// fresh identity key (the re-key), which revokes his old phone. Returns the new
/// user handle and the new, authenticated device.
async fn re_key_bob(w: &World) -> (TestUser, TestDevice) {
    let code = create_invite(&w.conn, &w.admin, "bob")
        .await
        .invite
        .check("re-invite")
        .code;
    let bob = TestUser::new("bob");
    let mut phone = bob.new_device();
    register(&w.conn, &code, &bob, &phone)
        .await
        .check("Register (re-key)");
    phone.authenticate(&w.conn).await;
    (bob, phone)
}

/// The epochs the server's pending Remove of `device` is proposed in, per group,
/// as `(group_id, proposed_epoch)`.
async fn pending_removes(w: &World, device: &TestDevice) -> Vec<(Vec<u8>, i64)> {
    let id = device.device_id.to_vec();
    w.server
        .query(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, proposed_epoch FROM pi_removes WHERE device_id = ?1
                 ORDER BY group_id",
            )?;
            let rows = stmt.query_map(params![id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
        .await
}

/// The next server-signed `PROPOSAL` for the DM on `stream` (acked); other
/// frames before it (the lobby's proposal, presence) are skipped.
async fn dm_proposal(stream: &mut Stream) -> pb::Envelope {
    loop {
        match stream.next().await {
            Out::Envelope(envelope)
                if envelope.kind == Kind::Proposal as i32 && envelope.group_id == DM_ID =>
            {
                assert_eq!(envelope.sender, None, "the server is the sender");
                stream.ack_in(DM_ID, envelope.server_seq).await;
                return envelope;
            }
            _ => {}
        }
    }
}

// The re-key itself issues the Remove of the old leaf, in the lobby and in the
// DM, in the registering transaction — nobody waits for the 7-day inactivity
// mark, and the DM peer has the proposal before the new device is announced.
//
// spec: group-membership/revoked-devices-leave-every-group
#[tokio::test]
async fn a_re_key_issues_the_remove_of_the_old_leaf_in_every_group_at_once() {
    let mut w = world_with_dm().await;
    assert!(pending_removes(&w, &w.phone).await.is_empty());

    let (_bob, _new_phone) = re_key_bob(&w).await;

    let pending = pending_removes(&w, &w.phone).await;
    let groups: Vec<&[u8]> = pending.iter().map(|(group, _)| group.as_slice()).collect();
    assert_eq!(pending.len(), 2, "the lobby and the DM: {pending:?}");
    assert!(groups.contains(&DM_ID), "the DM is one of them");
    // Alice's laptop, the DM's other member, is sent the proposal.
    dm_proposal(&mut w.laptop_stream).await;
}

// A server from before this change left the old leaf in the DM with no Remove
// (the production state of 2026-11-30). The sweep finds the revoked leaf and
// issues the Remove with nobody asking — the deploy alone heals it.
//
// spec: group-membership/revoked-devices-leave-every-group
#[tokio::test]
async fn the_sweep_issues_the_remove_a_revoked_leaf_never_got() {
    let mut w = world_with_dm().await;
    let (_bob, _new_phone) = re_key_bob(&w).await;
    dm_proposal(&mut w.laptop_stream).await;
    // Rewind to the pre-fix state: the revoked leaf is in both trees, but the
    // server holds no Remove for it.
    w.server
        .query(|conn| conn.execute("DELETE FROM pi_removes", []))
        .await;
    assert!(pending_removes(&w, &w.phone).await.is_empty());

    w.server.sweep().await;

    assert_eq!(pending_removes(&w, &w.phone).await.len(), 2);
    dm_proposal(&mut w.laptop_stream).await;
}

// A proposal is only valid in its epoch. A commit that does not include the
// Remove moves the DM on; the server reissues the Remove for the new epoch.
//
// spec: group-membership/revoked-devices-leave-every-group
#[tokio::test]
async fn the_remove_of_a_revoked_leaf_is_reissued_in_each_new_epoch() {
    let mut w = world_with_dm().await;
    let (_bob, _new_phone) = re_key_bob(&w).await;
    dm_proposal(&mut w.laptop_stream).await;
    let epoch = w.laptop.epoch();
    let proposed_in = |pending: &[(Vec<u8>, i64)]| {
        pending
            .iter()
            .find(|(group, _)| group == DM_ID)
            .map(|(_, epoch)| *epoch)
    };
    assert_eq!(
        proposed_in(&pending_removes(&w, &w.phone).await),
        Some(i64::try_from(epoch).check("epoch"))
    );

    // The laptop rotates its own leaf without having seen the proposal.
    let commit = w.laptop.self_update();
    w.laptop_stream
        .accepted(commit_envelope_in(DM_ID, epoch, commit, None))
        .await;
    w.laptop.confirm();

    assert_eq!(
        proposed_in(&pending_removes(&w, &w.phone).await),
        Some(i64::try_from(epoch + 1).check("epoch"))
    );
    let reissued = dm_proposal(&mut w.laptop_stream).await;
    assert_eq!(reissued.epoch, epoch + 1);
}

// The user's new device is announced to the DM only after the old revoked leaf
// has left it: a Welcome built while the leaf is still in the tree would be
// refused by the new device. The commit that removes the leaf brings the
// announcement.
//
// spec: direct-messages/dm-members-kept-complete
#[tokio::test]
async fn the_new_device_is_announced_to_the_dm_only_after_the_old_leaf_left() {
    let mut w = world_with_dm().await;
    let (bob, mut new_phone) = re_key_bob(&w).await;
    let proposal = dm_proposal(&mut w.laptop_stream).await;

    // The new phone is DM-capable and the admin adds it to the lobby: everything
    // a DM needs before it announces a device — but the old leaf is still there.
    new_phone.upload_key_packages(&w.conn, 10).await;
    new_phone.upload_dm_key_packages(&w.conn, 10).await;
    let mut new_stream = Stream::open(&w.conn, &new_phone).await;
    let key_packages = fetch(&w.conn, &w.admin, &bob).await;
    assert_eq!(key_packages.len(), 1, "only the new phone");
    add_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        &key_packages,
        &mut [],
        &mut [(&mut new_phone, &mut new_stream)],
    )
    .await;
    w.laptop_stream.assert_no_join_notice().await;

    // The laptop commits the server's Remove of the old leaf in the DM.
    let epoch = w.laptop.epoch();
    w.laptop.receive_proposal(&proposal.ciphertext);
    let commit = w.laptop.commit_pending();
    w.laptop_stream
        .accepted(commit_envelope_in(DM_ID, epoch, commit, None))
        .await;
    w.laptop.confirm();

    let notice = w.laptop_stream.join_notice().await;
    assert_eq!(notice.group_id, DM_ID);
    assert_eq!(
        notice.device.check("device").device_id,
        new_phone.device_id.to_vec()
    );
    assert!(
        pending_removes(&w, &w.phone)
            .await
            .iter()
            .all(|(group, _)| group != DM_ID),
        "the old leaf is out of the DM; no Remove is owed there"
    );
}
