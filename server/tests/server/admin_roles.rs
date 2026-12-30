//! admin-roles on the server (change `co-admins`): the server-admin set the
//! owner-admin keeps, who may call which admin RPC, and each group's own
//! `0xF0A1` admin set with its version-6 gate.
//!
//! Cast (crate::support::messaging::World): the owner-admin (`akira`), Alice's
//! laptop and Bob's phone, all in the lobby.

use crate::support::Check;
use crate::support::clients::TestDevice;
use crate::support::harness::authed;
use crate::support::messaging::{GROUP_ID, World, commit_envelope_in, receive, world};
use crate::support::pb;
use crate::support::pb::envelope::Kind;
use crate::support::server_external_sender;
use tonic::Code;

const NAMED: &[u8] = b"weekend-named-gr";

fn user(username: &str) -> pb::UserId {
    pb::UserId {
        username: username.to_owned(),
        server_id: "chat".to_owned(),
    }
}

async fn promote(w: &World, caller: &TestDevice, username: &str) -> Result<(), tonic::Status> {
    w.conn
        .admin()
        .promote_server_admin(authed(
            caller.token(),
            pb::PromoteServerAdminRequest {
                user_id: Some(user(username)),
            },
        ))
        .await
        .map(|_| ())
}

async fn demote(w: &World, caller: &TestDevice, username: &str) -> Result<(), tonic::Status> {
    w.conn
        .admin()
        .demote_server_admin(authed(
            caller.token(),
            pb::DemoteServerAdminRequest {
                user_id: Some(user(username)),
            },
        ))
        .await
        .map(|_| ())
}

async fn invite(w: &World, caller: &TestDevice, username: &str) -> Result<(), tonic::Status> {
    w.conn
        .admin()
        .create_invite(authed(
            caller.token(),
            pb::CreateInviteRequest {
                username: username.to_owned(),
                challenge_question: String::new(),
                ..Default::default()
            },
        ))
        .await
        .map(|_| ())
}

async fn lobby_epoch(w: &World) -> i64 {
    w.server
        .query(|db| {
            db.query_row(
                "SELECT epoch FROM mls_groups WHERE group_id = ?1",
                [GROUP_ID],
                |r| r.get(0),
            )
        })
        .await
}

async fn fetch_named(w: &World, caller: &TestDevice, username: &str) -> Vec<Vec<u8>> {
    w.conn
        .keys()
        .fetch_key_packages(authed(
            caller.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(user(username)),
                device_ids: vec![],
                group_id: NAMED.to_vec(),
            },
        ))
        .await
        .check("FetchKeyPackages")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect()
}

/// The owner creates the "Weekend" group and adds Bob's phone, which joins.
async fn weekend_with_bob(w: &mut World) {
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(NAMED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
    let key_packages = fetch_named(w, &w.admin, "bob").await;
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&key_packages);
    w.admin_stream
        .accepted(commit_envelope_in(
            NAMED,
            epoch,
            commit,
            Some((welcome, &[&w.phone])),
        ))
        .await;
    w.admin.confirm();
    let got = w.phone_stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    w.phone.swap_groups();
    w.phone.join(&got.ciphertext);
    w.phone_stream.ack_in(NAMED, got.server_seq).await;
}

/// The owner commits `admins` as the Weekend group's admin set (raw `data`
/// when given); returns the rejection, if any.
async fn set_admins(
    w: &mut World,
    admins: &[&str],
    data: Option<Vec<u8>>,
) -> Option<pb::send_result::Rejected> {
    let epoch = w.admin.epoch();
    let commit = w.admin.set_admins(admins, data);
    let envelope = commit_envelope_in(NAMED, epoch, commit, None);
    w.admin_stream.send_envelope(envelope).await;
    match w.admin_stream.result().await.result {
        Some(pb::send_result::Result::Rejected(rejected)) => {
            w.admin.abort();
            Some(rejected)
        }
        _ => {
            w.admin.confirm();
            None
        }
    }
}

// spec: admin-roles/server-admin-status-is-server-state-never-a-group-roster
// spec: admin-roles/two-admin-tiers-by-scope
#[tokio::test]
async fn the_owner_promotes_a_server_admin_with_no_group_commit() {
    let w = world().await;
    let before = lobby_epoch(&w).await;
    promote(&w, &w.admin, "bob").await.check("promote Bob");
    promote(&w, &w.admin, "bob").await.check("promote again");
    assert_eq!(lobby_epoch(&w).await, before, "no group commit");

    let listed = w
        .conn
        .admin()
        .list_admins(authed(w.phone.token(), pb::ListAdminsRequest {}))
        .await
        .check("ListAdmins")
        .into_inner();
    assert_eq!(listed.owner, Some(user("akira")));
    assert_eq!(listed.server_admins, vec![user("bob")]);

    let me = w
        .conn
        .devices()
        .get_self(authed(w.phone.token(), pb::GetSelfRequest {}))
        .await
        .check("GetSelf")
        .into_inner();
    assert!(me.is_server_admin);
    assert!(!me.is_admin, "Bob is not the owner-admin");
    assert_eq!(
        me.owner.map(|owner| owner.username).as_deref(),
        Some("akira"),
        "GetSelf names the owner to every member"
    );

    invite(&w, &w.phone, "carol")
        .await
        .check("Bob mints an invite");
    demote(&w, &w.admin, "bob").await.check("demote Bob");
    let status = invite(&w, &w.phone, "dan").await.err().check("demoted");
    assert_eq!(status.code(), Code::PermissionDenied);
}

// spec: admin-roles/two-admin-tiers-by-scope
// spec: admin-roles/model-a-the-owner-admin-is-the-root-of-promotion
#[tokio::test]
async fn only_the_owner_changes_the_set_and_its_seat_is_permanent() {
    let w = world().await;
    let status = invite(&w, &w.laptop, "carol").await.err().check("Alice");
    assert_eq!(status.code(), Code::PermissionDenied);

    promote(&w, &w.admin, "bob").await.check("promote Bob");
    let status = promote(&w, &w.phone, "alice")
        .await
        .err()
        .check("Bob promotes");
    assert_eq!(status.code(), Code::PermissionDenied);
    let status = demote(&w, &w.phone, "bob").await.err().check("Bob demotes");
    assert_eq!(status.code(), Code::PermissionDenied);

    for caller in [&w.admin, &w.phone] {
        let status = demote(&w, caller, "akira")
            .await
            .err()
            .check("demote owner");
        assert_eq!(status.code(), Code::FailedPrecondition);
    }

    let status = w
        .conn
        .admin()
        .create_group(authed(w.phone.token(), pb::CreateGroupRequest::default()))
        .await
        .err()
        .check("Bob creates the lobby");
    assert_eq!(status.code(), Code::PermissionDenied);
    let status = w
        .conn
        .admin()
        .create_channels_group(authed(
            w.phone.token(),
            pb::CreateChannelsGroupRequest::default(),
        ))
        .await
        .err()
        .check("Bob creates the channels group");
    assert_eq!(status.code(), Code::PermissionDenied);

    let status = promote(&w, &w.admin, "nobody").await.err().check("unknown");
    assert_eq!(status.code(), Code::NotFound);
}

// spec: admin-roles/server-admin-status-is-server-state-never-a-group-roster
#[tokio::test]
async fn a_server_admin_is_no_lobby_admin_but_removes_users() {
    let mut w = world().await;
    promote(&w, &w.admin, "bob").await.check("promote Bob");

    let leaf = w.laptop.leaf();
    let epoch = w.phone.epoch();
    let commit = w.phone.remove(&[leaf]);
    let rejected = w
        .phone_stream
        .rejected(commit_envelope_in(GROUP_ID, epoch, commit, None))
        .await;
    assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);
    w.phone.abort();

    w.conn
        .admin()
        .remove_user(authed(
            w.phone.token(),
            pb::RemoveUserRequest {
                user_id: Some(user("alice")),
            },
        ))
        .await
        .check("Bob removes Alice");
    let revoked: i64 = w
        .server
        .query(|db| {
            db.query_row(
                "SELECT count(*) FROM devices WHERE username = 'alice' AND revoked_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
        })
        .await;
    assert_eq!(revoked, 1);
}

// spec: multi-group/named-group-creation
// spec: group-membership/commit-authority
// spec: multi-group/closing-a-named-group
#[tokio::test]
async fn a_co_server_admin_creates_a_group_the_owner_does_not_admin() {
    let mut w = world().await;
    w.admin.upload_named_key_packages(&w.conn, 10).await;
    w.phone.upload_named_key_packages(&w.conn, 10).await;
    promote(&w, &w.admin, "bob").await.check("promote Bob");
    let server = server_external_sender(&w.conn).await;

    let request = w
        .phone
        .create_named_group(b"wrong-admin-grp!", &server, "akira@chat", true);
    let status = w
        .conn
        .admin()
        .create_named_group(authed(w.phone.token(), request))
        .await
        .err()
        .check("a group naming the owner");
    assert_eq!(status.code(), Code::InvalidArgument);
    w.phone.swap_groups();

    let request = w.phone.create_named_group(NAMED, &server, "bob@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.phone.token(), request))
        .await
        .check("Bob creates Hiking");

    let key_packages = fetch_named(&w, &w.phone, "akira").await;
    let epoch = w.phone.epoch();
    let (commit, welcome) = w.phone.add(&key_packages);
    w.phone_stream
        .accepted(commit_envelope_in(
            NAMED,
            epoch,
            commit,
            Some((welcome, &[&w.admin])),
        ))
        .await;
    w.phone.confirm();
    let got = w.admin_stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    w.admin.swap_groups();
    w.admin.join(&got.ciphertext);
    w.admin_stream.ack_in(NAMED, got.server_seq).await;

    // The owner is a member but not in this group's set: no Remove of Bob.
    let leaf = w.phone.leaf();
    let epoch = w.admin.epoch();
    let commit = w.admin.remove(&[leaf]);
    let rejected = w
        .admin_stream
        .rejected(commit_envelope_in(NAMED, epoch, commit, None))
        .await;
    assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);
    w.admin.abort();

    let close = |device: &TestDevice| {
        authed(
            device.token(),
            pb::CloseGroupRequest {
                group_id: NAMED.to_vec(),
            },
        )
    };
    let status = w
        .conn
        .admin()
        .close_group(close(&w.admin))
        .await
        .err()
        .check("the owner closes");
    assert_eq!(status.code(), Code::PermissionDenied);
    w.conn
        .admin()
        .close_group(close(&w.phone))
        .await
        .check("Bob closes his group");
}

// spec: admin-roles/admin-sets-reach-only-version-6-apps
// spec: admin-roles/group-admin-set-in-the-group-context
#[tokio::test]
async fn a_second_admin_needs_every_leaf_on_version_6() {
    let mut w = world().await;
    w.phone.upload_named_key_packages(&w.conn, 10).await;
    weekend_with_bob(&mut w).await;

    let rejected = set_admins(&mut w, &["akira@chat", "bob@chat"], None)
        .await
        .check("Bob's v5 phone blocks it");
    assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);

    w.admin.upload_admin_set_key_packages(&w.conn, 10).await;
    w.phone.upload_admin_set_key_packages(&w.conn, 10).await;
    for bad in [Vec::new(), b"bob@chat\nakira@chat".to_vec()] {
        let rejected = set_admins(&mut w, &[], Some(bad))
            .await
            .check("an empty or unsorted set");
        assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);
    }
    assert!(
        set_admins(&mut w, &["akira@chat", "bob@chat"], None)
            .await
            .is_none(),
        "every leaf is on version 6"
    );
    receive(&mut w.phone_stream, &mut w.phone).await;

    // An old app is not added to a group with two admins.
    w.laptop.upload_named_key_packages(&w.conn, 10).await;
    let key_packages = fetch_named(&w, &w.phone, "alice").await;
    let epoch = w.phone.epoch();
    let (commit, welcome) = w.phone.add(&key_packages);
    let rejected = w
        .phone_stream
        .rejected(commit_envelope_in(
            NAMED,
            epoch,
            commit,
            Some((welcome, &[&w.laptop])),
        ))
        .await;
    assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);
    w.phone.abort();

    // Bob, now a co-admin, adds Alice's version 6 laptop.
    w.laptop.upload_admin_set_key_packages(&w.conn, 10).await;
    let key_packages = fetch_named(&w, &w.phone, "alice").await;
    let epoch = w.phone.epoch();
    let (commit, welcome) = w.phone.add(&key_packages[..1]);
    w.phone_stream
        .accepted(commit_envelope_in(
            NAMED,
            epoch,
            commit,
            Some((welcome, &[&w.laptop])),
        ))
        .await;
    w.phone.confirm();
    receive(&mut w.admin_stream, &mut w.admin).await;

    // Demoted, Bob's next Remove of Alice is refused.
    assert!(set_admins(&mut w, &["akira@chat"], None).await.is_none());
    receive(&mut w.phone_stream, &mut w.phone).await;
    let leaf = w
        .phone
        .group()
        .members()
        .find(|m| m.index != w.phone.leaf() && m.index != w.admin.leaf())
        .map(|m| m.index)
        .check("Alice's leaf");
    let epoch = w.phone.epoch();
    let commit = w.phone.remove(&[leaf]);
    let rejected = w
        .phone_stream
        .rejected(commit_envelope_in(NAMED, epoch, commit, None))
        .await;
    assert_eq!(rejected.reason, pb::RejectionReason::PolicyViolation as i32);
}
