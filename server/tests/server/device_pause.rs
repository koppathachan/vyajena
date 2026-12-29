//! device-pause on the server (change `quiet-devices-self-rejoin`): who it asks to
//! commit a pause, which commits to the paused list it accepts, and that a paused
//! device stays a member.
//!
//! Cast (crate::support::messaging::World): the admin (`akira`), Alice's laptop
//! and Bob's phone in the lobby, each on a current core once the world is upgraded.

use std::time::Duration;

use crate::support::clients::{TestDevice, new_key};
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, World, commit_envelope, envelope, receive, say, world, world_on,
};
use crate::support::pause::{
    Change, Committed, QUIET_TIME, check_commit, come_back, commit_over_stream, go_offline,
    next_upkeep, quiet_phone_world_on, return_by_itself, upgrade_all, world_with_paused_phone,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{
    Check, link_device, pb, referee_account_config, register_service, server_external_sender,
};

const POLICY: i32 = pb::RejectionReason::PolicyViolation as i32;

/// Bob's phone returns to the lobby and the others read its commit.
async fn phone_returns(w: &mut World) {
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    receive(&mut w.laptop_stream, &mut w.laptop).await;
}

/// Sends `device`'s pending `committed` and expects `reason`; the commit is undone.
async fn refused(device: &mut TestDevice, stream: &mut Stream, committed: Committed, reason: i32) {
    let rejected = stream.rejected(committed.envelope(&[])).await;
    assert_eq!(rejected.reason, reason);
    device.abort();
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn a_quiet_phone_is_paused_and_gets_nothing_sent_afterwards() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    w.server.sweep().await;
    assert_eq!(
        next_upkeep(&mut w.laptop_stream).await.quiet,
        vec![w.phone.device_ref()],
        "the sweep asks connected devices too"
    );
    let committed = w.laptop.pause(&[&w.phone]);
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();

    say(&mut w.laptop, &mut w.laptop_stream, b"after the pause").await;
    let phone = w.phone.device_id;
    let queued: Vec<String> =
        w.server
            .query(move |db| {
                db.prepare(
                "SELECT e.kind FROM deliveries d JOIN envelopes e ON e.server_seq = d.server_seq
                 WHERE d.device_id = ?1",
            )?
            .query_map([phone.as_slice()], |row| row.get::<_, rusqlite::types::Value>(0))?
            .map(|kind| kind.map(|kind| format!("{kind:?}")))
            .collect()
            })
            .await;
    assert_eq!(
        queued.len(),
        1,
        "only the commit that paused it: {queued:?}"
    );
    w.server.sweep().await;
    w.laptop_stream.sync().await;
    w.laptop_stream.assert_quiet().await;
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn a_phone_that_is_back_keeps_its_leaf() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    let committed = w.laptop.pause(&[&w.phone]);
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    refused(&mut w.laptop, &mut w.laptop_stream, committed, POLICY).await;
    say(&mut w.laptop, &mut w.laptop_stream, b"still here").await;
    let got = receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!(got.kind, Kind::Application as i32);
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn a_full_queue_alone_pauses_nobody() {
    let server = TestServer::start_with_config("[limits]\nqueue_cap = 1\n").await;
    let mut w = world_on(server).await;
    upgrade_all(&mut w).await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    for text in [b"one", b"two"] {
        say(&mut w.laptop, &mut w.laptop_stream, text).await;
    }
    w.server.clock.advance(Duration::from_secs(3 * 24 * 3600));
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    w.server.sweep().await;
    w.laptop_stream.sync().await;
    w.laptop_stream.assert_quiet().await;
    let committed = w.laptop.pause(&[&w.phone]);
    refused(&mut w.laptop, &mut w.laptop_stream, committed, POLICY).await;
}

// spec: device-pause/pause-needs-every-members-app
#[tokio::test]
async fn one_old_app_keeps_every_leaf_until_it_updates() {
    let mut w = world().await;
    let committed = w.admin.upgrade();
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        committed,
        &mut [
            (&mut w.laptop, &mut w.laptop_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
    )
    .await;
    let committed = w.phone.upgrade();
    commit_over_stream(
        &mut w.phone,
        &mut w.phone_stream,
        committed,
        &mut [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.laptop, &mut w.laptop_stream),
        ],
    )
    .await;
    w.phone_stream.sync().await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    w.server.sweep().await;
    w.admin_stream.sync().await;
    w.admin_stream.assert_quiet().await;
    let refused = w.phone.device_ref();
    let info = w.laptop.rejoin_info(&w.conn, GROUP_ID).await;
    assert_eq!(
        info.err().check("no self-rejoin either").code(),
        tonic::Code::PermissionDenied
    );

    let committed = w.laptop.upgrade();
    commit_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        committed,
        &mut [(&mut w.admin, &mut w.admin_stream)],
    )
    .await;
    w.server.sweep().await;
    assert_eq!(next_upkeep(&mut w.admin_stream).await.quiet, vec![refused]);
}

// spec: device-pause/pause-needs-every-members-app
#[tokio::test]
async fn an_old_app_is_not_added_to_a_group_with_a_paused_list() {
    let mut w = world_with_paused_phone().await;
    let tablet = link_device(&w.conn, &w.alice, &w.laptop).await;
    // The same hand-made commit passes with a current app's KeyPackage, so only
    // the missing `0xF0AA` can be what refuses the old one.
    let current = w.admin.unchecked_add(&tablet.pause_key_package());
    let accepted = check_commit(&w, &w.admin, GROUP_ID, current).await;
    assert_eq!(accepted.check("a current app").added.len(), 1);

    let old = w.admin.unchecked_add(&tablet.key_package());
    let refused = check_commit(&w, &w.admin, GROUP_ID, old.clone()).await;
    assert!(refused.is_err(), "{refused:?}");
    let epoch = w.admin.epoch();
    w.admin_stream
        .rejected(commit_envelope(epoch, old, None))
        .await;
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
// spec: device-pause/pause-needs-every-members-app
#[tokio::test]
async fn adding_an_old_app_to_a_fully_updated_group_owes_no_group_state() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    assert!(w.laptop.rejoin_info(&w.conn, GROUP_ID).await.is_ok());
    let tablet = link_device(&w.conn, &w.alice, &w.laptop).await;
    let epoch = w.admin.epoch();
    let (old, welcome) = w.admin.add(&[tablet.key_package()]);
    let envelope = commit_envelope(epoch, old, Some((welcome, &[&tablet])));
    assert!(envelope.group_info.is_empty());
    w.admin_stream.accepted(envelope).await;
    // The group no longer passes the gate, so nobody returns alone.
    let info = w.laptop.rejoin_info(&w.conn, GROUP_ID).await;
    assert_eq!(
        info.err().check("no self-rejoin").code(),
        tonic::Code::PermissionDenied
    );
}

/// A group of the admin's.
#[derive(Clone, Copy)]
enum Group {
    Lobby,
    Named,
    Channels,
    HiddenGame,
}

impl Group {
    const ALL: [Self; 4] = [Self::Lobby, Self::Named, Self::Channels, Self::HiddenGame];

    fn id(self) -> &'static [u8] {
        match self {
            Self::Lobby => GROUP_ID,
            Self::Named => b"weekend-group-01",
            Self::Channels => b"channels-group-1",
            Self::HiddenGame => b"lobby-game-group",
        }
    }
}

/// `group` as [`TestDevice::group`] of the admin, past the gate, holding the admin,
/// Bob's phone with a leaf and Bob's tablet, returned here, paused. The admin and
/// the phone are connected.
async fn with_a_paused_tablet(group: Group) -> (World, TestDevice) {
    let mut w = world().await;
    let tablet = link_device(&w.conn, &w.bob, &w.phone).await;
    let server = server_external_sender(&w.conn).await;
    let token = w.admin.token().to_owned();
    match group {
        Group::Lobby => upgrade_all(&mut w).await,
        Group::Named => {
            let request = w
                .admin
                .create_named_group(group.id(), &server, "akira@chat", true);
            let mut admin = w.conn.admin();
            admin
                .create_named_group(authed(&token, request))
                .await
                .check("CreateNamedGroup");
        }
        Group::Channels => {
            let request = w
                .admin
                .create_channels_group(group.id(), &server, "akira@chat", true);
            let mut admin = w.conn.admin();
            admin
                .create_channels_group(authed(&token, request))
                .await
                .check("CreateChannelsGroup");
        }
        Group::HiddenGame => {
            let request = w
                .admin
                .create_game_group(group.id(), &server, &["akira@chat"], GROUP_ID);
            let mut games = w.conn.game_groups();
            games
                .create_game_group(authed(&token, request))
                .await
                .check("CreateGameGroup");
        }
    }
    let mut joiners = vec![&tablet];
    if !matches!(group, Group::Lobby) {
        let committed = w.admin.upgrade();
        w.admin_stream.accepted(committed.envelope(&[])).await;
        w.admin.confirm();
        joiners.push(&w.phone);
    }
    let added = w.admin.commit_change(Change {
        add: joiners.iter().map(|d| d.pause_key_package()).collect(),
        ..Change::default()
    });
    w.admin_stream.accepted(added.envelope(&joiners)).await;
    w.admin.confirm();
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let asked = w.admin_stream.take_frames().into_iter().any(|frame| {
        matches!(frame, Out::MembershipUpkeep(upkeep)
            if upkeep.group_id == group.id() && upkeep.quiet.contains(&tablet.device_ref()))
    });
    assert!(asked, "the server asks for the pause");
    let paused = w.admin.pause(&[&tablet]);
    w.admin_stream.accepted(paused.envelope(&[])).await;
    w.admin.confirm();
    (w, tablet)
}

/// The admin's commit that removes Bob's phone, and drops the entry of `tablet`
/// if given.
fn remove_phone(w: &mut World, tablet: Option<&TestDevice>) -> Committed {
    let leaf = w.admin.find_leaf(&w.phone).check("the phone's leaf");
    let paused = tablet.map(|tablet| {
        let mut set = w.admin.paused_set();
        assert!(set.drop_entry(&tablet.device_id));
        set.encode()
    });
    w.admin.commit_change(Change {
        remove: vec![leaf],
        paused,
        ..Change::default()
    })
}

// spec: device-pause/paused-list-in-the-group-context
// spec: self-rejoin/who-may-rejoin
#[tokio::test]
async fn removing_bob_leaves_his_paused_tablet_no_way_back() {
    for group in Group::ALL {
        let (mut w, mut tablet) = with_a_paused_tablet(group).await;
        let mut tablet_stream = Stream::open_with(&w.conn, w.phone.token(), None)
            .await
            .check("a stream");
        come_back(&w.conn, &mut tablet, &mut tablet_stream).await;
        if !matches!(group, Group::HiddenGame) {
            tablet
                .rejoin_info(&w.conn, group.id())
                .await
                .check("the tablet may return while Bob is a member");
        }

        let forgot = remove_phone(&mut w, None);
        refused(&mut w.admin, &mut w.admin_stream, forgot, POLICY).await;
        let removed = remove_phone(&mut w, Some(&tablet));
        w.admin_stream.accepted(removed.envelope(&[])).await;
        w.admin.confirm();

        let denied = tablet.rejoin_info(&w.conn, group.id()).await;
        assert_eq!(
            denied.err().check("the tablet is out").code(),
            tonic::Code::PermissionDenied
        );
        let state = w.admin.rejoin_info(&w.conn, group.id()).await;
        let returning = tablet.rejoin(&state.check("the admin's own state"));
        let rejected = tablet_stream.rejected(returning.envelope(&[])).await;
        assert_eq!(rejected.reason, POLICY);
    }
}

// spec: device-pause/paused-list-in-the-group-context
// spec: message-delivery/content-free-wake-for-an-own-access-admin-event
#[tokio::test]
async fn bobs_phone_hears_that_he_was_removed() {
    let (mut w, tablet) = with_a_paused_tablet(Group::Named).await;
    w.conn
        .devices()
        .update_push_token(authed(
            w.phone.token(),
            pb::UpdatePushTokenRequest {
                push_token: Some(pb::PushToken {
                    platform: pb::PushPlatform::Fcm as i32,
                    token: "bobs-token".into(),
                }),
            },
        ))
        .await
        .check("UpdatePushToken");
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    let before = w.server.pushes.count(&w.phone.device_id);
    let removed = remove_phone(&mut w, Some(&tablet));
    w.admin_stream.accepted(removed.envelope(&[])).await;
    let deadline = tokio::time::Instant::now() + crate::support::messaging::WAIT;
    while w.server.pushes.count(&w.phone.device_id) == before {
        assert!(tokio::time::Instant::now() < deadline, "no wake");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// spec: device-pause/paused-list-in-the-group-context
// spec: group-membership/revoked-devices-leave-every-group
#[tokio::test]
async fn a_revoked_phone_leaves_and_bobs_tablet_stays_paused() {
    for by_the_servers_remove in [true, false] {
        let (mut w, tablet) = with_a_paused_tablet(Group::Lobby).await;
        // The laptop catches up on the two commits it missed.
        come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
        for _ in 0..2 {
            receive(&mut w.laptop_stream, &mut w.laptop).await;
        }
        w.conn
            .admin()
            .evict_device(authed(
                w.admin.token(),
                pb::EvictDeviceRequest {
                    device: Some(w.phone.device_ref()),
                },
            ))
            .await
            .check("EvictDevice");
        let (device, stream, committed) = if by_the_servers_remove {
            let proposal = receive(&mut w.laptop_stream, &mut w.laptop).await;
            assert_eq!(proposal.kind, Kind::Proposal as i32);
            let committed = w.laptop.commit_change_with_proposals();
            (&mut w.laptop, &mut w.laptop_stream, committed)
        } else {
            let committed = remove_phone(&mut w, None);
            (&mut w.admin, &mut w.admin_stream, committed)
        };
        stream.accepted(committed.envelope(&[])).await;
        device.confirm();
        assert!(device.find_leaf(&w.phone).is_none());
        assert!(device.paused_set().get(&tablet.device_id).is_some());
    }
}

// spec: device-pause/a-quiet-device-is-paused
// spec: self-rejoin/a-device-returns-without-help
#[tokio::test]
async fn a_tablet_is_paused_in_the_channels_group_and_returns() {
    let (mut w, mut tablet) = with_a_paused_tablet(Group::Channels).await;
    let mut stream = Stream::open_with(&w.conn, w.phone.token(), None)
        .await
        .check("a stream");
    come_back(&w.conn, &mut tablet, &mut stream).await;
    return_by_itself(&w.conn, &mut tablet, &mut stream, Group::Channels.id()).await;
    let returned = loop {
        let envelope = w.admin_stream.envelope().await;
        if envelope.group_id == Group::Channels.id() {
            break envelope;
        }
    };
    w.admin.receive_commit(&returned.ciphertext);
    assert_eq!(w.admin.epoch(), tablet.epoch());
    assert!(w.admin.find_leaf(&tablet).is_some());
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn with_pause_enabled_off_nobody_is_paused_but_the_paused_return() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    let committed = w.laptop.pause(&[&w.phone]);
    commit_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        committed,
        &mut [(&mut w.admin, &mut w.admin_stream)],
    )
    .await;
    w.server
        .restart_with_config("[limits]\npause_enabled = false\n")
        .await
        .check("restart");
    w.conn = w.server.connect().await;
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    w.server.clock.advance(QUIET_TIME);
    w.server.sweep().await;
    w.admin_stream.sync().await;
    w.admin_stream.assert_quiet().await;
    let committed = w.admin.pause(&[&w.laptop]);
    refused(&mut w.admin, &mut w.admin_stream, committed, POLICY).await;

    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
}

// spec: device-pause/paused-list-in-the-group-context
#[tokio::test]
async fn two_devices_racing_to_pause_one_phone_pause_it_once() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    let first = w.laptop.pause(&[&w.phone]);
    let second = w.admin.pause(&[&w.phone]);
    w.laptop_stream.accepted(first.envelope(&[])).await;
    w.laptop.confirm();
    refused(
        &mut w.admin,
        &mut w.admin_stream,
        second,
        pb::RejectionReason::StaleEpoch as i32,
    )
    .await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    assert_eq!(w.admin.paused_set(), w.laptop.paused_set());
    assert!(w.admin.paused_set().get(&w.phone.device_id).is_some());
}

// spec: device-pause/paused-list-in-the-group-context
#[tokio::test]
async fn evicting_a_returned_device_must_drop_its_entry() {
    let mut w = world_with_paused_phone().await;
    phone_returns(&mut w).await;
    let leaf = w.admin.find_leaf(&w.phone).check("the phone's new leaf");
    let forgot = w.admin.commit_change(Change {
        remove: vec![leaf],
        ..Change::default()
    });
    refused(&mut w.admin, &mut w.admin_stream, forgot, POLICY).await;

    let mut set = w.admin.paused_set();
    assert!(set.drop_entry(&w.phone.device_id));
    let evicted = w.admin.commit_change(Change {
        remove: vec![leaf],
        paused: Some(set.encode()),
        ..Change::default()
    });
    w.admin_stream.accepted(evicted.envelope(&[])).await;
    w.admin.confirm();
    let info = w.phone.rejoin_info(&w.conn, GROUP_ID).await;
    assert_eq!(
        info.err().check("evicted").code(),
        tonic::Code::PermissionDenied
    );
}

// spec: device-pause/paused-list-in-the-group-context
#[tokio::test]
async fn a_member_changes_neither_the_setting_nor_another_users_entry() {
    let mut w = world_with_paused_phone().await;
    let setting = w.laptop.edit_paused(|set| set.auto_return = false);
    refused(&mut w.laptop, &mut w.laptop_stream, setting, POLICY).await;
    let phone = w.phone.device_id;
    let dropped = w.laptop.edit_paused(|set| {
        set.drop_entry(&phone);
    });
    refused(&mut w.laptop, &mut w.laptop_stream, dropped, POLICY).await;
    let early = w.laptop.edit_paused(|set| {
        set.require_approval(&phone);
    });
    refused(&mut w.laptop, &mut w.laptop_stream, early, POLICY).await;
    let someone = w.laptop.device_credential();
    let planted = w.laptop.edit_paused(|set| {
        set.pause(someone).check("room");
    });
    refused(&mut w.laptop, &mut w.laptop_stream, planted, POLICY).await;
    let garbage = w.laptop.commit_change(Change {
        paused: Some(vec![0xff; 7]),
        ..Change::default()
    });
    let malformed = pb::RejectionReason::Malformed as i32;
    refused(&mut w.laptop, &mut w.laptop_stream, garbage, malformed).await;

    let setting = w.admin.edit_paused(|set| set.auto_return = false);
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        setting,
        &mut [(&mut w.laptop, &mut w.laptop_stream)],
    )
    .await;
    assert!(!w.laptop.paused_set().auto_return);
}

// spec: device-pause/paused-list-in-the-group-context
// spec: group-membership/commit-authority
#[tokio::test]
async fn a_plain_remove_of_a_quiet_device_is_no_pause() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    let leaf = w.laptop.find_leaf(&w.phone).check("the phone's leaf");
    let removed = w.laptop.commit_change(Change {
        remove: vec![leaf],
        ..Change::default()
    });
    refused(&mut w.laptop, &mut w.laptop_stream, removed, POLICY).await;

    // A pause gives no cover for a second Remove.
    let mut set = w.laptop.paused_set();
    set.pause(w.phone.device_credential()).check("room");
    let admin_leaf = w.laptop.find_leaf(&w.admin).check("the admin's leaf");
    let both = w.laptop.commit_change(Change {
        remove: vec![leaf, admin_leaf],
        paused: Some(set.encode()),
        ..Change::default()
    });
    refused(&mut w.laptop, &mut w.laptop_stream, both, POLICY).await;
}

// spec: device-pause/paused-list-in-the-group-context
// spec: device-pause/evict-a-device
#[tokio::test]
async fn a_device_revoked_while_paused_loses_its_entry() {
    let mut w = world_with_paused_phone().await;
    w.conn
        .admin()
        .evict_device(authed(
            w.admin.token(),
            pb::EvictDeviceRequest {
                device: Some(w.phone.device_ref()),
            },
        ))
        .await
        .check("EvictDevice");
    w.server.sweep().await;
    let upkeep = next_upkeep(&mut w.laptop_stream).await;
    assert_eq!(upkeep.revoked, vec![w.phone.device_ref()]);
    assert!(upkeep.quiet.is_empty() && upkeep.needs_approval.is_empty());

    let phone = w.phone.device_id;
    let dropped = w.laptop.edit_paused(|set| {
        set.drop_entry(&phone);
    });
    commit_over_stream(&mut w.laptop, &mut w.laptop_stream, dropped, &mut []).await;
    assert_eq!(w.laptop.paused_set().devices().count(), 0);
    w.server.sweep().await;
    w.laptop_stream.sync().await;
    w.laptop_stream.assert_quiet().await;
    let exporter = w.conn.exporter;
    let denied = w.phone.try_authenticate_with(&w.conn, &exporter).await;
    assert!(denied.is_err(), "a revoked device cannot authenticate");
}

// spec: device-pause/a-paused-device-stays-a-member
#[tokio::test]
async fn a_user_whose_only_phone_is_paused_is_still_a_member() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    let committed = w.laptop.pause(&[&w.phone]);
    commit_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        committed,
        &mut [(&mut w.admin, &mut w.admin_stream)],
    )
    .await;
    // No add, no drift prompt, no join notice; and Bob's presence still reaches
    // the people he shares the lobby with.
    w.server.sweep().await;
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    assert_eq!(w.admin_stream.take_frames(), Vec::new());
    w.admin_stream.assert_no_join_notice().await;
    let group = GROUP_ID.to_vec();
    let members = w
        .server
        .state
        .store
        .call(move |conn| server::membership::group::member_devices(conn, &group))
        .await
        .check("members");
    assert_eq!(members.len(), 3);

    // Paused in every group he shares with them, Bob's status still reaches them.
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    w.admin_stream.forget_presence_updates();
    w.phone_stream
        .send_presence(pb::PresenceStatus::Online as i32)
        .await;
    let update = w.admin_stream.presence_update().await;
    assert_eq!(update.user, Some(w.bob.pb_user_id()));
}

// spec: device-pause/a-paused-device-stays-a-member
// spec: direct-messages/one-dm-per-pair
#[tokio::test]
async fn a_dm_with_a_paused_phone_is_still_the_same_dm() {
    const DM: &[u8] = b"alice-and-bob-dm";
    let mut w = world().await;
    let server = server_external_sender(&w.conn).await;
    let bob = w.bob.pb_user_id();
    w.laptop.upload_dm_key_packages(&w.conn, 10).await;
    let request = w
        .laptop
        .create_dm(DM, &server, ("alice@chat", "bob@chat"), bob.clone());
    w.conn
        .dms()
        .create_dm(authed(w.laptop.token(), request))
        .await
        .check("CreateDm");
    w.phone_stream.sync().await;
    let committed = w.laptop.upgrade();
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();
    let added = w.laptop.commit_change(Change {
        add: vec![w.phone.pause_key_package()],
        ..Change::default()
    });
    w.laptop_stream.accepted(added.envelope(&[&w.phone])).await;
    w.laptop.confirm();
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let upkeep = next_upkeep(&mut w.laptop_stream).await;
    assert_eq!(
        (upkeep.group_id.as_slice(), upkeep.quiet),
        (DM, vec![w.phone.device_ref()])
    );
    let committed = w.laptop.pause(&[&w.phone]);
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();

    let again = w.laptop.create_dm(
        b"a-second-dm-gone",
        &server,
        ("alice@chat", "bob@chat"),
        bob,
    );
    let opened = w
        .conn
        .dms()
        .create_dm(authed(w.laptop.token(), again))
        .await
        .check("CreateDm again")
        .into_inner();
    assert!(!opened.created);
    assert_eq!(opened.group_id, DM);
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn the_state_of_a_pause_survives_a_restart() {
    let mut w = world_with_paused_phone().await;
    w.server.restart().await;
    w.conn = w.server.connect().await;
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    w.admin_stream.assert_quiet().await;
    // Nothing about the pause is asked again, and the phone returns on what the
    // store holds.
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    assert_eq!(w.admin.epoch(), w.phone.epoch());
}

// spec: device-pause/a-quiet-device-is-paused
// spec: device-pause/paused-list-in-the-group-context
#[tokio::test]
async fn the_referee_is_never_asked_for_nor_paused() {
    const NAMED: &[u8] = b"with-the-referee";
    let identity = new_key();
    let config = referee_account_config("referee", &identity);
    let mut w = world_on(TestServer::start_with_config(&config).await).await;
    let referee = TestDevice::new("referee", &identity);
    register_service(&w.conn, &identity, &referee)
        .await
        .check("RegisterService");
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(NAMED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
    let committed = w.admin.upgrade();
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    let added = w.admin.commit_change(Change {
        add: vec![referee.pause_key_package()],
        ..Change::default()
    });
    w.admin_stream.accepted(added.envelope(&[&referee])).await;
    w.admin.confirm();
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    w.admin_stream.assert_quiet().await;
    let committed = w.admin.pause(&[&referee]);
    refused(&mut w.admin, &mut w.admin_stream, committed, POLICY).await;
}

// spec: device-pause/a-paused-device-stays-a-member
#[tokio::test]
async fn a_paused_device_sends_nothing_and_a_returned_one_gets_only_the_new() {
    let mut w = world_with_paused_phone().await;
    let stale = w.phone.epoch();
    say(&mut w.laptop, &mut w.laptop_stream, b"while away").await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let pausing = w.phone_stream.envelope().await;
    assert_eq!(pausing.kind, Kind::Commit as i32);
    w.phone_stream.ack(pausing.server_seq).await;
    w.phone_stream.assert_quiet().await;

    let old = w.phone.message(b"from the old leaf");
    let rejected = w
        .phone_stream
        .rejected(envelope(Kind::Application, stale, old))
        .await;
    let stale_epoch = pb::RejectionReason::StaleEpoch as i32;
    assert_eq!(rejected.reason, stale_epoch);
    let update = w.phone.self_update();
    w.phone.abort();
    let rejected = w
        .phone_stream
        .rejected(commit_envelope(stale, update, None))
        .await;
    assert_eq!(rejected.reason, stale_epoch);

    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    receive(&mut w.laptop_stream, &mut w.laptop).await;
    say(&mut w.laptop, &mut w.laptop_stream, b"welcome back").await;
    match w.phone_stream.next().await {
        Out::Envelope(got) => assert_eq!(w.phone.read_message(&got.ciphertext), b"welcome back"),
        other => panic!("expected the new message, got {other:?}"),
    }
}
