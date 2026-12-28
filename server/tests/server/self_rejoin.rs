//! self-rejoin on the server (change `quiet-devices-self-rejoin`): which external
//! commits it accepts, the group state it keeps and serves for them, and the asks
//! of a device that may not return by itself.
//!
//! Cast (crate::support::messaging::World): the admin (`akira`), Alice's laptop
//! and Bob's phone in the lobby, each on a current core.

use server::auth::Caller;
use server::membership::{CommitContext, GroupState, HandshakeRejection};
use tonic::Code;

use crate::support::clients::{TestDevice, capabilities};
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, World, commit_envelope, envelope, receive, say, world,
};
use crate::support::pause::{
    Change, PAST_LIMIT, QUIET_TIME, come_back, commit_over_stream, go_offline, next_upkeep,
    pause_capabilities, quiet_phone_world_on, return_by_itself, upgrade_all,
    world_with_paused_phone, world_with_paused_phone_on,
};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, invite_user, link_device, pb, server_external_sender};

const POLICY: i32 = pb::RejectionReason::PolicyViolation as i32;
const MALFORMED: i32 = pb::RejectionReason::Malformed as i32;
const DM: &[u8] = b"alice-and-bob-dm";

fn denied(answer: Result<pb::GetRejoinInfoResponse, tonic::Status>) -> tonic::Status {
    let status = answer.err().check("GetRejoinInfo refused");
    assert_eq!(status.code(), Code::PermissionDenied);
    status
}

/// Every `MembershipUpkeep` among the frames `stream` holds.
async fn upkeeps(stream: &mut Stream) -> Vec<pb::MembershipUpkeep> {
    stream.sync().await;
    stream
        .take_frames()
        .into_iter()
        .filter_map(|frame| match frame {
            Out::MembershipUpkeep(upkeep) => Some(upkeep),
            _ => None,
        })
        .collect()
}

/// The groups `stream` says this device was paused in unseen.
async fn pauses_told(stream: &mut Stream) -> Vec<Vec<u8>> {
    stream.sync().await;
    stream
        .take_frames()
        .into_iter()
        .filter_map(|frame| match frame {
            Out::RemovedNotice(notice) if notice.missed_since.is_none() => Some(notice.group_id),
            _ => None,
        })
        .collect()
}

/// The next `RejoinNotice`, past other frames.
async fn rejoin_notice(stream: &mut Stream) -> pb::RejoinNotice {
    loop {
        if let Out::RejoinNotice(notice) = stream.next().await {
            return notice;
        }
    }
}

/// Alice's laptop opens the DM with Bob as a group past the gate and adds
/// `others`, whose lobby moves to [`TestDevice::other`].
async fn open_dm(w: &mut World, others: &mut [(&mut TestDevice, &mut Stream)]) {
    let server = server_external_sender(&w.conn).await;
    let users = ("alice@chat", "bob@chat");
    w.laptop.upload_dm_key_packages(&w.conn, 10).await;
    let request = w.laptop.create_dm(DM, &server, users, w.bob.pb_user_id());
    w.conn
        .dms()
        .create_dm(authed(w.laptop.token(), request))
        .await
        .check("CreateDm");
    let committed = w.laptop.upgrade();
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();
    let added = w.laptop.commit_change(Change {
        add: others.iter().map(|(d, _)| d.pause_key_package()).collect(),
        ..Change::default()
    });
    let joiners: Vec<&TestDevice> = others.iter().map(|(d, _)| &**d).collect();
    w.laptop_stream.accepted(added.envelope(&joiners)).await;
    w.laptop.confirm();
    for (device, stream) in others.iter_mut() {
        let welcome = stream.envelope().await;
        assert_eq!(welcome.kind, Kind::Welcome as i32);
        device.swap_groups();
        device.join(&welcome.ciphertext);
        stream.ack_in(DM, welcome.server_seq).await;
        stream.sync().await;
    }
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test]
async fn a_phone_away_past_the_commit_log_hears_of_its_pause() {
    let mut w = world_with_paused_phone().await;
    // Within `commit_log_ttl` the commit itself tells it.
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    assert!(pauses_told(&mut w.phone_stream).await.is_empty());
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server
        .clock
        .advance(protocol::message_delivery::COMMIT_LOG_TTL);
    w.server.sweep().await;
    for _ in 0..2 {
        come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
        assert_eq!(pauses_told(&mut w.phone_stream).await, [GROUP_ID]);
    }
}

// spec: self-rejoin/a-device-returns-without-help
// spec: device-pause/a-quiet-device-is-paused
#[tokio::test]
async fn bobs_only_phone_is_paused_and_returns_while_everyone_is_offline() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    say(&mut w.laptop, &mut w.laptop_stream, b"before the pause").await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let upkeep = next_upkeep(&mut w.laptop_stream).await;
    assert_eq!(upkeep.quiet, vec![w.phone.device_ref()]);
    let committed = w.laptop.pause(&[&w.phone]);
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();
    say(&mut w.laptop, &mut w.laptop_stream, b"while Bob is away").await;
    go_offline(&w.server, &w.conn, &w.laptop, &mut w.laptop_stream).await;
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    go_offline(&w.server, &w.conn, &w.admin, &mut w.admin_stream).await;

    w.server
        .clock
        .advance(std::time::Duration::from_secs(4 * 24 * 3600));
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let kept = w.phone_stream.envelope().await;
    assert_eq!(w.phone.read_message(&kept.ciphertext), b"before the pause");
    w.phone_stream.ack(kept.server_seq).await;
    let pause = receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!(pause.kind, Kind::Commit as i32);
    assert!(!w.phone.group().is_active(), "the phone sees its pause");
    w.phone_stream.assert_quiet().await;

    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    say(&mut w.phone, &mut w.phone_stream, b"I am back").await;

    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let returned = receive(&mut w.laptop_stream, &mut w.laptop).await;
    assert_eq!(returned.kind, Kind::Commit as i32);
    let message = w.laptop_stream.envelope().await;
    assert_eq!(w.laptop.read_message(&message.ciphertext), b"I am back");
    assert_eq!(w.laptop.group().members().count(), 3);

    // The old entry stays until a commit drops it, as any member may now.
    let phone = w.phone.device_id;
    assert!(w.laptop.paused_set().get(&phone).is_some());
    let dropped = w.laptop.edit_paused(|set| {
        set.drop_entry(&phone);
    });
    w.laptop_stream.accepted(dropped.envelope(&[])).await;
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test]
async fn a_stuck_laptop_replaces_its_own_leaf() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    let state = w
        .laptop
        .rejoin_info(&w.conn, GROUP_ID)
        .await
        .check("GetRejoinInfo");

    // Its new leaf must be as capable as the one it replaces.
    let credential = w.laptop.credential_with_key();
    let old_app = w.laptop.rejoin_as(&state, credential, capabilities());
    let rejected = w.laptop_stream.rejected(old_app.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);

    let committed = w.laptop.rejoin(&state);
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    receive(&mut w.phone_stream, &mut w.phone).await;
    assert_eq!(
        w.admin.group().members().count(),
        3,
        "the laptop is there once"
    );
    say(&mut w.admin, &mut w.admin_stream, b"hello again").await;
    let got = w.laptop_stream.envelope().await;
    assert_eq!(w.laptop.read_message(&got.ciphertext), b"hello again");
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test]
async fn two_devices_returning_at_once_take_two_epochs() {
    let mut w = quiet_phone_world_on(TestServer::start().await).await;
    go_offline(&w.server, &w.conn, &w.laptop, &mut w.laptop_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    next_upkeep(&mut w.admin_stream).await;
    let committed = w.admin.pause(&[&w.phone, &w.laptop]);
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    receive(&mut w.phone_stream, &mut w.phone).await;
    receive(&mut w.laptop_stream, &mut w.laptop).await;

    let phone_state = w.phone.rejoin_info(&w.conn, GROUP_ID).await.check("phone");
    let laptop_state = w
        .laptop
        .rejoin_info(&w.conn, GROUP_ID)
        .await
        .check("laptop");
    assert_eq!(phone_state, laptop_state);
    let first = w.phone.rejoin(&phone_state);
    let second = w.laptop.rejoin(&laptop_state);
    w.phone_stream.accepted(first.envelope(&[])).await;
    let rejected = w.laptop_stream.rejected(second.envelope(&[])).await;
    assert_eq!(rejected.reason, pb::RejectionReason::StaleEpoch as i32);
    assert_eq!(rejected.current_epoch, phone_state.epoch + 1);

    return_by_itself(&w.conn, &mut w.laptop, &mut w.laptop_stream, GROUP_ID).await;
    receive(&mut w.phone_stream, &mut w.phone).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    assert_eq!(w.admin.group().members().count(), 3);
    assert_eq!(w.admin.epoch(), w.laptop.epoch());
}

// spec: self-rejoin/who-may-rejoin
#[tokio::test]
async fn nobody_but_the_paused_device_uses_its_entry() {
    let mut w = world_with_paused_phone().await;
    let state = w
        .laptop
        .rejoin_info(&w.conn, GROUP_ID)
        .await
        .check("a member's own state");

    // Dan holds a stolen GroupInfo and tree, but is in no group.
    let (_dan, mut dan) = invite_user(&w.conn, &w.admin, "dan").await;
    let mut dan_stream = Stream::open(&w.conn, &dan).await;
    denied(dan.rejoin_info(&w.conn, GROUP_ID).await);
    let stranger = dan.rejoin(&state);
    let rejected = dan_stream.rejected(stranger.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);

    // With the phone's certificate, but not its MLS key.
    let mut forged = dan.credential_with_key();
    forged.credential = w.phone.credential_with_key().credential;
    let forged = dan.rejoin_as(&state, forged, pause_capabilities());
    let rejected = dan_stream.rejected(forged.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);

    // The phone's own commit, on another device's stream.
    let phones = w.phone.rejoin(&state);
    for stream in [&mut dan_stream, &mut w.laptop_stream] {
        let rejected = stream.rejected(phones.envelope(&[])).await;
        assert_eq!(rejected.reason, POLICY);
    }

    // Bob's other device, never in the lobby.
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let mut tablet = link_device(&w.conn, &w.bob, &w.phone).await;
    let mut tablet_stream = Stream::open(&w.conn, &tablet).await;
    denied(tablet.rejoin_info(&w.conn, GROUP_ID).await);
    let other = tablet.rejoin(&state);
    let rejected = tablet_stream.rejected(other.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);

    // The group is where it was: the phone itself still returns.
    w.phone_stream.accepted(phones.envelope(&[])).await;
}

// spec: self-rejoin/who-may-rejoin
#[tokio::test]
async fn an_evicted_phone_does_not_come_back() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    let leaf = w.admin.find_leaf(&w.phone).check("the phone's leaf");
    let removed = w.admin.commit_change(Change {
        remove: vec![leaf],
        ..Change::default()
    });
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        removed,
        &mut [(&mut w.laptop, &mut w.laptop_stream)],
    )
    .await;
    denied(w.phone.rejoin_info(&w.conn, GROUP_ID).await);
    let state = w.laptop.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let committed = w.phone.rejoin(&state);
    let rejected = w.phone_stream.rejected(committed.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);
}

// spec: self-rejoin/who-may-rejoin
#[tokio::test]
async fn a_revoked_phone_is_refused_even_past_authentication() {
    let mut w = world_with_paused_phone().await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let state = w.phone.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let commit = w.phone.rejoin(&state).commit;
    let caller = Caller {
        user_id: "bob@chat".into(),
        username: "bob".into(),
        device_id: w.phone.device_id,
        is_admin: false,
        is_server_admin: false,
        is_service: false,
    };
    let state = w.server.state.clone();
    let clock = w.server.clock.clone();
    let check = || {
        let (caller, commit) = (caller.clone(), commit.clone());
        let (hub, now) = (state.hub.clone(), server::runtime::Clock::now(&clock));
        let limits = state.config.limits;
        let store = state.store.clone();
        async move {
            store
                .call(move |conn| {
                    let ctx = CommitContext {
                        server_id: "chat",
                        referee: None,
                        now,
                        limits,
                        hub: &hub,
                    };
                    let mut group = GroupState::load(conn, GROUP_ID)?.check("the group");
                    let info = group.rejoin_state(conn, &ctx, &caller)?.is_ok();
                    Ok((info, group.check_commit(conn, &caller, &ctx, &commit)?))
                })
                .await
        }
    };
    let (served, accepted) = check().await.check("before the revocation");
    assert!(served && accepted.is_ok());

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
    let (served, refused) = check().await.check("after the revocation");
    assert!(!served);
    assert!(
        matches!(&refused, Err(HandshakeRejection::PolicyViolation(_))),
        "{refused:?}"
    );
}

// spec: self-rejoin/return-setting
#[tokio::test]
async fn with_the_setting_off_an_admin_agrees_first() {
    let mut w = world_with_paused_phone().await;
    let setting = w.admin.edit_paused(|set| set.auto_return = false);
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        setting,
        &mut [(&mut w.laptop, &mut w.laptop_stream)],
    )
    .await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    denied(w.phone.rejoin_info(&w.conn, GROUP_ID).await);
    let state = w.laptop.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let committed = w.phone.rejoin(&state);
    let rejected = w.phone_stream.rejected(committed.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);

    // The setting does not affect a device that still has a leaf.
    w.laptop
        .rejoin_info(&w.conn, GROUP_ID)
        .await
        .check("a member's resync");

    let key_package = w.phone.pause_key_package();
    let outcome = w
        .phone
        .request_readd(&w.conn, GROUP_ID, key_package.clone())
        .await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);
    let notice = rejoin_notice(&mut w.admin_stream).await;
    assert_eq!(notice.device, Some(w.phone.device_ref()));
    w.admin_stream.assert_quiet().await;
    w.laptop_stream.assert_quiet().await;

    // An admin that was away hears of it on connect, once.
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    w.admin_stream.assert_quiet().await;

    let agreed = w.admin.add_back(&w.phone, key_package);
    w.admin_stream.accepted(agreed.envelope(&[&w.phone])).await;
    w.admin.confirm();
    let welcome = loop {
        let envelope = w.phone_stream.envelope().await;
        w.phone_stream.ack(envelope.server_seq).await;
        if envelope.kind == Kind::Welcome as i32 {
            break envelope;
        }
    };
    w.phone.join(&welcome.ciphertext);
    assert!(w.phone.paused_set().get(&w.phone.device_id).is_none());
    say(&mut w.phone, &mut w.phone_stream, b"thanks").await;
}

// spec: self-rejoin/return-setting
// spec: self-rejoin/return-limit
#[tokio::test]
async fn the_only_admin_returns_whatever_the_setting_and_the_limit() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    let setting = w.admin.edit_paused(|set| set.auto_return = false);
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        setting,
        &mut [
            (&mut w.laptop, &mut w.laptop_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
    )
    .await;
    go_offline(&w.server, &w.conn, &w.admin, &mut w.admin_stream).await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let committed = w.laptop.pause(&[&w.admin, &w.phone]);
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    w.laptop.confirm();

    w.server.clock.advance(PAST_LIMIT);
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    let named = upkeeps(&mut w.laptop_stream).await;
    let named = named.first().check("an upkeep");
    assert_eq!(
        named.needs_approval,
        vec![w.phone.device_ref()],
        "nobody could agree to the admin"
    );
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    denied(w.phone.rejoin_info(&w.conn, GROUP_ID).await);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    return_by_itself(&w.conn, &mut w.admin, &mut w.admin_stream, GROUP_ID).await;
}

// spec: self-rejoin/return-limit
#[tokio::test]
async fn past_the_limit_the_admin_is_asked_once_the_entry_is_marked() {
    let mut w = world_with_paused_phone().await;
    let phone = w.phone.device_id;
    w.server.clock.advance(PAST_LIMIT);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    upkeeps(&mut w.admin_stream).await;
    let named = upkeeps(&mut w.laptop_stream).await;
    assert_eq!(
        named.first().check("an upkeep").needs_approval,
        vec![w.phone.device_ref()]
    );

    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    denied(w.phone.rejoin_info(&w.conn, GROUP_ID).await);
    let state = w.laptop.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let committed = w.phone.rejoin(&state);
    let rejected = w.phone_stream.rejected(committed.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);
    let key_package = w.phone.pause_key_package();
    let outcome = w
        .phone
        .request_readd(&w.conn, GROUP_ID, key_package.clone())
        .await;
    assert_eq!(outcome, pb::ReaddOutcome::Asked);
    w.admin_stream.assert_quiet().await;

    let marked = w.laptop.edit_paused(|set| {
        assert!(set.require_approval(&phone));
    });
    w.laptop_stream.accepted(marked.envelope(&[])).await;
    w.laptop.confirm();
    let mut notices = Vec::new();
    for _ in 0..2 {
        match w.admin_stream.next().await {
            Out::Envelope(commit) => {
                w.admin.receive_commit(&commit.ciphertext);
                w.admin_stream.ack(commit.server_seq).await;
            }
            Out::RejoinNotice(notice) => notices.push(notice.device),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(notices, vec![Some(w.phone.device_ref())]);

    // Nothing clears the mark but dropping the entry.
    let cleared = {
        let credential = w.phone.device_credential();
        w.admin.edit_paused(|set| {
            set.drop_entry(&phone);
            set.pause(credential).check("room");
        })
    };
    let rejected = w.admin_stream.rejected(cleared.envelope(&[])).await;
    assert_eq!(rejected.reason, POLICY);
    w.admin.abort();
    denied(w.phone.rejoin_info(&w.conn, GROUP_ID).await);

    let agreed = w.admin.add_back(&w.phone, key_package);
    w.admin_stream.accepted(agreed.envelope(&[&w.phone])).await;
}

// spec: self-rejoin/return-limit
#[tokio::test]
async fn bob_agrees_to_his_old_phone_on_his_tablet() {
    let mut w = world_with_paused_phone().await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let mut tablet = link_device(&w.conn, &w.bob, &w.phone).await;
    tablet.upload_key_packages(&w.conn, 10).await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    let mut tablet_stream = Stream::open(&w.conn, &tablet).await;
    let added = w.admin.commit_change(Change {
        add: vec![tablet.pause_key_package()],
        ..Change::default()
    });
    w.admin_stream.accepted(added.envelope(&[&tablet])).await;
    w.admin.confirm();
    receive(&mut tablet_stream, &mut tablet).await;

    w.server.clock.advance(PAST_LIMIT);
    come_back(&w.conn, &mut tablet, &mut tablet_stream).await;
    upkeeps(&mut tablet_stream).await;
    let phone = w.phone.device_id;
    let marked = tablet.edit_paused(|set| {
        assert!(set.require_approval(&phone));
    });
    tablet_stream.accepted(marked.envelope(&[])).await;
    tablet.confirm();
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let key_package = w.phone.pause_key_package();
    w.phone
        .request_readd(&w.conn, GROUP_ID, key_package.clone())
        .await;
    let notice = rejoin_notice(&mut tablet_stream).await;
    assert_eq!(notice.device, Some(w.phone.device_ref()));
    let agreed = tablet.add_back(&w.phone, key_package);
    tablet_stream.accepted(agreed.envelope(&[&w.phone])).await;
}

// spec: self-rejoin/a-device-returns-without-help
// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[tokio::test]
async fn both_sides_of_a_dm_return_and_no_one_else_gets_its_state() {
    let mut w = world().await;
    let mut tablet = link_device(&w.conn, &w.alice, &w.laptop).await;
    tablet.upload_key_packages(&w.conn, 10).await;
    let mut tablet_stream = Stream::open(&w.conn, &tablet).await;
    let mut phone = w.phone;
    let mut phone_stream = w.phone_stream;
    w.phone = TestDevice::new("nobody", &crate::support::clients::new_key());
    w.phone_stream = crate::support::messaging::offline(&w.conn, &w.admin).await;
    w.admin_stream = Stream::open(&w.conn, &w.admin).await;
    open_dm(
        &mut w,
        &mut [
            (&mut phone, &mut phone_stream),
            (&mut tablet, &mut tablet_stream),
        ],
    )
    .await;
    go_offline(&w.server, &w.conn, &phone, &mut phone_stream).await;
    go_offline(&w.server, &w.conn, &w.laptop, &mut w.laptop_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut tablet, &mut tablet_stream).await;
    let committed = tablet.pause(&[&phone, &w.laptop]);
    tablet_stream.accepted(committed.envelope(&[])).await;
    go_offline(&w.server, &w.conn, &tablet, &mut tablet_stream).await;

    // The admin is in no DM of others, and cannot tell this one from none.
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    let theirs = denied(w.admin.rejoin_info(&w.conn, DM).await);
    let unknown = denied(w.admin.rejoin_info(&w.conn, b"no-such-group").await);
    assert_eq!(theirs.message(), unknown.message());

    come_back(&w.conn, &mut phone, &mut phone_stream).await;
    return_by_itself(&w.conn, &mut phone, &mut phone_stream, DM).await;
    come_back(&w.conn, &mut w.laptop, &mut w.laptop_stream).await;
    return_by_itself(&w.conn, &mut w.laptop, &mut w.laptop_stream, DM).await;
    let epoch = w.laptop.epoch();
    let text = w.laptop.message(b"both back");
    w.laptop_stream
        .accepted(crate::support::messaging::envelope_in(
            DM,
            Kind::Application,
            epoch,
            text,
        ))
        .await;
    let read = loop {
        let got = phone_stream.envelope().await;
        if got.epoch < epoch - 1 {
            continue;
        }
        if got.kind == Kind::Application as i32 {
            break phone.read_message(&got.ciphertext);
        }
        phone.receive_commit(&got.ciphertext);
    };
    assert_eq!(read, b"both back");
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[tokio::test]
async fn a_commit_without_the_new_epochs_valid_state_is_malformed() {
    let mut w = world().await;
    upgrade_all(&mut w).await;
    let before = w.admin.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    assert_eq!(before.epoch, w.admin.epoch());

    let committed = w.admin.commit_change(Change::default());
    let mut broken_signature = committed.group_info.clone();
    *broken_signature.last_mut().check("a byte") ^= 1;
    for group_info in [
        Vec::new(),
        b"no GroupInfo".to_vec(),
        before.group_info.clone(),
        broken_signature,
    ] {
        let mut envelope = committed.envelope(&[]);
        envelope.group_info = group_info;
        let rejected = w.admin_stream.rejected(envelope).await;
        assert_eq!(rejected.reason, MALFORMED);
    }
    // Another member's GroupInfo of the very epoch the commit creates.
    w.laptop.receive_commit(&committed.commit);
    let mut others = committed.envelope(&[]);
    others.group_info = w.laptop.public_state().group_info;
    let rejected = w.admin_stream.rejected(others).await;
    assert_eq!(rejected.reason, MALFORMED, "signed by another member");
    let unchanged = w.admin.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    assert_eq!(unchanged, before);

    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    let after = w.admin.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    assert_eq!(after.epoch, before.epoch + 1);
    assert_eq!(after.group_info, committed.group_info);
    let kept: i64 = w
        .server
        .query(|db| db.query_row("SELECT count(*) FROM group_infos", [], |row| row.get(0)))
        .await;
    assert_eq!(kept, 1, "only the newest state is kept");

    let text = w.admin.message(b"hi");
    let mut message = envelope(Kind::Application, w.admin.epoch(), text);
    message.group_info = committed.group_info;
    let rejected = w.admin_stream.rejected(message).await;
    assert_eq!(rejected.reason, MALFORMED, "only a commit carries a state");
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
// spec: multi-group/closing-a-named-group
#[tokio::test]
async fn a_closed_group_serves_no_state() {
    const NAMED: &[u8] = b"weekend-group-01";
    let mut w = world().await;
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
    w.admin
        .rejoin_info(&w.conn, NAMED)
        .await
        .check("the state of the open group");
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
    let closed = denied(w.admin.rejoin_info(&w.conn, NAMED).await);
    let unknown = denied(w.admin.rejoin_info(&w.conn, b"no-such-group").await);
    assert_eq!(closed.message(), unknown.message());
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[tokio::test]
async fn an_external_commit_on_an_old_state_is_stale() {
    let mut w = world_with_paused_phone().await;
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    let old = w.phone.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let committed = w.laptop.commit_change(Change::default());
    w.laptop_stream.accepted(committed.envelope(&[])).await;
    let returning = w.phone.rejoin(&old);
    let rejected = w.phone_stream.rejected(returning.envelope(&[])).await;
    assert_eq!(rejected.reason, pb::RejectionReason::StaleEpoch as i32);
    // An external commit carries the state it creates, too.
    let state = w.phone.rejoin_info(&w.conn, GROUP_ID).await.check("state");
    let returning = w.phone.rejoin(&state);
    let bare = commit_envelope(returning.epoch, returning.commit.clone(), None);
    let rejected = w.phone_stream.rejected(bare).await;
    assert_eq!(rejected.reason, MALFORMED);
    w.phone_stream.accepted(returning.envelope(&[])).await;
}

// spec: self-rejoin/return-setting
// spec: hidden-game-groups/a-hidden-game-group-mirrors-its-chat
#[tokio::test]
async fn a_hidden_game_group_waits_for_the_return_to_its_chat() {
    const GAME: &[u8] = b"lobby-game-group";
    let mut w = world_with_paused_phone_on(TestServer::start().await).await;
    phone_back_in_the_lobby(&mut w).await;
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_game_group(GAME, &server, &["akira@chat"], GROUP_ID);
    w.conn
        .game_groups()
        .create_game_group(authed(w.admin.token(), request))
        .await
        .check("CreateGameGroup");
    let committed = w.admin.upgrade();
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    let added = w.admin.commit_change(Change {
        add: vec![w.phone.pause_key_package()],
        ..Change::default()
    });
    w.admin_stream.accepted(added.envelope(&[&w.phone])).await;
    w.admin.confirm();

    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    come_back(&w.conn, &mut w.admin, &mut w.admin_stream).await;
    let named: Vec<Vec<u8>> = upkeeps(&mut w.admin_stream)
        .await
        .into_iter()
        .map(|upkeep| upkeep.group_id)
        .collect();
    assert!(named.contains(&GAME.to_vec()) && named.contains(&GROUP_ID.to_vec()));
    let committed = w.admin.pause(&[&w.phone]);
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();
    w.admin.swap_groups();
    let committed = w.admin.pause(&[&w.phone]);
    w.admin_stream.accepted(committed.envelope(&[])).await;
    w.admin.confirm();

    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    denied(w.phone.rejoin_info(&w.conn, GAME).await);
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GAME).await;
}

/// Bob's paused phone returns to the lobby and its old entry is dropped.
async fn phone_back_in_the_lobby(w: &mut World) {
    come_back(&w.conn, &mut w.phone, &mut w.phone_stream).await;
    return_by_itself(&w.conn, &mut w.phone, &mut w.phone_stream, GROUP_ID).await;
    receive(&mut w.admin_stream, &mut w.admin).await;
    let phone = w.phone.device_id;
    let dropped = w.admin.edit_paused(|set| {
        set.drop_entry(&phone);
    });
    w.admin_stream.accepted(dropped.envelope(&[])).await;
    w.admin.confirm();
}
