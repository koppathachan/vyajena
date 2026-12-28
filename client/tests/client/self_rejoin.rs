//! device-pause and self-rejoin on the device, end to end against the real
//! server: members pause a quiet phone, and it comes back with nobody's help.
//! A dishonest server is the real one with rows of its database changed. The
//! rules alone are tested in `pause_commits.rs`, the step in
//! `engine_rejoin.rs`.

use std::time::Duration;

use crate::support::device::{self, Device, invited_while_admin_away, member, user};
use crate::support::members::{Member as MlsMember, User, wire};
use crate::support::server::{ADMIN, TestServer};
use crate::support::{Check, start_time};
use client::identity::DeviceKeys;
use client::mls::group as mls_group;
use client::mls::rejoin::{Known, RejoinState};
use client::store::Store;
use client::{
    ChatId, ChatKind, ConnectionState, DATABASE_FILE, Event, MessageBody, MessageId, SendStatus,
};
use openmls::prelude::tls_codec::Serialize as _;
use openmls_traits::OpenMlsProvider as _;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Past `inactivity_timeout`.
const AWAY: Duration = Duration::from_secs(31 * 24 * 60 * 60);
/// Long enough for every member asked to have tried its upkeep.
const SETTLED: Duration = Duration::from_secs(5);

async fn go_offline(server: &TestServer, device: &Device) {
    device.client.stop();
    server.wait_offline_recorded(&device.device_id()).await;
}

async fn start(device: &mut Device) {
    device.client.start().await.check("start");
    device.wait_connected().await;
}

/// Moves the server's clock, waits until `online` reconnected (see
/// `inactivity.rs`), and sweeps.
async fn pass(server: &TestServer, by: Duration, online: &mut [&mut Device]) {
    server.clock.advance(by);
    server.relay.cut();
    server.relay.restore();
    for device in online.iter_mut() {
        device
            .wait_event("the stream to be closed", |e| {
                matches!(e, Event::Connection(ConnectionState::Connecting))
            })
            .await;
        device.wait_connected().await;
        server.wait_connected(&device.device_id()).await;
    }
    server.sweep().await;
}

async fn count(server: &TestServer, sql: &'static str, id: [u8; 16]) -> i64 {
    server
        .query(move |db| db.query_row(sql, [id.as_slice()], |row| row.get(0)))
        .await
}

/// Waits until the server lists `device` as paused in exactly `groups` groups.
async fn wait_paused(server: &TestServer, device: &Device, groups: i64) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    let id = device.device_id();
    loop {
        let paused = count(
            server,
            "SELECT count(*) FROM paused_devices WHERE device_id = ?1",
            id,
        )
        .await;
        if paused == groups {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "paused in {paused} groups, not {groups}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn leaves(server: &TestServer, device: &Device) -> i64 {
    count(
        server,
        "SELECT count(*) FROM mls_members WHERE device_id = ?1",
        device.device_id(),
    )
    .await
}

async fn lobby_epoch(server: &TestServer) -> i64 {
    server
        .query(|db| {
            db.query_row(
                "SELECT epoch FROM mls_groups WHERE kind = 'system'",
                [],
                |r| r.get(0),
            )
        })
        .await
}

fn has_text(device: &Device, text: &str) -> bool {
    let wanted = MessageBody::Text(text.to_owned());
    device.client.chats().is_ok_and(|chats| {
        chats.iter().any(|chat| {
            device
                .client
                .history_in(chat.id, 500)
                .is_ok_and(|h| h.iter().any(|m| m.body == wanted))
        })
    })
}

async fn wait_text(device: &Device, text: &str) {
    device
        .wait_until(&format!("the message {text:?}"), |_| has_text(device, text))
        .await;
}

async fn wait_accepted(device: &Device, id: MessageId) {
    device
        .wait_until("the message accepted", |c| {
            c.message(id)
                .ok()
                .flatten()
                .is_some_and(|m| m.accepted_at.is_some())
        })
        .await;
}

/// `device` says `text` in the lobby, the server takes it and `others` read it.
async fn says(device: &Device, text: &str, others: &[&Device]) {
    let id = device.client.send_text(text).check("send");
    wait_accepted(device, id).await;
    for other in others {
        wait_text(other, text).await;
    }
}

/// How often `device` asked to be added: a new one does so once.
fn asks(device: &Device) -> usize {
    device
        .events()
        .iter()
        .filter(|e| matches!(e, Event::ReaddRequested { .. }))
        .count()
}

/// Starts `device` and waits until it asked to be added back.
async fn start_and_ask(device: &mut Device) {
    let before = asks(device);
    start(device).await;
    device
        .wait_until("asked to be added back", |_| asks(device) > before)
        .await;
}

fn dm_with(device: &Device, peer: &str) -> Option<ChatId> {
    let wanted = user(peer);
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| {
            matches!(&c.kind, ChatKind::Dm { peer, waiting: false, closed: false }
                if *peer == wanted)
        })
        .map(|chat| chat.id)
}

/// The admin and Bob, plus Carol, in the lobby.
async fn three(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let carol = device::member_of_group(&admin, "carol").await;
    let everyone = [member(&admin), member(&bob), member(&carol)];
    for device in [&admin, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    (admin, bob, carol)
}

/// [`three`], Bob's phone then paused in the lobby while the others were online.
async fn bob_paused(server: &TestServer) -> (Device, Device, Device) {
    let (mut admin, bob, mut carol) = three(server).await;
    go_offline(server, &bob).await;
    pass(server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(server, &bob, 1).await;
    (admin, bob, carol)
}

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
        let prompted = device
            .events()
            .iter()
            .any(|e| matches!(e, Event::ReaddPrompt { .. }));
        assert!(!prompted, "somebody was asked");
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
#[tokio::test(flavor = "multi_thread")]
async fn a_strangers_external_commit_from_a_dishonest_server_is_refused() {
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
    // Nothing entered the state that holds the stranger.
    assert_eq!(accepted(&server).await, before);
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
    for _ in 0..7 {
        pass(&server, 27 * DAY, &mut [&mut admin, &mut carol]).await;
    }
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while count(
        &server,
        "SELECT count(*) FROM paused_devices WHERE device_id = ?1 AND needs_approval = 1",
        bob.device_id(),
    )
    .await
        == 0
    {
        assert!(tokio::time::Instant::now() < deadline, "never marked");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let held = bob.client.send_text("remember me?").check("type offline");
    start_and_ask(&mut bob).await;
    assert_eq!(leaves(&server, &bob).await, 0);
    let message = bob.client.message(held).check("message").check("some");
    assert!(message.accepted_at.is_none());
    says(&admin, "who is that", &[&carol]).await;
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
