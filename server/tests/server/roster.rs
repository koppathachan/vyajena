//! group-roster: Roster of record; Pseudonymous member reference; Reconciler
//! surfaces drift (change `roster-of-record`). A device presents a per-group
//! `member_ref` that the server records as intent; the roster is written only by
//! an explicit add or remove, never by inactivity; and the reconciler reports
//! drift between the roster and the MLS tree without committing anything.

use std::time::Duration;

use rusqlite::{OptionalExtension, params};

use crate::support::Check;
use crate::support::clients::{TestDevice, TestUser};
use crate::support::harness::authed;
use crate::support::messaging::{GROUP_ID, World, offline, wait_offline, world};
use crate::support::pb;
use server::membership::roster;

const DAY: Duration = Duration::from_secs(24 * 3600);

/// Presents `device`'s per-group `member_ref` (derived from `user`'s identity
/// secret, signed under the device auth key).
async fn present(
    w: &World,
    user: &TestUser,
    device: &TestDevice,
) -> Result<tonic::Response<pb::PresentMemberRefResponse>, tonic::Status> {
    let reference = protocol::group_roster::member_ref(&user.identity.to_bytes(), GROUP_ID);
    let signature =
        protocol::group_roster::sign_member_ref_proof(&device.auth, &reference, GROUP_ID);
    w.conn
        .keys()
        .present_member_ref(authed(
            device.token(),
            pb::PresentMemberRefRequest {
                proof: Some(pb::MemberRefProof {
                    member_ref: reference.to_vec(),
                    group_id: GROUP_ID.to_vec(),
                    signature: signature.to_vec(),
                }),
            },
        ))
        .await
}

/// `Some(removed_at)` if `user` has a roster entry (inner `None` = active), or
/// `None` if there is no entry at all.
async fn roster_entry(w: &World, user: &TestUser) -> Option<Option<i64>> {
    let reference =
        protocol::group_roster::member_ref(&user.identity.to_bytes(), GROUP_ID).to_vec();
    w.server
        .query(move |db| {
            db.query_row(
                "SELECT removed_at FROM group_membership WHERE group_id = ?1 AND member_ref = ?2",
                params![GROUP_ID, reference],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()
        })
        .await
}

async fn reconcile_drift(w: &World) -> roster::Drift {
    w.server
        .query(|db| Ok(roster::reconcile(db, GROUP_ID).expect("reconcile")))
        .await
}

async fn tree_size(w: &World) -> i64 {
    w.server
        .query(|db| {
            db.query_row(
                "SELECT count(*) FROM mls_members WHERE group_id = ?1",
                params![GROUP_ID],
                |row| row.get(0),
            )
        })
        .await
}

// spec: group-roster/roster-of-record
#[tokio::test]
async fn present_records_the_member_in_the_roster() {
    let w = world().await;
    present(&w, &w.alice, &w.laptop)
        .await
        .check("PresentMemberRef");
    // The entry exists and is active (no tombstone).
    assert_eq!(roster_entry(&w, &w.alice).await, Some(None));
}

// spec: group-roster/pseudonymous-member-reference
#[tokio::test]
async fn a_forged_proof_is_rejected() {
    let w = world().await;
    let reference = protocol::group_roster::member_ref(&w.alice.identity.to_bytes(), GROUP_ID);
    // Signed with another device's auth key, so it fails against the caller's
    // pinned certificate.
    let signature =
        protocol::group_roster::sign_member_ref_proof(&w.phone.auth, &reference, GROUP_ID);
    let result = w
        .conn
        .keys()
        .present_member_ref(authed(
            w.laptop.token(),
            pb::PresentMemberRefRequest {
                proof: Some(pb::MemberRefProof {
                    member_ref: reference.to_vec(),
                    group_id: GROUP_ID.to_vec(),
                    signature: signature.to_vec(),
                }),
            },
        ))
        .await;
    assert!(result.is_err(), "a forged proof must be refused");
    assert_eq!(
        roster_entry(&w, &w.alice).await,
        None,
        "nothing is recorded"
    );
}

// spec: group-roster/roster-of-record
#[tokio::test]
async fn an_explicit_remove_tombstones_the_entry() {
    let w = world().await;
    present(&w, &w.alice, &w.laptop)
        .await
        .check("PresentMemberRef");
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
    // Kept as a tombstone: the entry is present with removed_at set.
    assert!(
        matches!(roster_entry(&w, &w.alice).await, Some(Some(_))),
        "an explicit remove tombstones the entry"
    );
}

// spec: group-roster/roster-of-record
#[tokio::test]
async fn inactivity_does_not_touch_the_roster() {
    let mut w = world().await;
    present(&w, &w.alice, &w.laptop)
        .await
        .check("PresentMemberRef");
    w.laptop_stream = offline(&w.conn, &w.laptop).await;
    wait_offline(&w.server, &w.laptop).await;
    w.server.clock.advance(7 * DAY + Duration::from_secs(60));
    w.server.sweep().await;
    // Undeliverable, but still an active member of the roster of record.
    assert_eq!(roster_entry(&w, &w.alice).await, Some(None));
}

// spec: group-roster/reconciler-surfaces-drift
#[tokio::test]
async fn the_reconciler_reports_a_missing_member_and_commits_nothing() {
    let w = world().await;
    present(&w, &w.alice, &w.laptop)
        .await
        .check("PresentMemberRef");
    let before = tree_size(&w).await;
    // Alice's leaf disappears from the tree without a revoke (a collapse).
    let id = w.laptop.device_id.to_vec();
    w.server
        .query(move |db| {
            db.execute(
                "DELETE FROM mls_members WHERE group_id = ?1 AND device_id = ?2",
                params![GROUP_ID, id],
            )
        })
        .await;
    let drift = reconcile_drift(&w).await;
    assert!(
        drift.missing.contains(&w.laptop.device_id),
        "the reconciler surfaces the missing member"
    );
    // It commits nothing: the roster entry stays active and the tree only lost
    // the leaf we deleted by hand.
    assert_eq!(roster_entry(&w, &w.alice).await, Some(None));
    assert_eq!(tree_size(&w).await, before - 1);
}

// spec: group-roster/reconciler-surfaces-drift
#[tokio::test]
async fn a_normal_join_raises_no_remove_prompt() {
    let w = world().await;
    present(&w, &w.alice, &w.laptop)
        .await
        .check("PresentMemberRef");
    present(&w, &w.bob, &w.phone)
        .await
        .check("PresentMemberRef");
    let drift = reconcile_drift(&w).await;
    assert!(
        drift.extra.is_empty(),
        "a normal join must not be flagged as an extra device"
    );
    assert!(drift.missing.is_empty());
}
