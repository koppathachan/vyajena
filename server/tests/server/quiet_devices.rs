//! device-pause and app-ui on the server (change `quiet-devices-self-rejoin`):
//! `Devices.ListMyDevices`, `Admin.ListQuietDevices`, `Admin.NudgeDevice` and
//! `Admin.EvictDevice`, each with who may call it.

use std::time::Duration;

use tonic::Code;

use crate::support::clients::TestDevice;
use crate::support::harness::{Conn, authed};
use crate::support::messaging::{World, world};
use crate::support::pause::{
    QUIET_TIME, come_back, go_offline, upgrade_all, world_with_paused_phone,
};
use crate::support::{Check, link_device, pb};

/// The World with Bob's phone quiet and the admin's phone connected.
async fn quiet_world() -> World {
    let mut w = world().await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    w
}

async fn list_quiet(conn: &Conn, caller: &TestDevice) -> Result<Vec<pb::QuietUser>, tonic::Status> {
    conn.admin()
        .list_quiet_devices(authed(caller.token(), pb::ListQuietDevicesRequest {}))
        .await
        .map(|answer| answer.into_inner().users)
}

async fn nudge(
    conn: &Conn,
    caller: &TestDevice,
    device: &TestDevice,
) -> Result<pb::NudgeOutcome, tonic::Status> {
    conn.admin()
        .nudge_device(authed(
            caller.token(),
            pb::NudgeDeviceRequest {
                device: Some(device.device_ref()),
            },
        ))
        .await
        .map(|answer| answer.into_inner().outcome())
}

async fn evict(
    conn: &Conn,
    caller: &TestDevice,
    device: pb::DeviceRef,
) -> Result<(), tonic::Status> {
    conn.admin()
        .evict_device(authed(
            caller.token(),
            pb::EvictDeviceRequest {
                device: Some(device),
            },
        ))
        .await
        .map(|_| ())
}

async fn promote(w: &World, username: &str) {
    w.conn
        .admin()
        .promote_server_admin(authed(
            w.admin.token(),
            pb::PromoteServerAdminRequest {
                user_id: Some(pb::UserId {
                    username: username.to_owned(),
                    server_id: "chat".to_owned(),
                }),
            },
        ))
        .await
        .check("PromoteServerAdmin");
}

async fn push_token(conn: &Conn, device: &TestDevice, token: &str) {
    conn.devices()
        .update_push_token(authed(
            device.token(),
            pb::UpdatePushTokenRequest {
                push_token: Some(pb::PushToken {
                    platform: pb::PushPlatform::Fcm as i32,
                    token: token.to_owned(),
                }),
            },
        ))
        .await
        .check("UpdatePushToken");
}

fn code<T: std::fmt::Debug>(answer: Result<T, tonic::Status>) -> Code {
    answer.err().check("a refusal").code()
}

// spec: device-pause/quiet-devices-list
#[tokio::test]
async fn the_admin_sees_quiet_devices_by_user_and_a_member_sees_none() {
    let mut w = world().await;
    let tablet = link_device(&w.conn, &w.bob, &w.phone).await;
    let seen = w.server.clock_now();
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;

    let users = list_quiet(&w.conn, &w.admin).await.check("the list");
    let [bob] = users.as_slice() else {
        panic!("only Bob has quiet devices: {users:?}");
    };
    assert_eq!(bob.user_id, Some(w.bob.pb_user_id()));
    assert_eq!(bob.device_count, 2);
    assert_eq!(bob.devices.len(), 2);
    let find = |device: &TestDevice| {
        bob.devices
            .iter()
            .find(|quiet| quiet.device == Some(device.device_ref()))
            .check("the device")
    };
    let phone = find(&w.phone);
    let since = phone.last_seen_at.check("the phone connected once");
    assert_eq!(since, prost_types::Timestamp::from(seen));
    assert!(phone.holds_groups_back, "its leaf is from an old app");
    let never = find(&tablet);
    assert_eq!(never.last_seen_at, None, "the tablet never connected");
    assert!(!never.holds_groups_back, "it is in no group");

    let refused = list_quiet(&w.conn, &w.laptop).await;
    assert_eq!(code(refused), Code::PermissionDenied);
}

// spec: device-pause/quiet-devices-list
#[tokio::test]
async fn a_paused_device_stays_listed_until_it_connects() {
    let mut w = world_with_paused_phone().await;
    let users = list_quiet(&w.conn, &w.admin).await.check("the list");
    assert_eq!(users.len(), 1);
    assert!(!users[0].devices[0].holds_groups_back);
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let users = list_quiet(&w.conn, &w.admin).await.check("the list");
    assert_eq!(users, Vec::new());
}

// spec: app-ui/your-devices
#[tokio::test]
async fn a_user_lists_their_own_devices_only() {
    let mut w = world_with_paused_phone().await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let tablet = link_device(&w.conn, &w.bob, &w.phone).await;
    let mine = |device: &TestDevice| {
        let request = authed(device.token(), pb::ListMyDevicesRequest {});
        let mut devices = w.conn.devices();
        async move {
            devices
                .list_my_devices(request)
                .await
                .check("ListMyDevices")
                .into_inner()
                .devices
        }
    };
    let listed = mine(&w.phone).await;
    let refs: Vec<_> = listed.iter().map(|d| d.device.clone()).collect();
    assert_eq!(
        refs,
        vec![Some(w.phone.device_ref()), Some(tablet.device_ref())]
    );
    assert!(listed[0].paused && listed[0].last_seen_at.is_some());
    assert!(!listed[1].paused && listed[1].last_seen_at.is_none());
    assert!(listed.iter().all(|device| device.created_at.is_some()));

    let alices = mine(&w.laptop).await;
    assert_eq!(alices.len(), 1);
    assert_eq!(alices[0].device, Some(w.laptop.device_ref()));

    evict(&w.conn, &w.admin, tablet.device_ref())
        .await
        .check("EvictDevice");
    assert_eq!(mine(&w.phone).await.len(), 1, "a revoked device is gone");
}

// spec: device-pause/nudge-a-quiet-device
#[tokio::test]
async fn a_quiet_phone_is_nudged_once_a_day_even_across_a_restart() {
    let mut w = world().await;
    push_token(&w.conn, &w.phone, "bobs-token").await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let refused = nudge(&w.conn, &w.laptop, &w.phone).await;
    assert_eq!(code(refused), Code::PermissionDenied);

    let phone = w.phone.device_id;
    let before = w.server.pushes.count(&phone);
    let sent = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(sent, pb::NudgeOutcome::Sent);
    assert_eq!(w.server.pushes.count(&phone), before + 1);

    w.server.clock.advance(Duration::from_secs(2 * 3600));
    w.server.restart().await;
    w.conn = w.server.connect().await;
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    let before = w.server.pushes.count(&phone);
    let again = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(again, pb::NudgeOutcome::LimitReached);
    assert_eq!(w.server.pushes.count(&phone), before);

    w.server.clock.advance(Duration::from_secs(22 * 3600));
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    let next_day = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(next_day, pb::NudgeOutcome::Sent);
}

// spec: device-pause/nudge-a-quiet-device
#[tokio::test]
async fn a_nudge_that_reaches_nobody_does_not_use_up_the_day() {
    let mut w = quiet_world().await;
    let none = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(none, pb::NudgeOutcome::NoPushToken);
    let connected = nudge(&w.conn, &w.admin, &w.laptop).await;
    assert_eq!(code(connected), Code::FailedPrecondition);
    let stranger = TestDevice::new("bob", &crate::support::clients::new_key());
    let unknown = nudge(&w.conn, &w.admin, &stranger).await;
    assert_eq!(code(unknown), Code::NotFound);

    w.phone.authenticate(&w.conn).await;
    push_token(&w.conn, &w.phone, "bobs-token").await;
    w.server.pushes.answer_not_sent("bobs-token", true);
    let failed = nudge(&w.conn, &w.admin, &w.phone).await;
    assert_eq!(code(failed), Code::Unavailable);
    w.server.pushes.answer_not_sent("bobs-token", false);
    let sent = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(sent, pb::NudgeOutcome::Sent);

    w.server.clock.advance(Duration::from_secs(25 * 3600));
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    w.server.pushes.answer_invalid("bobs-token");
    let dead = nudge(&w.conn, &w.admin, &w.phone).await.check("nudge");
    assert_eq!(dead, pb::NudgeOutcome::NoPushToken);
}

// spec: device-pause/evict-a-device
#[tokio::test]
async fn an_evicted_laptop_is_out_and_the_owner_is_protected() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    promote(&w, "alice").await;
    w.laptop.authenticate(&w.conn).await;
    let member = evict(&w.conn, &w.phone, w.laptop.device_ref()).await;
    assert_eq!(code(member), Code::PermissionDenied);
    let owner = evict(&w.conn, &w.laptop, w.admin.device_ref()).await;
    assert_eq!(code(owner), Code::PermissionDenied);
    let mismatched = pb::DeviceRef {
        user_id: Some(w.alice.pb_user_id()),
        ..w.phone.device_ref()
    };
    let unknown = evict(&w.conn, &w.laptop, mismatched).await;
    assert_eq!(code(unknown), Code::NotFound);

    evict(&w.conn, &w.laptop, w.phone.device_ref())
        .await
        .check("a co-admin evicts");
    let ended = w.phone_stream.ended().await;
    assert!(ended.is_err(), "the stream of a revoked device is cut");
    let exporter = w.conn.exporter;
    let refused = w.phone.try_authenticate_with(&w.conn, &exporter).await;
    assert!(refused.is_err());
    // group-membership: Revoked devices leave every group. The server's Remove
    // reaches the members, who commit it.
    let proposal = w.admin_stream.envelope().await;
    assert_eq!(proposal.kind, pb::envelope::Kind::Proposal as i32);
    w.admin.receive_proposal(&proposal.ciphertext);
    let committed = w.admin.commit_change_with_proposals();
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    assert!(w.admin.find_leaf(&w.phone).is_none());
    evict(&w.conn, &w.admin, w.phone.device_ref())
        .await
        .check("evicting twice changes nothing");
}
