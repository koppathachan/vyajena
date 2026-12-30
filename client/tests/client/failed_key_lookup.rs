//! key-directory: A failed key lookup decides nothing; group-membership: An
//! unfinished join keeps the invite. End to end against the real server: a
//! `Keys.GetIdentityKeys` that fails while a device reads a commit or a Welcome
//! leaves the entry queued until a lookup is answered, and a core that dies
//! between opening a Welcome and joining can still join from it.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, WAIT, member, user};
use crate::support::mls;
use crate::support::server::{ADMIN, TestServer};
use client::identity::{Invite, Owner};
use client::keystore::MemoryKeyStore;
use client::mls::welcome::{OpenError, OpenedWelcome, refuse_held};
use client::{ChatKind, Client, Event, Member, VerifiedState};
use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{MlsMessageBodyIn, MlsMessageIn};
use prost::Message as _;
use server::pb;
use tokio::time::Instant;

/// More tries than the core allows an entry it cannot apply before it gives up.
const TRIES: usize = client::engine::step::MAX_COMMIT_APPLY_FAILURES as usize + 2;

/// The least time [`TRIES`] tries take when each wait doubles from 250 ms.
const LEAST_TIME: Duration = Duration::from_millis(250 + 500 + 1000 + 2000);

/// What the server's identity lookup of one user does from now on.
#[derive(Clone, Copy)]
enum Lookup {
    /// Fails with an internal error.
    Fails,
    /// Does not come back.
    Hangs,
    /// Finds no such user.
    FindsNobody,
}

/// Makes the server's reads of `username`'s identity key fail or hang, with a
/// view in front of the `users` table.
async fn break_lookup(server: &TestServer, username: &'static str, how: Lookup) {
    let hidden = match how {
        Lookup::FindsNobody => username,
        Lookup::Fails | Lookup::Hangs => "",
    };
    let value = match how {
        Lookup::FindsNobody => "NULL",
        Lookup::Fails => "'not a key'",
        Lookup::Hangs => {
            "(WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n)
              SELECT max(i) FROM n)"
        }
    };
    server
        .query(move |db| {
            let columns: Vec<String> = db
                .prepare("SELECT name FROM pragma_table_info('users')")?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<_, _>>()?;
            let columns: Vec<String> = columns
                .into_iter()
                .map(|name| match name.as_str() {
                    "identity_public_key" => format!(
                        "CASE WHEN username = '{username}' THEN {value} ELSE {name} END AS {name}"
                    ),
                    _ => name,
                })
                .collect();
            db.execute_batch(&format!(
                "CREATE TEMP VIEW users AS SELECT {} FROM main.users WHERE username != '{hidden}'",
                columns.join(", ")
            ))
        })
        .await;
}

async fn mend_lookup(server: &TestServer) {
    server
        .query(|db| db.execute_batch("DROP VIEW temp.users"))
        .await;
}

/// The control entries (commits and Welcomes) the server still holds for
/// `device`.
async fn queued(server: &TestServer, device: [u8; 16]) -> i64 {
    server
        .query(move |db| {
            db.query_row(
                "SELECT count(*) FROM deliveries d JOIN envelopes e ON e.server_seq = d.server_seq
                 WHERE d.device_id = ?1 AND (d.welcome = 1 OR e.kind != 1)",
                [device.as_slice()],
                |row| row.get(0),
            )
        })
        .await
}

async fn wait_queued(server: &TestServer, device: [u8; 16]) {
    let deadline = Instant::now() + WAIT;
    while queued(server, device).await == 0 {
        assert!(Instant::now() < deadline, "nothing was queued");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Waits until the Welcome of the one group of `kind` is queued for `device`.
/// Any queued entry is not enough: a device that stops right after it joined the
/// lobby may not have acknowledged that Welcome yet.
async fn wait_invited(server: &TestServer, device: [u8; 16], kind: &'static str) {
    let deadline = Instant::now() + WAIT;
    while !server
        .query(move |db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM deliveries d
                 JOIN envelopes e ON e.server_seq = d.server_seq
                 JOIN mls_groups g ON g.group_id = e.group_id
                 WHERE d.device_id = ?1 AND d.welcome = 1 AND g.kind = ?2)",
                rusqlite::params![device.as_slice(), kind],
                |row| row.get::<_, bool>(0),
            )
        })
        .await
    {
        assert!(Instant::now() < deadline, "no {kind} invite was queued");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn refused(device: &Device) -> bool {
    device
        .events()
        .iter()
        .any(|e| matches!(e, Event::CommitRefused { .. }))
}

/// Starts `device`, the only one online, while the lookup of `broken` fails: it
/// keeps trying, ever more slowly, and gives nothing up. Then the lookup works.
async fn start_through_an_outage(server: &TestServer, device: &Device, broken: &'static str) {
    wait_queued(server, device.device_id()).await;
    break_lookup(server, broken, Lookup::Fails).await;
    start_and_keep_trying(server, device).await;
    mend_lookup(server).await;
}

/// Starts `device`, the only one online, while a lookup it needs fails.
async fn start_and_keep_trying(server: &TestServer, device: &Device) {
    let id = device.device_id();
    let (from, before) = (Instant::now(), server.relay.accepted());
    device.client.start().await.check("start");
    while server.relay.accepted() < before + TRIES + 1 {
        assert!(!refused(device), "refused: {:?}", device.events());
        assert!(
            queued(server, id).await > 0,
            "the entry was acknowledged without its lookup"
        );
        assert!(from.elapsed() < WAIT, "the device stopped trying");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        from.elapsed() >= LEAST_TIME,
        "{TRIES} tries in {:?}",
        from.elapsed()
    );
}

/// Starts `device`, the only one online, and drops its core while the lookup of
/// `looked_up` is on its way; then starts it again.
async fn crash_in_a_lookup(server: &TestServer, device: &mut Device, looked_up: &'static str) {
    wait_queued(server, device.device_id()).await;
    let interrupt = server.query(|db| Ok(db.get_interrupt_handle())).await;
    break_lookup(server, looked_up, Lookup::Hangs).await;
    device.client.start().await.check("start");
    let deadline = Instant::now() + WAIT;
    // The database answers nothing else while it works on the lookup.
    while tokio::time::timeout(Duration::from_secs(2), server.query(|_| Ok(())))
        .await
        .is_ok()
    {
        assert!(Instant::now() < deadline, "no lookup was made");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    device.client.stop();
    interrupt.interrupt();
    mend_lookup(server).await;
    device.restart().await;
}

/// Forgets every identity key the stopped `device` has pinned.
fn forget_pins(device: &Device) {
    rusqlite::Connection::open(device.data_dir().join(client::DATABASE_FILE))
        .check("open database")
        .execute("DELETE FROM identity_keys", [])
        .check("forget the pinned keys");
}

/// Bob, let in after the admin compared his safety number: his commit carries no
/// proof with his key, so everybody else has to look it up.
async fn bob_by_his_number(admin: &Device) -> Device {
    let invite = admin.client.create_invite("bob").await.check("invite");
    let without_secret = Invite {
        secret: None,
        owner: None,
        ..Invite::decode(&invite.payload).check("invite")
    };
    let mut bob = device::joined_with(&without_secret.encode()).await;
    admin
        .wait_until("bob waits", |c| {
            c.waiting_people()
                .is_ok_and(|people| people.iter().any(|person| person.user == user("bob")))
        })
        .await;
    admin
        .client
        .begin_comparison(&user("bob"))
        .await
        .check("begin");
    let same = admin
        .client
        .confirm_scanned(&user("bob"), &device::own_number(&bob))
        .await
        .check("scan");
    assert!(same);
    bob.wait_event("bob joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    bob
}

/// Bob's stopped phone with the Welcome of the lobby queued, nobody else online.
/// It knows the admin's key from its invite, and has to look Alice's up.
async fn invited_to_the_lobby(server: &TestServer) -> ([Member; 3], Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    let bob = device::invited_while_admin_away(&admin, "bob").await;
    bob.client.stop();
    server.wait_disconnected(&bob.device_id()).await;
    admin.client.start().await.check("start admin");
    let everyone = [member(&admin), member(&alice), member(&bob)];
    admin.wait_members(&everyone).await;
    admin.client.stop();
    server.wait_disconnected(&admin.device_id()).await;
    (everyone, bob)
}

/// Bob, a member of the lobby, stopped with no key pinned.
async fn bob_away(server: &TestServer) -> (Device, Device) {
    let admin = device::admin_with_group(server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    bob.wait_members(&[member(&admin), member(&bob)]).await;
    bob.client.stop();
    server.wait_disconnected(&bob.device_id()).await;
    forget_pins(&bob);
    (admin, bob)
}

/// Bob's stopped phone with the Welcome of a named group queued.
async fn invited_to_a_named_group(server: &TestServer) -> (Device, Device) {
    let (admin, bob) = bob_away(server).await;
    admin
        .client
        .create_named_group(Some("Weekend"), &[user("bob")])
        .await
        .check("create the group");
    wait_invited(server, bob.device_id(), "named").await;
    admin.client.stop();
    server.wait_disconnected(&admin.device_id()).await;
    (admin, bob)
}

/// Bob's stopped phone with the Welcome of a DM queued.
async fn invited_to_a_dm(server: &TestServer) -> (Device, Device) {
    let (admin, bob) = bob_away(server).await;
    admin.client.open_dm(&user("bob")).await.check("open a DM");
    wait_invited(server, bob.device_id(), "dm").await;
    admin.client.stop();
    server.wait_disconnected(&admin.device_id()).await;
    (admin, bob)
}

fn in_named_group(client: &Client) -> bool {
    client.chats().is_ok_and(|chats| {
        chats
            .iter()
            .any(|chat| matches!(chat.kind, ChatKind::Group { .. }))
    })
}

fn in_dm(client: &Client) -> bool {
    client.chats().is_ok_and(|chats| {
        chats
            .iter()
            .any(|chat| matches!(&chat.kind, ChatKind::Dm { peer, .. } if *peer == user(ADMIN)))
    })
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
// spec: client-runtime/no-commit-is-skipped
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    let bob = bob_by_his_number(&admin).await;
    admin.client.stop();
    bob.client.stop();
    server.wait_disconnected(&admin.device_id()).await;
    server.wait_disconnected(&bob.device_id()).await;

    start_through_an_outage(&server, &alice, "bob").await;

    alice
        .wait_members(&[member(&admin), member(&alice), member(&bob)])
        .await;
    // The group goes on for her.
    admin.client.start().await.check("start admin");
    admin.client.send_text("hello").check("send");
    alice
        .wait_event("the next message", |e| matches!(e, Event::Message(_)))
        .await;
    assert!(!refused(&alice));
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_with_a_changed_key_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let old_bob = device::member_of_group(&admin, "bob").await;
    alice
        .wait_members(&[member(&admin), member(&alice), member(&old_bob)])
        .await;
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    drop(old_bob);
    let bob = bob_by_his_number(&admin).await;
    admin.client.stop();
    bob.client.stop();
    server.wait_disconnected(&admin.device_id()).await;
    server.wait_disconnected(&bob.device_id()).await;

    start_through_an_outage(&server, &alice, "bob").await;

    alice
        .wait_event(
            "the key-changed warning",
            |e| matches!(e, Event::IdentityKeyChanged { user: u } if *u == user("bob")),
        )
        .await;
    alice
        .wait_members(&[member(&admin), member(&alice), member(&bob)])
        .await;
    assert!(!refused(&alice));
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_invite_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let (everyone, bob) = invited_to_the_lobby(&server).await;
    start_through_an_outage(&server, &bob, "alice").await;
    bob.wait_members(&everyone).await;
    assert!(!refused(&bob));
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_named_group_invite_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let (_admin, bob) = invited_to_a_named_group(&server).await;
    start_through_an_outage(&server, &bob, ADMIN).await;
    bob.wait_until("the named group", in_named_group).await;
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_dm_invite_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let (_admin, bob) = invited_to_a_dm(&server).await;
    start_through_an_outage(&server, &bob, ADMIN).await;
    bob.wait_until("the DM", in_dm).await;
}

// spec: key-directory/a-failed-key-lookup-decides-nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_is_refused_when_the_server_knows_no_key() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    let _bob = bob_by_his_number(&admin).await;
    break_lookup(&server, "bob", Lookup::FindsNobody).await;
    alice.client.start().await.check("start alice");
    alice
        .wait_event("the refusal", |e| matches!(e, Event::CommitRefused { .. }))
        .await;
}

/// Waits until `device` joined; its Welcome must not have been given up.
async fn joins(server: &TestServer, device: &Device, joined: impl Fn(&Client) -> bool) {
    let deadline = Instant::now() + WAIT;
    while !joined(&device.client) {
        assert!(!refused(device), "refused: {:?}", device.events());
        assert!(
            queued(server, device.device_id()).await > 0 || joined(&device.client),
            "the Welcome was acknowledged without a join"
        );
        assert!(Instant::now() < deadline, "timed out waiting for the join");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// spec: group-membership/an-unfinished-join-keeps-the-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_invite_outlives_a_crash_before_the_join() {
    let server = TestServer::start().await;
    let (everyone, mut bob) = invited_to_the_lobby(&server).await;
    crash_in_a_lookup(&server, &mut bob, "alice").await;
    joins(&server, &bob, |c| c.epoch().is_ok_and(|e| e.is_some())).await;
    bob.wait_members(&everyone).await;
}

// spec: group-membership/an-unfinished-join-keeps-the-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_named_group_invite_outlives_a_crash_before_the_join() {
    let server = TestServer::start().await;
    let (_admin, mut bob) = invited_to_a_named_group(&server).await;
    crash_in_a_lookup(&server, &mut bob, ADMIN).await;
    joins(&server, &bob, in_named_group).await;
}

// spec: group-membership/an-unfinished-join-keeps-the-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_dm_invite_outlives_a_crash_before_the_join() {
    let server = TestServer::start().await;
    let (_admin, mut bob) = invited_to_a_dm(&server).await;
    crash_in_a_lookup(&server, &mut bob, ADMIN).await;
    joins(&server, &bob, in_dm).await;
}

// spec: group-membership/an-unfinished-join-keeps-the-invite
#[test]
fn a_one_time_key_package_goes_with_the_join_or_the_refusal() {
    let (alice_dir, bob_dir) = (crate::support::temp_dir(), crate::support::temp_dir());
    let alice = crate::support::open_store(alice_dir.path(), &MemoryKeyStore::new());
    let bob = crate::support::open_store(bob_dir.path(), &MemoryKeyStore::new());
    let (alice_signer, bob_signer) = (mls::signer(), mls::signer());
    let invite = || {
        let key_package = mls::key_package(&bob, "bob", &bob_signer);
        mls::create_and_add(&alice, &alice_signer, key_package).1
    };
    let open = |welcome: &[u8]| {
        let message = MlsMessageIn::tls_deserialize_exact(welcome).check("Welcome bytes");
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            panic!("not a Welcome");
        };
        OpenedWelcome::open(&bob, welcome)
    };

    let joined = invite();
    drop(open(&joined).check("open"));
    let opened = open(&joined).check("open it again");
    opened.join(bob.mls()).check("join");
    assert!(matches!(open(&joined), Err(OpenError::Unusable(_))));

    let refused = invite();
    let opened = open(&refused).check("open");
    opened.use_up(bob.mls()).check("use up");
    assert!(matches!(open(&refused), Err(OpenError::Unusable(_))));
}

/// Bob's stopped phone, registered with `payload` while the admin is away, and
/// stopped before anybody lets it in.
async fn registered_and_stopped(server: &TestServer, payload: &[u8]) -> Device {
    let bob = device::joined_with(payload).await;
    bob.client.stop();
    server.wait_disconnected(&bob.device_id()).await;
    bob
}

// A lobby whose admin has another key than the invite says, while the phone cannot
// ask for that key: neither followed nor given up.
//
// spec: key-directory/a-failed-key-lookup-decides-nothing
// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_with_another_admin_key_waits_for_a_lookup_that_fails() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    let other_key = Invite {
        owner: Some(Owner {
            user: user(ADMIN),
            identity_key: SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes(),
        }),
        ..Invite::decode(&invite.payload).check("invite")
    };
    admin.client.stop();
    let mut bob = registered_and_stopped(&server, &other_key.encode()).await;
    admin.client.start().await.check("start admin");
    admin.wait_members(&[member(&admin), member(&bob)]).await;
    admin.client.stop();
    server.wait_disconnected(&admin.device_id()).await;

    start_through_an_outage(&server, &bob, ADMIN).await;

    bob.wait_event(
        "bob holds the lobby",
        |e| matches!(e, Event::LobbyHeld { user: who } if *who == user(ADMIN)),
    )
    .await;
    assert!(
        !bob.events()
            .iter()
            .any(|e| matches!(e, Event::FalseLobby | Event::JoinedGroup))
    );
    assert_eq!(bob.epoch(), None);
}

// Alice lets Bob in while the admin is away, and Bob's phone cannot fetch the badge
// that says who Alice is.
//
// spec: key-directory/a-failed-key-lookup-decides-nothing
// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_welcome_by_a_member_waits_for_a_badge_that_cannot_be_fetched() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin
        .wait_until("alice gets her badge", |c| {
            c.verified_state(&user("alice")).ok() == Some(VerifiedState::Invite)
        })
        .await;
    admin
        .client
        .set_inviters(&[admin.user()])
        .await
        .check("inviters");
    alice
        .wait_until("alice knows the inviters", |c| {
            c.inviters().ok().flatten().is_some()
        })
        .await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    admin.client.stop();
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    let bob = registered_and_stopped(&server, &invite.payload).await;
    alice.client.start().await.check("start alice");
    let everyone = [member(&admin), member(&alice), member(&bob)];
    alice.wait_members(&everyone).await;
    alice.client.stop();
    server.wait_disconnected(&alice.device_id()).await;
    wait_queued(&server, bob.device_id()).await;

    server
        .query(|db| {
            db.execute_batch(
                "CREATE TEMP VIEW attestations AS
                 SELECT subject_username, signer_username, subject_identity_key, kind, method,
                        issued_at, 'not a signature' AS signature
                 FROM main.attestations",
            )
        })
        .await;
    start_and_keep_trying(&server, &bob).await;
    assert!(!bob.events().iter().any(|e| matches!(e, Event::FalseLobby)));
    server
        .query(|db| db.execute_batch("DROP VIEW temp.attestations"))
        .await;
    bob.wait_members(&everyone).await;
}

// spec: group-membership/an-unfinished-join-keeps-the-invite
// spec: admin-recovery/admin-re-key-forces-peer-re-trust
#[test]
fn a_held_lobby_uses_its_key_package_up_when_the_user_refuses_it() {
    let (alice_dir, bob_dir) = (crate::support::temp_dir(), crate::support::temp_dir());
    let alice = crate::support::open_store(alice_dir.path(), &MemoryKeyStore::new());
    let bob = crate::support::open_store(bob_dir.path(), &MemoryKeyStore::new());
    let (alice_signer, bob_signer) = (mls::signer(), mls::signer());
    let key_package = mls::key_package(&bob, "bob", &bob_signer);
    let ciphertext = mls::create_and_add(&alice, &alice_signer, key_package).1;
    let open = || {
        let message = MlsMessageIn::tls_deserialize_exact(&ciphertext).check("Welcome bytes");
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            panic!("not a Welcome");
        };
        OpenedWelcome::open(&bob, welcome)
    };
    let envelope = pb::Envelope {
        group_id: b"lobby".to_vec(),
        ciphertext: ciphertext.clone(),
        ..Default::default()
    };
    bob.hold_lobby(
        b"lobby",
        "akira@chat",
        b"key",
        true,
        1,
        &envelope.encode_to_vec(),
    )
    .check("hold");
    assert!(open().is_ok(), "a held lobby can still be joined");
    assert!(refuse_held(&bob, "akira@chat").check("refuse"));
    assert!(matches!(open(), Err(OpenError::Unusable(_))));
}
