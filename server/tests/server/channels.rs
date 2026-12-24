//! channels on the server (change `channels`): the one channels group, who it
//! holds, the clear channel tag, private subscriptions and the push gate.
//!
//! Cast (crate::support::messaging::World): the admin (`akira`), Alice's laptop
//! and Bob's phone, all in the lobby. Both upload `0xF0A5` KeyPackages unless a
//! test says otherwise.

use std::time::Duration;

use crate::support::Check;
use crate::support::clients::{TestDevice, TestUser};
use crate::support::harness::{Conn, TestServer, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, World, commit_envelope_in, envelope_in, offline, reconnect, wait_offline,
    world,
};
use crate::support::pb;
use crate::support::pb::RejectionReason;
use crate::support::pb::envelope::Kind;
use crate::support::server_external_sender;
use tonic::Code;

const HUB: &[u8] = b"channels-group-1";
const MUSIC: [u8; 16] = [7; 16];

/// A world whose laptop and phone run a version 5 core.
async fn v5_world() -> World {
    let w = world().await;
    w.laptop.upload_channels_key_packages(&w.conn, 10).await;
    w.phone.upload_channels_key_packages(&w.conn, 10).await;
    w
}

async fn create_hub(w: &mut World) {
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_channels_group(HUB, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_channels_group(authed(w.admin.token(), request))
        .await
        .check("CreateChannelsGroup");
}

async fn fetch_for_hub(
    conn: &Conn,
    caller: &TestDevice,
    user: &TestUser,
) -> Result<Vec<pb::DeviceKeyPackage>, tonic::Status> {
    conn.keys()
        .fetch_key_packages(authed(
            caller.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(user.pb_user_id()),
                device_ids: vec![],
                group_id: HUB.to_vec(),
            },
        ))
        .await
        .map(|r| r.into_inner().devices)
}

/// The admin adds `user`'s device to the channels group; the device joins it
/// (its lobby moves to `other`).
async fn add(
    conn: &Conn,
    admin: &mut TestDevice,
    admin_stream: &mut Stream,
    user: &TestUser,
    device: &mut TestDevice,
    stream: &mut Stream,
) {
    let key_packages: Vec<Vec<u8>> = fetch_for_hub(conn, admin, user)
        .await
        .check("fetch for the channels group")
        .into_iter()
        .map(|d| d.key_package)
        .collect();
    assert_eq!(key_packages.len(), 1);
    let epoch = admin.epoch();
    let (commit, welcome) = admin.add(&key_packages);
    admin_stream
        .accepted(commit_envelope_in(
            HUB,
            epoch,
            commit,
            Some((welcome, &[&*device])),
        ))
        .await;
    admin.confirm();
    let got = stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    assert_eq!(got.group_id, HUB);
    device.swap_groups();
    device.join(&got.ciphertext);
    stream.ack_in(HUB, got.server_seq).await;
}

/// Alice's laptop and then Bob's phone join the channels group.
async fn everyone_in(w: &mut World) {
    create_hub(w).await;
    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.alice,
        &mut w.laptop,
        &mut w.laptop_stream,
    )
    .await;
    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.bob,
        &mut w.phone,
        &mut w.phone_stream,
    )
    .await;
    let commit = w.laptop_stream.envelope().await;
    w.laptop.receive_commit(&commit.ciphertext);
    w.laptop_stream.ack_in(HUB, commit.server_seq).await;
}

fn post(device: &mut TestDevice, channel_id: &[u8], silent: bool) -> pb::Envelope {
    let epoch = device.epoch();
    let mut envelope = envelope_in(HUB, Kind::Application, epoch, device.message(b"post"));
    envelope.channel_id = channel_id.to_vec();
    envelope.silent = silent;
    envelope
}

async fn subscribe(
    conn: &Conn,
    device: &TestDevice,
    channel_id: &[u8],
    subscribed: bool,
) -> Result<(), tonic::Status> {
    conn.prefs()
        .set_channel_subscription(authed(
            device.token(),
            pb::SetChannelSubscriptionRequest {
                channel_id: channel_id.to_vec(),
                subscribed,
            },
        ))
        .await
        .map(|_| ())
}

async fn set_token(conn: &Conn, device: &TestDevice, token: &str) {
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

async fn wait_pings(server: &TestServer, device: &TestDevice, expected: usize) {
    let deadline = tokio::time::Instant::now() + crate::support::messaging::WAIT;
    while server.pushes.count(&device.device_id) < expected {
        assert!(tokio::time::Instant::now() < deadline, "no ping arrived");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// spec: channels/the-channels-group
#[tokio::test]
async fn the_admin_creates_the_one_channels_group() {
    let mut w = v5_world().await;
    let server = server_external_sender(&w.conn).await;

    let request = w
        .phone
        .create_channels_group(HUB, &server, "akira@chat", true);
    let status = w
        .conn
        .admin()
        .create_channels_group(authed(w.phone.token(), request))
        .await
        .err()
        .check("Bob's CreateChannelsGroup");
    assert_eq!(status.code(), Code::PermissionDenied);

    let request = w
        .admin
        .create_channels_group(b"no-marker-group!", &server, "akira@chat", false);
    let status = w
        .conn
        .admin()
        .create_channels_group(authed(w.admin.token(), request))
        .await
        .err()
        .check("a channels group without 0xF0A5");
    assert_eq!(status.code(), Code::InvalidArgument);

    create_hub(&mut w).await;
    let kind: String = w
        .server
        .query(|db| {
            db.query_row(
                "SELECT kind FROM mls_groups WHERE group_id = ?1",
                [HUB],
                |r| r.get(0),
            )
        })
        .await;
    assert_eq!(kind, "channels");

    let request = w
        .admin
        .create_channels_group(b"second-channels!", &server, "akira@chat", true);
    let status = w
        .conn
        .admin()
        .create_channels_group(authed(w.admin.token(), request))
        .await
        .err()
        .check("a second channels group");
    assert_eq!(status.code(), Code::AlreadyExists);

    let status = w
        .conn
        .admin()
        .close_group(authed(
            w.admin.token(),
            pb::CloseGroupRequest {
                group_id: HUB.to_vec(),
            },
        ))
        .await
        .err()
        .check("closing the channels group");
    assert_eq!(status.code(), Code::FailedPrecondition);
}

// spec: channels/everyone-is-in-the-channels-group
#[tokio::test]
async fn the_admin_is_told_to_add_every_lobby_member() {
    let mut w = v5_world().await;
    create_hub(&mut w).await;
    let mut announced = Vec::new();
    for _ in 0..2 {
        let notice = w.admin_stream.join_notice().await;
        assert_eq!(notice.group_id, HUB);
        announced.push(notice.device.check("device").device_id);
    }
    announced.sort();
    let mut expected = vec![w.laptop.device_id.to_vec(), w.phone.device_id.to_vec()];
    expected.sort();
    assert_eq!(announced, expected);

    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.bob,
        &mut w.phone,
        &mut w.phone_stream,
    )
    .await;

    // On its next connect the admin hears only about the laptop.
    w.admin_stream = reconnect(&w.conn, &mut w.admin).await;
    let mut hub_notices = Vec::new();
    loop {
        let notice = w.admin_stream.join_notice().await;
        if notice.group_id == HUB {
            hub_notices.push(notice.device.check("device").device_id);
            break;
        }
    }
    assert_eq!(hub_notices, vec![w.laptop.device_id.to_vec()]);
}

// spec: channels/channels-reach-only-version-5-apps
#[tokio::test]
async fn an_old_app_is_never_announced_or_added() {
    let mut w = world().await;
    w.phone.upload_channels_key_packages(&w.conn, 10).await;
    w.laptop.upload_named_key_packages(&w.conn, 10).await;
    create_hub(&mut w).await;
    let notice = w.admin_stream.join_notice().await;
    assert_eq!(
        notice.device.check("device").device_id,
        w.phone.device_id.to_vec()
    );

    // The fetch for the channels group finds no capable KeyPackage for Alice.
    let found = fetch_for_hub(&w.conn, &w.admin, &w.alice)
        .await
        .check("fetch");
    assert!(found.is_empty());

    // OpenMLS itself refuses to build an Add of a leaf that lacks the group's
    // `0xF0A5`; the server's own check stands behind it.
    let key_package = w.laptop.named_key_package();
    let built =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.admin.add(&[key_package])));
    assert!(built.is_err());
}

// spec: channels/commit-authority-in-the-channels-group
#[tokio::test]
async fn a_member_cannot_add_another_member() {
    let mut w = v5_world().await;
    create_hub(&mut w).await;
    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.bob,
        &mut w.phone,
        &mut w.phone_stream,
    )
    .await;
    let key_package = w.laptop.channels_key_package();
    let epoch = w.phone.epoch();
    let (commit, welcome) = w.phone.add(&[key_package]);
    let rejected = w
        .phone_stream
        .rejected(commit_envelope_in(
            HUB,
            epoch,
            commit,
            Some((welcome, &[&w.laptop])),
        ))
        .await;
    assert_eq!(rejected.reason, RejectionReason::PolicyViolation as i32);
}

// spec: channels/channel-posts-carry-the-channel-id
#[tokio::test]
async fn the_tag_is_checked() {
    let mut w = v5_world().await;
    everyone_in(&mut w).await;

    // A tagged post and an untagged silent directory are accepted.
    w.phone_stream
        .accepted(post(&mut w.phone, &MUSIC, false))
        .await;
    w.admin_stream.accepted(post(&mut w.admin, &[], true)).await;

    // An untagged visible post, a short tag, and a tag outside the channels
    // group are malformed.
    for envelope in [
        post(&mut w.phone, &[], false),
        post(&mut w.phone, &[1; 15], false),
    ] {
        let rejected = w.phone_stream.rejected(envelope).await;
        assert_eq!(rejected.reason, RejectionReason::Malformed as i32);
    }
    w.phone.swap_groups();
    let epoch = w.phone.epoch();
    let mut lobby = envelope_in(GROUP_ID, Kind::Application, epoch, w.phone.message(b"hi"));
    lobby.channel_id = MUSIC.to_vec();
    let rejected = w.phone_stream.rejected(lobby).await;
    assert_eq!(rejected.reason, RejectionReason::Malformed as i32);

    // The stored post keeps the tag; recipients get the post without it.
    let tags: Vec<Option<Vec<u8>>> = w
        .server
        .query(|db| {
            let mut stmt = db.prepare(
                "SELECT channel_id FROM envelopes WHERE group_id = ?1 AND kind = 1
                 ORDER BY server_seq",
            )?;
            stmt.query_map([HUB], |r| r.get(0))?.collect()
        })
        .await;
    assert_eq!(tags, vec![Some(MUSIC.to_vec()), None]);
    let delivered = w.laptop_stream.envelope().await;
    assert_eq!(delivered.group_id, HUB);
    assert!(delivered.channel_id.is_empty());
}

// spec: channels/join-and-leave-a-channel
#[tokio::test]
async fn subscriptions_are_private_and_synced_on_connect() {
    let mut w = v5_world().await;
    create_hub(&mut w).await;

    // Not yet in the channels group: refused.
    let status = subscribe(&w.conn, &w.phone, &MUSIC, true)
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::PermissionDenied);

    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.bob,
        &mut w.phone,
        &mut w.phone_stream,
    )
    .await;
    let status = subscribe(&w.conn, &w.phone, &[1; 15], true)
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::InvalidArgument);
    for _ in 0..2 {
        subscribe(&w.conn, &w.phone, &MUSIC, true)
            .await
            .check("subscribe");
    }
    w.phone_stream = reconnect(&w.conn, &mut w.phone).await;
    let prefs = w.phone_stream.mute_prefs().await;
    assert_eq!(prefs.subscribed_channel_ids, vec![MUSIC.to_vec()]);

    subscribe(&w.conn, &w.phone, &MUSIC, false)
        .await
        .check("leave");
    w.phone_stream = reconnect(&w.conn, &mut w.phone).await;
    assert!(
        w.phone_stream
            .mute_prefs()
            .await
            .subscribed_channel_ids
            .is_empty()
    );

    let columns: Vec<String> = w
        .server
        .query(|db| {
            let mut stmt =
                db.prepare("SELECT name FROM pragma_table_info('channel_subscriptions')")?;
            stmt.query_map([], |r| r.get(0))?.collect()
        })
        .await;
    assert_eq!(columns, ["username", "channel_id"]);
}

// spec: channels/only-subscribers-are-woken
#[tokio::test]
async fn only_subscribers_are_woken_by_a_channel_post() {
    let mut w = v5_world().await;
    everyone_in(&mut w).await;
    set_token(&w.conn, &w.phone, "phone-fcm-token").await;
    set_token(&w.conn, &w.laptop, "laptop-fcm-token").await;
    subscribe(&w.conn, &w.laptop, &MUSIC, true)
        .await
        .check("Alice joins #music");

    w.phone_stream = offline(&w.conn, &w.phone).await;
    w.laptop_stream = offline(&w.conn, &w.laptop).await;
    wait_offline(&w.server, &w.phone).await;
    wait_offline(&w.server, &w.laptop).await;
    w.admin_stream
        .accepted(post(&mut w.admin, &MUSIC, false))
        .await;

    wait_pings(&w.server, &w.laptop, 1).await;
    assert_eq!(w.server.pushes.count(&w.phone.device_id), 0);

    // Bob's copy is queued all the same.
    w.phone_stream = reconnect(&w.conn, &mut w.phone).await;
    let envelope = w.phone_stream.envelope().await;
    assert_eq!(envelope.group_id, HUB);
}

// spec: hidden-game-groups/each-chat-has-at-most-one-hidden-game-group
// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
// spec: channels/games-in-a-channel
#[tokio::test]
async fn the_channels_share_one_hidden_game_group() {
    const GAME: &[u8] = b"channel-game-grp";
    let mut w = v5_world().await;
    create_hub(&mut w).await;
    add(
        &w.conn,
        &mut w.admin,
        &mut w.admin_stream,
        &w.alice,
        &mut w.laptop,
        &mut w.laptop_stream,
    )
    .await;
    w.laptop.upload_game_key_packages(&w.conn, 10).await;
    let server = server_external_sender(&w.conn).await;

    let me = w
        .conn
        .devices()
        .get_self(authed(w.laptop.token(), pb::GetSelfRequest {}))
        .await
        .check("GetSelf")
        .into_inner();
    assert!(me.channel_games, "the app may offer games in channels");

    let request = w
        .laptop
        .create_game_group(b"alices-game-grp1", &server, &["akira@chat"], HUB);
    let refused = w
        .conn
        .game_groups()
        .create_game_group(authed(w.laptop.token(), request))
        .await;
    assert_eq!(
        refused.err().map(|s| s.code()),
        Some(Code::PermissionDenied),
        "only the admin's devices create it"
    );
    let request = w
        .admin
        .create_game_group(GAME, &server, &["akira@chat"], HUB);
    let created = w
        .conn
        .game_groups()
        .create_game_group(authed(w.admin.token(), request.clone()))
        .await
        .check("CreateGameGroup")
        .into_inner();
    assert!(created.created);
    let again = w
        .conn
        .game_groups()
        .create_game_group(authed(w.admin.token(), request))
        .await
        .check("CreateGameGroup again")
        .into_inner();
    assert!(!again.created, "one game group serves every channel");
    assert_eq!(again.group_id, GAME);

    let key_packages: Vec<Vec<u8>> = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            w.admin.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(w.alice.pb_user_id()),
                device_ids: vec![],
                group_id: GAME.to_vec(),
            },
        ))
        .await
        .check("fetch for the game group")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect();
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&key_packages);
    w.admin_stream
        .accepted(commit_envelope_in(
            GAME,
            epoch,
            commit,
            Some((welcome, &[&w.laptop])),
        ))
        .await;
}
