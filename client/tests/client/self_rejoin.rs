//! device-pause and self-rejoin on the device, end to end against the real
//! server: members pause a quiet phone, and it comes back with nobody's help.
//! A dishonest server is the real one with rows of its database changed. The
//! rules alone are tested in `pause_commits.rs`, the step in
//! `engine_rejoin.rs`.

use std::time::Duration;

use crate::support::away::{
    AWAY, asks, bob_paused, count, dm_with, go_offline, group_chat, has_text, leaves, lobby_epoch,
    months_pass, pass, prompted, says, start, start_and_ask, three, wait_accepted,
    wait_needs_approval, wait_paused, wait_text,
};
use crate::support::device::{self, Device, invited_while_admin_away, member, user};
use crate::support::members::{Member as MlsMember, User, wire};
use crate::support::referee;
use crate::support::server::{ADMIN, TestServer};
use crate::support::{Check, start_time};
use client::identity::DeviceKeys;
use client::mls::group as mls_group;
use client::mls::rejoin::{Known, RejoinState};
use client::store::Store;
use client::{ChatId, ClientError, DATABASE_FILE, Event, ReturnSetting, SendStatus};
use openmls::prelude::tls_codec::Serialize as _;
use openmls_traits::OpenMlsProvider as _;

/// Long enough for every member asked to have tried its upkeep.
const SETTLED: Duration = Duration::from_secs(5);

// spec: self-rejoin/a-device-returns-without-help
// spec: self-rejoin/a-waiting-return-never-blocks-the-user
// spec: device-pause/a-quiet-device-is-paused
#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_phone_is_paused_and_returns_with_nobody_online() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    let dm = admin.client.open_dm(&user("bob")).await.check("open");
    let id = admin
        .client
        .send_message_in(dm, "just us", &[], None)
        .check("send");
    wait_accepted(&admin, id).await;
    wait_text(&bob, "just us").await;
    says(&admin, "before", &[&bob, &carol]).await;
    go_offline(&server, &bob).await;

    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 2).await;
    assert_eq!(leaves(&server, &bob).await, 0);
    says(&admin, "while away", &[&carol]).await;
    let held = bob.client.send_text("on my way").check("type offline");
    let bob_dm = dm_with(&bob, ADMIN).check("the DM");
    let held_dm = bob
        .client
        .send_message_in(bob_dm, "hi you", &[], None)
        .check("type offline");
    go_offline(&server, &admin).await;
    go_offline(&server, &carol).await;

    let asked = asks(&bob);
    start(&mut bob).await;
    wait_accepted(&bob, held).await;
    wait_accepted(&bob, held_dm).await;
    assert_eq!(leaves(&server, &bob).await, 2);
    assert_eq!(asks(&bob), asked, "{:?}", bob.events());
    assert!(has_text(&bob, "before") && has_text(&bob, "just us"));

    start(&mut admin).await;
    start(&mut carol).await;
    let everyone = [member(&admin), member(&bob), member(&carol)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    for device in [&admin, &carol] {
        wait_text(device, "on my way").await;
    }
    wait_text(&admin, "hi you").await;
    says(&admin, "welcome back", &[&bob, &carol]).await;
    says(&bob, "thanks", &[&admin, &carol]).await;
    assert!(!has_text(&bob, "while away"), "read what it was paused for");
    for device in [&admin, &carol] {
        assert!(!prompted(device), "somebody was asked");
    }
}

// spec: device-pause/a-quiet-device-is-paused
#[tokio::test(flavor = "multi_thread")]
async fn members_asked_at_once_pause_a_phone_once() {
    let server = TestServer::start().await;
    let (mut admin, bob, mut carol) = three(&server).await;
    go_offline(&server, &bob).await;
    let before = lobby_epoch(&server).await;
    // Slow enough that a second member often commits before it saw the first.
    server.relay.delay(Duration::from_millis(400));
    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 1).await;
    server.sweep().await;
    tokio::time::sleep(SETTLED).await;
    server.relay.delay(Duration::ZERO);
    assert_eq!(lobby_epoch(&server).await, before + 1);
    says(&admin, "still here", &[&carol]).await;
    says(&carol, "me too", &[&admin]).await;
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test(flavor = "multi_thread")]
async fn two_phones_returning_at_once_both_get_back() {
    let server = TestServer::start().await;
    let (mut admin, bob, carol) = three(&server).await;
    go_offline(&server, &bob).await;
    go_offline(&server, &carol).await;
    pass(&server, AWAY, &mut [&mut admin]).await;
    wait_paused(&server, &bob, 1).await;
    wait_paused(&server, &carol, 1).await;
    go_offline(&server, &admin).await;
    server.relay.delay(Duration::from_millis(100));
    let asked = (asks(&bob), asks(&carol));
    let (b, c) = tokio::join!(bob.client.start(), carol.client.start());
    b.check("start bob");
    c.check("start carol");
    // What one says before the other is back, the other never reads.
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while leaves(&server, &bob).await + leaves(&server, &carol).await < 2 {
        assert!(tokio::time::Instant::now() < deadline, "not both are back");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    says(&bob, "bob is back", &[&carol]).await;
    says(&carol, "carol is back", &[&bob]).await;
    assert_eq!((asks(&bob), asks(&carol)), asked);
}

// spec: self-rejoin/a-device-returns-without-help
// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_killed_before_the_answer_is_back_after_the_restart() {
    let server = TestServer::start().await;
    let (admin, mut bob, carol) = bob_paused(&server).await;
    go_offline(&server, &admin).await;
    go_offline(&server, &carol).await;
    let before = lobby_epoch(&server).await;

    // The server takes Bob's external commit; he never hears of it.
    let store = server.state.store.clone();
    server.relay.lose_answers_once(move || {
        let store = store.clone();
        async move {
            store
                .call(|db| {
                    Ok(db.query_row(
                        "SELECT count(*) > 0 FROM envelopes
                         WHERE kind = 2 AND accepted_at = (SELECT max(accepted_at) FROM envelopes)
                           AND server_seq = (SELECT max(server_seq) FROM envelopes)
                           AND sender_device_id NOT IN
                               (SELECT device_id FROM devices WHERE username <> 'bob')",
                        [],
                        |row| row.get::<_, bool>(0),
                    )?)
                })
                .await
                .check("query")
        }
    });
    bob.client.start().await.check("start bob");
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while lobby_epoch(&server).await == before {
        assert!(tokio::time::Instant::now() < deadline, "no commit came");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(outgoing(&bob), "the commit is still stored");
    server.relay.cut();
    bob.restart().await;
    server.relay.restore();

    let id = bob.client.send_text("made it").check("send");
    wait_accepted(&bob, id).await;
    assert_eq!(
        lobby_epoch(&server).await,
        before + 1,
        "one commit, not two"
    );
    assert_eq!(leaves(&server, &bob).await, 1);
    assert!(!outgoing(&bob));
}

// spec: self-rejoin/a-device-returns-without-help
// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_killed_before_its_commit_went_out_is_back_after_the_restart() {
    let server = TestServer::start().await;
    let (admin, mut bob, carol) = bob_paused(&server).await;
    go_offline(&server, &admin).await;
    go_offline(&server, &carol).await;
    let before = lobby_epoch(&server).await;

    server.relay.delay(Duration::from_millis(400));
    bob.client.start().await.check("start bob");
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while !outgoing(&bob) {
        assert!(tokio::time::Instant::now() < deadline, "no commit stored");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    server.relay.cut();
    bob.client.stop();
    server.relay.delay(Duration::ZERO);
    server.wait_offline_recorded(&bob.device_id()).await;
    assert_eq!(lobby_epoch(&server).await, before, "it went out");
    server.relay.restore();
    bob.restart().await;

    let id = bob.client.send_text("made it").check("send");
    wait_accepted(&bob, id).await;
    assert_eq!(lobby_epoch(&server).await, before + 1);
    assert_eq!(leaves(&server, &bob).await, 1);
    assert!(!outgoing(&bob));
}

// spec: self-rejoin/a-device-returns-without-help
// spec: device-pause/a-paused-device-stays-a-member
#[tokio::test(flavor = "multi_thread")]
async fn bob_returns_to_a_group_the_channels_and_a_running_game() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    let trip = admin
        .client
        .create_named_group(Some("Trip"), &[user("bob"), user("carol")])
        .await
        .check("create Trip");
    let (bob_trip, carol_trip) = (
        group_chat(&bob, "Trip").await,
        group_chat(&carol, "Trip").await,
    );
    let music = admin
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    let channel = |c: &client::Client| {
        let channels = c.channels().ok()?;
        channels.into_iter().find(|ch| ch.name == "music")
    };
    bob.wait_until("the channel", |c| channel(c).is_some())
        .await;
    let game = admin
        .client
        .start_game(trip, 2, 2, &[user("bob")], 0, 0)
        .check("start a game");
    let active = |c: &client::Client, chat| {
        c.game_state(chat, game)
            .ok()
            .flatten()
            .is_some_and(|view| view.active && view.outcome.is_none())
    };
    bob.wait_until("the game", |c| {
        c.game_state(bob_trip, game).ok().flatten().is_some()
    })
    .await;
    bob.client.join_game(bob_trip, game).check("join");
    for (device, chat) in [(&admin, trip), (&bob, bob_trip), (&carol, carol_trip)] {
        device
            .wait_until("a running game", |c| active(c, chat))
            .await;
    }
    assert_eq!(leaves(&server, &bob).await, 4);

    go_offline(&server, &bob).await;
    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 4).await;
    admin.clock.advance(AWAY);
    let dora = device::member_of_group(&admin, "dora").await;
    admin
        .client
        .add_to_group(trip, &user("dora"))
        .await
        .check("add dora");
    group_chat(&dora, "Trip").await;
    assert!(active(&admin.client, trip), "the pause ended the game");
    for device in [&admin, &carol, &dora] {
        go_offline(&server, device).await;
    }

    start(&mut bob).await;
    let shown = bob
        .wait_event("who joined Trip", |e| {
            matches!(e, Event::PeopleJoined { .. })
        })
        .await;
    assert!(
        matches!(&shown, Event::PeopleJoined { chat, users }
            if *chat == bob_trip && *users == [user("dora")]),
        "{shown:?}"
    );
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while leaves(&server, &bob).await < 4 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "not back everywhere"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    start(&mut admin).await;
    start(&mut carol).await;
    let song = channel(&bob.client).check("the channel").id;
    for (chat, text) in [(bob_trip, "back in Trip"), (song, "back in music")] {
        let id = bob
            .client
            .send_message_in(chat, text, &[], None)
            .check("send");
        wait_accepted(&bob, id).await;
        wait_text(&admin, text).await;
    }
    let id = admin
        .client
        .send_message_in(music, "still my song", &[], None)
        .check("send");
    wait_accepted(&admin, id).await;
    bob.wait_until("the post", |c| {
        c.history_in(song, 50).is_ok_and(|h| h.len() == 2)
    })
    .await;
    bob.client.resign_game(bob_trip, game).check("resign");
    admin
        .wait_until("bob's move in the game", |c| {
            c.game_state(trip, game)
                .ok()
                .flatten()
                .is_some_and(|view| view.outcome.is_some())
        })
        .await;
    assert!(!prompted(&admin) && !prompted(&carol));
}

/// Whether `device` stores an own commit in flight.
fn outgoing(device: &Device) -> bool {
    let conn = rusqlite::Connection::open_with_flags(
        device.data_dir().join(DATABASE_FILE),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .check("open the database");
    conn.query_row("SELECT count(*) > 0 FROM outgoing_commit", [], |row| {
        row.get(0)
    })
    .check("query")
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_lost_commits_replaces_its_own_leaf() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, carol) = three(&server).await;
    go_offline(&server, &bob).await;
    let snapshot = bob.snapshot();
    start(&mut bob).await;
    // Dora's Add reaches Bob, who then loses it.
    let dora = device::member_of_group(&admin, "dora").await;
    let everyone = [member(&admin), member(&bob), member(&carol), member(&dora)];
    bob.wait_members(&everyone).await;
    says(&admin, "hello dora", &[&bob, &dora]).await;
    go_offline(&server, &bob).await;
    let mut restored = bob.restored(snapshot.path()).await;
    drop(bob);
    says(&admin, "bob?", &[&dora]).await;
    for device in [&admin, &carol, &dora] {
        go_offline(&server, device).await;
    }

    start(&mut restored).await;
    restored
        .wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    restored.wait_members(&everyone).await;
    assert_eq!(leaves(&server, &restored).await, 1);
    assert_eq!(asks(&restored), 0);
    start(&mut admin).await;
    admin.wait_members(&everyone).await;
    says(&restored, "sorry, here", &[&admin]).await;
    says(&admin, "good", &[&restored]).await;
}

// spec: device-pause/pause-needs-every-member-s-app
// spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities
#[tokio::test(flavor = "multi_thread")]
async fn an_old_app_keeps_pausing_off_until_it_updates() {
    let server = TestServer::start().await;
    let (mut admin, bob, mut carol) = three(&server).await;
    // Dora's KeyPackages are those of an app from before the change.
    let dora = invited_while_admin_away(&admin, "dora").await;
    go_offline(&server, &dora).await;
    old_install(&server, &dora).await;
    start(&mut admin).await;
    let everyone = [member(&admin), member(&bob), member(&carol), member(&dora)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    go_offline(&server, &bob).await;

    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    let before = lobby_epoch(&server).await;
    tokio::time::sleep(SETTLED).await;
    assert_eq!(lobby_epoch(&server).await, before, "nothing to pause");
    assert_eq!(leaves(&server, &bob).await, 1);

    // The updated app joins with its old leaf, and brings leaf and KeyPackages
    // up to date by itself.
    dora.client.start().await.check("start dora");
    let deadline = tokio::time::Instant::now() + device::WAIT;
    loop {
        let old = count(
            &server,
            "SELECT (SELECT count(*) FROM key_packages
                     WHERE device_id = ?1 AND pause_capable = 0)
                  + (SELECT count(*) FROM mls_members
                     WHERE device_id = ?1 AND pause_capable = 0)",
            dora.device_id(),
        )
        .await;
        if old == 0 {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "still old: {old}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    server.sweep().await;
    wait_paused(&server, &bob, 1).await;
    assert_eq!(leaves(&server, &bob).await, 0);
}

// spec: self-rejoin/return-setting
// spec: app-ui/return-setting-in-group-info
#[tokio::test(flavor = "multi_thread")]
async fn the_return_setting_names_who_must_update_and_only_an_admin_changes_it() {
    let server = TestServer::start().await;
    let (mut admin, bob, carol) = three(&server).await;
    let dm = admin.client.open_dm(&user("bob")).await.check("open");
    let setting = |device: &Device| {
        device
            .client
            .return_setting(ChatId::MAIN)
            .check("the setting")
            .check("the lobby has one")
    };
    let dora = invited_while_admin_away(&admin, "dora").await;
    go_offline(&server, &dora).await;
    old_install(&server, &dora).await;
    start(&mut admin).await;
    let everyone = [member(&admin), member(&bob), member(&carol), member(&dora)];
    for device in [&admin, &bob] {
        device.wait_members(&everyone).await;
    }
    assert_eq!(
        setting(&admin),
        ReturnSetting {
            auto_return: true,
            is_admin: true,
            needs_update: vec![user("dora")],
        }
    );
    let too_old = admin.client.set_auto_return(ChatId::MAIN, false).await;
    assert!(
        matches!(too_old, Err(ClientError::MemberAppTooOld)),
        "{too_old:?}"
    );
    assert_eq!(admin.client.return_setting(dm).check("a DM"), None);
    let in_dm = admin.client.set_auto_return(dm, false).await;
    assert!(matches!(in_dm, Err(ClientError::NoSuchChat)), "{in_dm:?}");

    dora.client.start().await.check("dora updates");
    admin
        .wait_until("nobody has to update", |c| {
            c.return_setting(ChatId::MAIN)
                .is_ok_and(|s| s.is_some_and(|s| s.needs_update.is_empty()))
        })
        .await;
    let by_bob = bob.client.set_auto_return(ChatId::MAIN, false).await;
    assert!(matches!(by_bob, Err(ClientError::NotAdmin)), "{by_bob:?}");
    admin
        .client
        .set_auto_return(ChatId::MAIN, false)
        .await
        .check("turn it off");
    bob.wait_until("bob sees it", |c| {
        c.return_setting(ChatId::MAIN)
            .is_ok_and(|s| s.is_some_and(|s| !s.auto_return && !s.is_admin))
    })
    .await;

    server.relay.cut();
    admin
        .wait_until("the link is gone", |c| !c.is_connected())
        .await;
    let offline = admin.client.set_auto_return(ChatId::MAIN, true).await;
    assert!(matches!(offline, Err(ClientError::Offline)), "{offline:?}");
    server.relay.restore();
    admin.wait_connected().await;
    says(&admin, "after", &[&bob]).await;
    assert!(!setting(&admin).auto_return, "nothing was left waiting");
}

// spec: self-rejoin/return-setting
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_answers_for_the_channels_group() {
    let server = TestServer::start().await;
    let (admin, bob, _carol) = three(&server).await;
    let music = admin
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    admin
        .client
        .set_auto_return(music, false)
        .await
        .check("turn it off");
    bob.wait_until("bob sees it", |c| {
        c.channels()
            .ok()
            .and_then(|channels| channels.into_iter().find(|ch| ch.name == "music"))
            .and_then(|channel| c.return_setting(channel.id).ok().flatten())
            .is_some_and(|setting| !setting.auto_return && !setting.is_admin)
    })
    .await;
    let lobby = admin
        .client
        .return_setting(ChatId::MAIN)
        .check("the setting");
    assert!(lobby.is_some_and(|setting| setting.auto_return));
}

// spec: device-pause/pause-needs-every-member-s-app
#[tokio::test(flavor = "multi_thread")]
async fn an_old_referee_keeps_pausing_off_in_its_game_group_only() {
    let referee_device = Device::new().await;
    let identity = referee::identity_public(&referee_device.keys);
    let (chat, game) = TestServer::start_game_pair(&identity).await;
    referee::register(&referee_device.client, &game, &referee::referee_user()).await;
    game.wait_connected(&referee_device.device_id()).await;
    go_offline(&game, &referee_device).await;
    old_install(&game, &referee_device).await;

    let (mut admin, bob, mut carol) = three(&chat).await;
    admin
        .wait_until("the referee offered", |c| {
            c.offered_referee().ok().flatten() == Some(referee::referee_user())
        })
        .await;
    admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start a game");
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while leaves(&chat, &bob).await < 2
        || count(
            &chat,
            "SELECT count(*) FROM federation_members WHERE device_id = ?1",
            referee_device.device_id(),
        )
        .await
            == 0
    {
        assert!(tokio::time::Instant::now() < deadline, "not in the group");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    go_offline(&chat, &bob).await;

    pass(&chat, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&chat, &bob, 1).await;
    tokio::time::sleep(SETTLED).await;
    wait_paused(&chat, &bob, 1).await;
    assert_eq!(leaves(&chat, &bob).await, 1);
    wait_paused(&chat, &referee_device, 0).await;
}

/// Makes the stopped `device` one whose app is from before device-pause: its
/// KeyPackages at the server do not list `0xF0AA`, and its core has not noted
/// that it uploaded better ones.
async fn old_install(server: &TestServer, device: &Device) {
    let packages = {
        let as_member = mls_member(device);
        let package = || {
            as_member
                .old_key_package()
                .tls_serialize_detached()
                .check("KeyPackage")
        };
        rusqlite::Connection::open(device.data_dir().join(DATABASE_FILE))
            .check("open the database")
            .execute(
                "DELETE FROM core_flags WHERE name = 'pause_key_packages'",
                [],
            )
            .check("forget the upload");
        (package(), package())
    };
    let id = device.device_id();
    server
        .query(move |db| {
            db.execute("DELETE FROM key_packages WHERE device_id = ?1", [&id[..]])?;
            for (last_resort, bytes) in [(0, packages.0), (1, packages.1)] {
                db.execute(
                    "INSERT INTO key_packages (device_id, key_package, last_resort, uploaded_at,
                                               dm_capable, named_group_capable, channels_capable,
                                               admin_set_capable, pause_capable)
                     VALUES (?1, ?2, ?3, 0, 1, 1, 1, 1, 0)",
                    rusqlite::params![&id[..], bytes, last_resort],
                )?;
            }
            Ok(())
        })
        .await;
}

/// The store of the stopped `device`.
fn core_store(device: &Device) -> Store {
    Store::open(&device.data_dir().join(DATABASE_FILE), &device.keys).check("open the store")
}

/// The stopped `device` as OpenMLS sees it: its store, keys and certificate.
fn mls_member(device: &Device) -> MlsMember {
    let store = core_store(device);
    let account = store.account().check("account").check("registered");
    MlsMember::installed(
        device.user(),
        store,
        DeviceKeys::load_or_create(&device.keys).check("keys"),
        (account.certificate, account.certificate_signature),
    )
}

/// The lobby as the stopped `device` holds it.
fn lobby_of(member: &mut MlsMember) {
    let row = member.store.group().check("group").check("a lobby");
    member.group = mls_group::load(member.store.mls(), &row.group_id).check("load");
}

// spec: self-rejoin/who-may-rejoin
// spec: group-membership/orphaned-device-self-recovery
#[tokio::test(flavor = "multi_thread")]
async fn a_strangers_commit_is_refused_and_not_entered_by_the_back_door() {
    let server = TestServer::start().await;
    let (admin, bob, mut carol) = three(&server).await;
    // Registered, so its certificate verifies, but in no group.
    let mallory = invited_while_admin_away(&admin, "mallory").await;
    for device in [&bob, &carol, &mallory] {
        go_offline(&server, device).await;
    }
    let everyone = [member(&admin), member(&bob), member(&carol)];
    let epoch = carol.epoch();

    let (group_id, commit) = {
        let mut inside = mls_member(&bob);
        lobby_of(&mut inside);
        let info = inside
            .group()
            .export_group_info(
                inside.store.mls().crypto(),
                &inside.keys.mls_signer(),
                false,
            )
            .check("GroupInfo");
        let group_id = inside.group().group_id().as_slice().to_vec();
        let known = Known {
            group_id: &group_id,
            group: inside.group(),
            user: &mallory.user(),
        };
        let state = RejoinState::read(&wire(&info), &inside.tree(), &known).check("the state");
        let stranger = mls_member(&mallory);
        let staged = state
            .commit(
                &stranger.store.mls().staged(),
                &stranger.keys.mls_signer(),
                stranger.credential(),
            )
            .check("an external commit");
        (group_id, staged.commit)
    };
    let (to, from) = (carol.device_id(), mallory.device_id());
    server
        .query(move |db| {
            db.execute(
                "UPDATE sequence SET last_server_seq = last_server_seq + 1",
                [],
            )?;
            db.execute(
                "INSERT INTO envelopes (server_seq, msg_id, sender_device_id, kind, epoch,
                                        ciphertext, accepted_at, group_id)
                 SELECT (SELECT last_server_seq FROM sequence), randomblob(16), ?1, 2, epoch,
                        ?2, ?3, group_id
                 FROM mls_groups WHERE group_id = ?4",
                rusqlite::params![&from[..], commit, 1_794_268_800_000_i64, group_id],
            )?;
            db.execute(
                "INSERT INTO deliveries (device_id, server_seq, welcome)
                 SELECT ?1, last_server_seq, 0 FROM sequence",
                [&to[..]],
            )
        })
        .await;
    let before = accepted(&server).await;

    start_and_ask(&mut carol).await;
    let refused = carol
        .events()
        .iter()
        .any(|e| matches!(e, Event::CommitRefused { .. }));
    assert!(refused, "{:?}", carol.events());
    assert_eq!(carol.epoch(), epoch);
    carol.wait_members(&everyone).await;
    // Nothing entered the state that holds the stranger, after a restart either.
    assert_eq!(accepted(&server).await, before);
    carol.restart().await;
    carol.wait_connected().await;
    tokio::time::sleep(SETTLED).await;
    assert_eq!(accepted(&server).await, before);
    assert_eq!(carol.epoch(), epoch);
}

/// How many envelopes the server ever took.
async fn accepted(server: &TestServer) -> i64 {
    server
        .query(|db| db.query_row("SELECT last_server_seq FROM sequence", [], |r| r.get(0)))
        .await
}

/// Serves `info` as the lobby's current state.
async fn serve(server: &TestServer, info: Vec<u8>) {
    server
        .query(move |db| {
            db.execute(
                "UPDATE group_infos SET group_info = ?1
                 WHERE group_id = (SELECT group_id FROM mls_groups WHERE kind = 'system')",
                [info],
            )
        })
        .await;
}

async fn served(server: &TestServer) -> Vec<u8> {
    server
        .query(|db| {
            db.query_row(
                "SELECT group_info FROM group_infos
                 WHERE group_id = (SELECT group_id FROM mls_groups WHERE kind = 'system')",
                [],
                |row| row.get(0),
            )
        })
        .await
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
// spec: self-rejoin/a-waiting-return-never-blocks-the-user
#[tokio::test(flavor = "multi_thread")]
async fn a_state_that_does_not_verify_is_refused_and_help_is_asked_for() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    go_offline(&server, &bob).await;
    let old = served(&server).await;
    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 1).await;
    // Bob reads the pause, and no more: he knows a newer epoch than `old`'s.
    go_offline(&server, &admin).await;
    go_offline(&server, &carol).await;
    let honest = served(&server).await;
    let foreign = {
        let mut inside = mls_member(&carol);
        lobby_of(&mut inside);
        let stranger = User::new("mallory").device();
        let info = inside
            .group()
            .export_group_info(
                inside.store.mls().crypto(),
                &stranger.keys.mls_signer(),
                false,
            )
            .check("GroupInfo");
        wire(&info)
    };
    let before = (lobby_epoch(&server).await, accepted(&server).await);
    let carols_key = identity_key(&server, "carol").await;

    for (what, info, key) in [
        ("an older epoch", old, None),
        ("a foreign signer", foreign, None),
        (
            "a leaf another identity key signed",
            honest.clone(),
            Some(User::new("carol").public()),
        ),
    ] {
        serve(&server, info).await;
        if let Some(key) = key {
            pin(&bob, "carol", &key);
            set_identity_key(&server, "carol", key).await;
        }
        start_and_ask(&mut bob).await;
        let now = (lobby_epoch(&server).await, accepted(&server).await);
        assert_eq!(now, before, "{what}: a commit was sent");
        assert!(!outgoing(&bob), "{what}");
        go_offline(&server, &bob).await;
    }

    // An honest state again, on the next connect.
    pin(&bob, "carol", &carols_key);
    set_identity_key(&server, "carol", carols_key).await;
    serve(&server, honest).await;
    start(&mut bob).await;
    says(&bob, "at last", &[]).await;
    assert_eq!(leaves(&server, &bob).await, 1);
}

async fn identity_key(server: &TestServer, name: &'static str) -> Vec<u8> {
    server
        .query(move |db| {
            db.query_row(
                "SELECT identity_public_key FROM users WHERE username = ?1",
                [name],
                |row| row.get(0),
            )
        })
        .await
}

async fn set_identity_key(server: &TestServer, name: &'static str, key: Vec<u8>) {
    server
        .query(move |db| {
            db.execute(
                "UPDATE users SET identity_public_key = ?1 WHERE username = ?2",
                rusqlite::params![key, name],
            )
        })
        .await;
}

fn pin(device: &Device, name: &str, key: &[u8]) {
    core_store(device)
        .repin_identity_key(&user(name).to_string(), key, start_time())
        .check("pin");
}

// spec: self-rejoin/return-limit
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_away_for_seven_months_waits_for_a_person() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = bob_paused(&server).await;
    // The others are seen every few weeks, so only Bob stays away.
    months_pass(&server, 7, &mut [&mut admin, &mut carol]).await;
    wait_needs_approval(&server, &bob, 1).await;
    let held = bob.client.send_text("remember me?").check("type offline");
    start_and_ask(&mut bob).await;
    assert_eq!(leaves(&server, &bob).await, 0);
    let message = bob.client.message(held).check("message").check("some");
    assert!(message.accepted_at.is_none());
    says(&admin, "who is that", &[&carol]).await;
}

// spec: self-rejoin/a-device-returns-without-help
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_never_gets_its_pause_returns_all_the_same() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = bob_paused(&server).await;
    // The server drops the commit that paused Bob after `commit_log_ttl`.
    months_pass(&server, 4, &mut [&mut admin, &mut carol]).await;
    start(&mut bob).await;
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    says(&bob, "what a summer", &[&admin, &carol]).await;
}

// spec: device-pause/paused-list-in-the-group-context
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_person_leaves_no_way_back_for_a_paused_phone() {
    let server = TestServer::start().await;
    let (admin, bob, carol) = bob_paused(&server).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    wait_paused(&server, &bob, 0).await;
    let left = [member(&admin), member(&carol)];
    for device in [&admin, &carol] {
        device.wait_members(&left).await;
    }
    says(&admin, "just the two of us", &[&carol]).await;
    let listed = {
        go_offline(&server, &carol).await;
        let mut inside = mls_member(&carol);
        lobby_of(&mut inside);
        inside.paused()
    };
    assert!(listed.is_empty());
}

// spec: self-rejoin/who-may-rejoin
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_evicted_while_paused_tries_and_stays_out() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    let trip = admin
        .client
        .create_named_group(Some("Trip"), &[user("bob"), user("carol")])
        .await
        .check("create Trip");
    let bob_trip = group_chat(&bob, "Trip").await;
    group_chat(&carol, "Trip").await;
    go_offline(&server, &bob).await;
    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 2).await;
    admin
        .client
        .remove_from_group(trip, &user("bob"))
        .await
        .check("evict bob");
    wait_paused(&server, &bob, 1).await;

    let held = bob
        .client
        .send_message_in(bob_trip, "let me in", &[], None)
        .check("type offline");
    start_and_ask(&mut bob).await;
    says(&bob, "back in the lobby", &[&admin, &carol]).await;
    tokio::time::sleep(SETTLED).await;
    assert_eq!(leaves(&server, &bob).await, 1, "only the lobby");
    let message = bob.client.message(held).check("message").check("some");
    assert!(message.accepted_at.is_none());
    for device in [&admin, &carol] {
        assert!(!has_text(device, "let me in"));
        assert!(!prompted(device), "somebody was asked");
    }
    let listed = admin.client.group_members(trip).check("members");
    assert!(listed.iter().all(|m| m.user != user("bob")));
}

// spec: client-runtime/send-status
#[tokio::test(flavor = "multi_thread")]
async fn a_message_typed_while_paused_is_shown_as_waiting() {
    let server = TestServer::start().await;
    let (admin, mut bob, carol) = bob_paused(&server).await;
    go_offline(&server, &admin).await;
    go_offline(&server, &carol).await;
    // No state to return with: Bob waits.
    server
        .query(|db| db.execute("DELETE FROM group_infos", []))
        .await;
    start_and_ask(&mut bob).await;
    let held = bob.client.send_text("hello?").check("send");
    bob.wait_event(
        "the message waits",
        |e| matches!(e, Event::SendStatus { id, status: SendStatus::OutOfSync } if *id == held),
    )
    .await;
    assert_eq!(leaves(&server, &bob).await, 0);
}
