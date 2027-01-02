//! invite-proof end to end against the real server: who gets into the lobby,
//! whom a newcomer follows, and what a dishonest host gets out of its database.
//!
//! Cast: the owner Akira, Alice (a member), Bob (invited), Eve (a stranger the
//! host wants in).

use std::time::{Duration, SystemTime};

use client::DATABASE_FILE;
use client::identity::{DeviceKeys, Invite, Owner};
use client::keystore::{KeyName, KeyStore as _};
use client::membership::CommitPlan;
use client::mls::group as mls_group;
use client::mls::invited::carried_by;
use client::mls::verify::{self, LeafProblem};
use client::store::Store;
use client::{
    AccountClass, ClientError, Event, MessageBody, TYPED_GROUPS, UserId, VerifiedState,
    WaitingReason,
};
use ed25519_dalek::{Signer as _, SigningKey};
use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    GroupId, KeyPackage, KeyPackageIn, LeafNodeIndex, MlsMessageIn, ProcessedMessageContent,
    ProtocolVersion, Sender,
};
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::signatures::Signer as _;
use protocol::invite_proof::{
    InviteAuthorization, InviteClaim, InviteProof, InviteSecret, InviterList, SignedAuthorization,
    SignedClaim,
};

use crate::support::Check;
use crate::support::away::{go_offline, start};
use crate::support::device::{
    self, Device, joined_with as join, member, own_number as number, user,
};
use crate::support::members::{Member, SERVER, Setup, User, setup, wire};
use crate::support::outdated::admin_with_old_lobby;
use crate::support::server::TestServer;

const WEEK_MS: u64 = 7 * 24 * 3600 * 1000;

fn joined(event: &Event) -> bool {
    matches!(event, Event::JoinedGroup)
}

fn waiting_changed(event: &Event) -> bool {
    matches!(event, Event::WaitingPeopleChanged)
}

fn secret(byte: u8) -> InviteSecret {
    InviteSecret::from_bytes([byte; 16])
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .check("time")
        .as_millis() as u64
}

/// The host writes an invite into its own database.
async fn host_invite(
    server: &TestServer,
    name: &str,
    code: String,
    authorization: Option<Vec<u8>>,
) {
    let name = name.to_owned();
    let now = unix_ms(server.now()) as i64;
    server
        .query(move |c| {
            c.execute(
                "INSERT INTO invites (code, username, created_at, expires_at, bootstrap, authorization)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                (code, name, now, now + WEEK_MS as i64, authorization),
            )
        })
        .await;
}

/// The invite for `name` the host hands out itself, shaped after a real one.
fn host_payload(real: &[u8], name: &str, secret: &InviteSecret) -> Vec<u8> {
    Invite {
        user: user(name),
        code: secret.code(),
        secret: Some(secret.clone()),
        ..Invite::decode(real).check("a real invite")
    }
    .encode()
}

/// Eve, registered with an invite only the host made.
pub async fn eve(server: &TestServer, admin: &Device) -> Device {
    let real = admin.client.create_invite("nobody").await.check("invite");
    let secret = secret(7);
    host_invite(server, "eve", secret.code(), None).await;
    join(&host_payload(&real.payload, "eve", &secret)).await
}

fn waiting(device: &Device) -> Vec<(UserId, WaitingReason)> {
    device
        .client
        .waiting_people()
        .check("waiting people")
        .into_iter()
        .map(|person| (person.user, person.reason))
        .collect()
}

pub async fn wait_waiting(device: &Device, name: &str, reason: WaitingReason) {
    device
        .wait_until("the person waits", |c| {
            c.waiting_people().is_ok_and(|people| {
                people
                    .iter()
                    .any(|person| person.user == user(name) && person.reason == reason)
            })
        })
        .await;
}

// spec: invite-proof/every-device-checks-the-proof-itself
// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn an_invite_only_the_host_made_lets_nobody_in() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut eve = eve(&server, &admin).await;
    admin.wait_event("eve waits", waiting_changed).await;
    assert_eq!(waiting(&admin), [(user("eve"), WaitingReason::NoProof)]);

    let refused = admin.client.add_user(&user("eve")).await;
    assert!(
        matches!(&refused, Err(ClientError::NotProven(who)) if *who == user("eve")),
        "{refused:?}"
    );
    alice.client.send_text("for the lobby").check("send");
    assert!(!eve.sees_within_quiet(joined).await);
    assert_eq!(eve.epoch(), None);
    assert!(eve.client.chats().check("chats").is_empty());
    admin.wait_members(&[member(&admin), member(&alice)]).await;
    assert_eq!(
        admin.client.verified_state(&user("eve")).check("state"),
        VerifiedState::Unverified
    );

    // Refusing removes the account.
    admin
        .client
        .refuse_waiting(&user("eve"))
        .await
        .check("refuse");
    assert_eq!(waiting(&admin), []);
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[tokio::test(flavor = "multi_thread")]
async fn an_authorization_the_host_signed_is_a_false_proof() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let real = admin.client.create_invite("nobody").await.check("invite");
    let lobby: Vec<u8> = server
        .query(|c| {
            c.query_row(
                "SELECT authorization FROM invites WHERE username = 'nobody'",
                [],
                |r| r.get(0),
            )
        })
        .await;
    let lobby = SignedAuthorization::parse(&lobby).check("a real one");
    let secret = secret(8);
    let now = unix_ms(server.now());
    let host = SigningKey::from_bytes(&[9; 32]);
    let forged = SignedAuthorization::sign(
        InviteAuthorization {
            invited: user("eve").to_string(),
            invite_public_key: secret.invite_public_key(),
            created_at: now,
            expires_at: now + WEEK_MS,
            ..lobby.fields().clone()
        },
        |body| Ok::<_, std::convert::Infallible>(host.sign(body).to_bytes()),
    )
    .check("sign");
    host_invite(&server, "eve", secret.code(), Some(forged.to_bytes())).await;
    let mut eve = join(&host_payload(&real.payload, "eve", &secret)).await;
    wait_waiting(&admin, "eve", WaitingReason::FalseProof).await;
    assert!(!eve.sees_within_quiet(joined).await);
}

// spec: invite-proof/the-joining-device-proves-it-holds-the-invite
#[tokio::test(flavor = "multi_thread")]
async fn the_code_alone_is_no_proof() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let real = admin.client.create_invite("bob").await.check("invite");
    let stolen = Invite {
        secret: None,
        owner: None,
        ..Invite::decode(&real.payload).check("invite")
    };
    let mut thief = join(&stolen.encode()).await;
    wait_waiting(&admin, "bob", WaitingReason::NoProof).await;
    assert!(!thief.sees_within_quiet(joined).await);
}

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn an_expired_or_revoked_invite_waits_for_the_admin() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let revoked = admin.client.create_invite("carol").await.check("invite");
    let authorization: Vec<u8> = server
        .query(|c| {
            c.query_row(
                "SELECT authorization FROM invites WHERE username = 'carol'",
                [],
                |r| r.get(0),
            )
        })
        .await;
    admin
        .client
        .revoke_invite(&revoked.code)
        .await
        .check("revoke");
    // The host brings it back.
    server
        .query(|c| c.execute("DELETE FROM invites WHERE username = 'carol'", []))
        .await;
    host_invite(&server, "carol", revoked.code.clone(), Some(authorization)).await;
    let mut carol = join(&revoked.payload).await;
    wait_waiting(&admin, "carol", WaitingReason::Revoked).await;
    assert!(!carol.sees_within_quiet(joined).await);

    let mut bob = device::invited_while_admin_away(&admin, "bob").await;
    admin.clock.advance(Duration::from_secs(8 * 24 * 3600));
    admin.client.start().await.check("start");
    wait_waiting(&admin, "bob", WaitingReason::Expired).await;
    assert!(!bob.sees_within_quiet(joined).await);
}

// spec: invite-proof/any-members-device-lets-in-an-invited-person
// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_members_phone_lets_in_an_invited_person_while_the_admin_is_away() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    alice
        .wait_until("alice knows the inviters", |c| {
            c.inviters().ok().flatten() == Some(vec![user("akira")])
        })
        .await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    admin.client.stop();

    let mut bob = join(&invite.payload).await;
    bob.wait_event("bob joined", joined).await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    bob.wait_members(&everyone).await;
    alice.wait_members(&everyone).await;
    bob.client.send_text("hello from bob").check("send");
    alice
        .wait_until("alice reads bob", |c| {
            c.history(100).is_ok_and(|messages| {
                messages
                    .iter()
                    .any(|m| matches!(&m.body, MessageBody::Text(t) if t == "hello from bob"))
            })
        })
        .await;

    admin.client.start().await.check("admin is back");
    admin.wait_members(&everyone).await;
    admin
        .wait_until("bob gets his badge", |c| {
            c.verified_state(&user("bob")).ok() == Some(VerifiedState::Invite)
        })
        .await;
}

// spec: invite-proof/any-members-device-lets-in-an-invited-person
#[tokio::test(flavor = "multi_thread")]
async fn an_older_lobby_waits_for_its_owner_to_name_the_inviters() {
    let server = TestServer::start().await;
    let mut admin = admin_with_old_lobby(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::invited_while_admin_away(&admin, "bob").await;
    assert!(!bob.sees_within_quiet(joined).await);
    start(&mut admin).await;
    bob.wait_event("bob joined", joined).await;
    alice
        .wait_members(&[member(&admin), member(&alice), member(&bob)])
        .await;

    // Neither a restart nor a promotion makes the list.
    admin.restart().await;
    admin.wait_connected().await;
    admin
        .client
        .promote_server_admin(&user("alice"))
        .await
        .check("promote");
    assert_eq!(admin.client.inviters().check("inviters"), None);
    admin
        .client
        .set_inviters(&[admin.user(), user("alice")])
        .await
        .check("the owner turns it on");
    alice
        .wait_until("alice may invite", |c| {
            c.inviters().ok().flatten() == Some(vec![user("akira"), user("alice")])
        })
        .await;
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_new_lobby_names_its_owner_and_nobody_the_server_names() {
    let server = TestServer::start().await;
    let first = device::admin(&server).await;
    server
        .query(|c| {
            c.execute_batch(
                "INSERT INTO users (username, identity_public_key, created_at)
                     VALUES ('mallory', zeroblob(32), 1);
                 INSERT INTO server_admins (username, promoted_at) VALUES ('mallory', 1);",
            )
        })
        .await;
    first.client.create_group().await.check("create the lobby");
    let named = first
        .client
        .list_server_admins()
        .await
        .check("the server's list");
    assert_eq!(named.server_admins, [user("mallory")]);
    assert_eq!(
        first.client.inviters().check("inviters"),
        Some(vec![user("akira")])
    );
}

// spec: invite-proof/safety-numbers-can-be-compared
// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_person_comes_in_after_comparing_numbers() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut eve = eve(&server, &admin).await;
    wait_waiting(&admin, "eve", WaitingReason::NoProof).await;
    let who = user("eve");

    let nothing: [String; TYPED_GROUPS] = std::array::from_fn(|_| "00000".to_owned());
    for _ in 0..3 {
        let asked = admin.client.begin_comparison(&who).await.check("begin");
        assert!(asked.groups.is_some());
        assert!(
            !admin
                .client
                .confirm_typed(&who, &nothing)
                .await
                .check("typed")
        );
    }
    let asked = admin.client.begin_comparison(&who).await.check("begin");
    assert_eq!(asked.groups, None, "only scanning is left");
    assert!(
        !admin
            .client
            .confirm_scanned(&who, &number(&admin))
            .await
            .check("another number")
    );
    admin.client.begin_comparison(&who).await.check("begin");
    assert!(
        admin
            .client
            .confirm_scanned(&who, &number(&eve))
            .await
            .check("the right number")
    );
    eve.wait_event("eve joined", joined).await;
    assert_eq!(waiting(&admin), []);
}

// spec: invite-proof/safety-numbers-can-be-compared
#[tokio::test(flavor = "multi_thread")]
async fn typing_the_asked_groups_is_enough() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut eve = eve(&server, &admin).await;
    wait_waiting(&admin, "eve", WaitingReason::NoProof).await;
    let own = eve
        .client
        .safety_number(&user("eve"))
        .check("number")
        .check("own");
    let groups: Vec<&str> = own.groups().collect();
    let asked = admin
        .client
        .begin_comparison(&user("eve"))
        .await
        .check("begin")
        .groups
        .check("typing is allowed");
    let typed = asked.map(|position| groups[position].to_owned());
    assert!(
        admin
            .client
            .confirm_typed(&user("eve"), &typed)
            .await
            .check("typed")
    );
    eve.wait_event("eve joined", joined).await;
}

// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_newcomer_refuses_a_lobby_of_strangers() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    let elsewhere = Invite {
        owner: Some(Owner {
            user: user("mallory"),
            identity_key: SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes(),
        }),
        ..Invite::decode(&invite.payload).check("invite")
    };
    let mut bob = join(&elsewhere.encode()).await;
    bob.wait_event("bob refuses the lobby", |e| matches!(e, Event::FalseLobby))
        .await;
    assert!(!bob.sees_within_quiet(joined).await);
    assert_eq!(bob.epoch(), None);
}

/// Bob, whose invite names another key for the owner than the lobby has.
async fn bob_with_another_owner_key(admin: &Device) -> Device {
    let invite = admin.client.create_invite("bob").await.check("invite");
    let other_key = Invite {
        owner: Some(Owner {
            user: user("akira"),
            identity_key: SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes(),
        }),
        ..Invite::decode(&invite.payload).check("invite")
    };
    let mut bob = join(&other_key.encode()).await;
    bob.wait_event(
        "bob holds the lobby",
        |e| matches!(e, Event::LobbyHeld { user: who } if *who == user("akira")),
    )
    .await;
    bob
}

// spec: admin-recovery/admin-re-key-forces-peer-re-trust
#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_with_another_admin_key_waits_for_the_comparison() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = bob_with_another_owner_key(&admin).await;
    assert!(!bob.sees_within_quiet(joined).await);
    assert_eq!(bob.client.held_admin().check("held"), Some(user("akira")));
    bob.restart().await;
    assert!(!bob.sees_within_quiet(joined).await);

    bob.client
        .begin_comparison(&user("akira"))
        .await
        .check("begin");
    assert!(
        bob.client
            .confirm_scanned(&user("akira"), &number(&admin))
            .await
            .check("scan")
    );
    bob.wait_event("bob joined", joined).await;
    assert_eq!(bob.client.held_admin().check("held"), None);
}

// spec: admin-recovery/admin-re-key-forces-peer-re-trust
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_admin_key_keeps_the_device_out() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = bob_with_another_owner_key(&admin).await;
    bob.client
        .refuse_held_admin(&user("akira"))
        .await
        .check("refuse");
    assert_eq!(bob.client.held_admin().check("held"), None);
    admin.client.send_text("hello").check("send");
    assert!(!bob.sees_within_quiet(joined).await);
    assert_eq!(bob.epoch(), None);
}

// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
#[tokio::test(flavor = "multi_thread")]
async fn a_paper_invite_catches_a_false_owner_key() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let info = admin.client.create_invite("bob").await.check("invite");
    let paper = admin
        .client
        .paper_invite(&info.code, &info.user)
        .check("paper");
    assert_ne!(paper.code, info.code, "the paper carries the secret");
    let real: Vec<u8> = server
        .query(|c| {
            c.query_row(
                "SELECT identity_public_key FROM users WHERE username = 'akira'",
                [],
                |r| r.get(0),
            )
        })
        .await;
    let set_key = |key: Vec<u8>| {
        server.query(move |c| {
            c.execute(
                "UPDATE users SET identity_public_key = ?1 WHERE username = 'akira'",
                [key],
            )
        })
    };
    set_key(
        SigningKey::from_bytes(&[3; 32])
            .verifying_key()
            .to_bytes()
            .to_vec(),
    )
    .await;
    let mut bob = Device::new().await;
    let refused = bob
        .client
        .register_paper(
            &paper.relay_address,
            &paper.user_id,
            &paper.code,
            &paper.fingerprint,
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");

    set_key(real).await;
    bob.client
        .register_paper(
            &paper.relay_address,
            &paper.user_id,
            &paper.code,
            &paper.fingerprint,
        )
        .await
        .check("the honest server");
    bob.client.start().await.check("start");
    bob.wait_event("bob joined", joined).await;
}

// spec: device-identity/device-linking
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_phone_takes_its_users_key_from_the_approval() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let second = Device::new().await;
    let request = second.client.link_request().await.check("request");
    let approval = bob.client.approve_link(&request).await.check("approve");
    server
        .query(|c| {
            c.execute(
                "UPDATE users SET identity_public_key = ?1 WHERE username = 'bob'",
                [vec![5u8; 32]],
            )
        })
        .await;
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    assert_eq!(number(&second), number(&bob));
}

// spec: device-identity/link-approval-carries-the-keys
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_without_the_users_key_is_refused_and_the_next_one_works() {
    /// The approval's last field: its tag, its length and the 32-byte key.
    const KEY_FIELD: usize = 34;
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let second = Device::new().await;
    let request = second.client.link_request().await.check("request");
    let approval = bob.client.approve_link(&request).await.check("approve");

    let (outdated, key) = approval.split_at(approval.len() - KEY_FIELD);
    assert_eq!(key[..2], [0x4a, 0x20], "identity_public_key = 9");
    server.relay.cut();
    let refused = second.client.complete_link(outdated).await;
    assert!(
        matches!(refused, Err(ClientError::Payload(_))),
        "refused before connecting: {refused:?}"
    );
    server.relay.restore();

    second
        .client
        .complete_link(&approval)
        .await
        .check("the approval of the updated phone");
    assert_eq!(number(&second), number(&bob));
}

// spec: invite-proof/invites-are-authorized-by-an-admins-device
#[tokio::test(flavor = "multi_thread")]
async fn an_open_invite_is_shown_again_and_another_admin_replaces_it() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin
        .client
        .promote_server_admin(&user("alice"))
        .await
        .check("promote");
    alice
        .wait_until("alice may invite", |c| {
            c.inviters().ok().flatten() == Some(vec![user("akira"), user("alice")])
        })
        .await;

    let first = admin.client.create_invite("bob").await.check("invite");
    let again = admin.client.create_invite("bob").await.check("again");
    assert_eq!(first.payload, again.payload);

    let refused = alice.client.create_invite("bob").await;
    assert!(
        matches!(refused, Err(ClientError::InviteOnAnotherDevice)),
        "{refused:?}"
    );
    let replaced = alice.client.replace_invite("bob").await.check("replace");
    assert_ne!(replaced.code, first.code);
    let old = Device::new().await;
    assert!(old.client.register(&first.payload).await.is_err());
    let mut bob = join(&replaced.payload).await;
    bob.wait_event("bob joined", joined).await;
}

// spec: invite-proof/any-members-device-lets-in-an-invited-person
#[tokio::test(flavor = "multi_thread")]
async fn a_demoted_admins_invite_proves_nothing() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin
        .client
        .promote_server_admin(&user("alice"))
        .await
        .check("promote");
    alice
        .wait_until("alice may invite", |c| {
            c.inviters()
                .ok()
                .flatten()
                .is_some_and(|inviters| inviters.contains(&user("alice")))
        })
        .await;
    let invite = alice.client.create_invite("bob").await.check("invite");
    admin
        .client
        .demote_server_admin(&user("alice"))
        .await
        .check("demote");
    assert_eq!(
        admin.client.inviters().check("inviters"),
        Some(vec![user("akira")])
    );
    let mut bob = join(&invite.payload).await;
    wait_waiting(&admin, "bob", WaitingReason::FalseProof).await;
    assert!(!bob.sees_within_quiet(joined).await);
}

// spec: invite-proof/the-invite-carries-the-secret-and-the-owners-key
#[tokio::test(flavor = "multi_thread")]
async fn the_server_never_holds_an_invite_secret() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    alice.client.stop();
    let used = admin.client.create_invite("bob").await.check("invite");
    let open = admin.client.create_invite("carol").await.check("invite");
    let mut bob = join(&used.payload).await;
    bob.wait_event("bob joined", joined).await;

    let dir = tempfile::tempdir().check("dir");
    let copy = dir.path().join("all.sqlite");
    let to = copy.to_string_lossy().into_owned();
    let queued: i64 = server
        .query(move |c| {
            c.execute("VACUUM INTO ?1", [to])?;
            c.query_row("SELECT count(*) FROM envelopes", [], |r| r.get(0))
        })
        .await;
    assert!(queued > 0, "the commit that added bob waits for alice");
    let bytes = std::fs::read(&copy).check("read");
    let holds = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(
        holds(open.code.as_bytes()),
        "the search finds what is there"
    );
    for info in [&used, &open] {
        let secret = Invite::decode(&info.payload)
            .check("invite")
            .secret
            .check("a secret");
        assert!(!holds(secret.as_bytes()));
        assert!(!holds(secret.to_paper().as_bytes()));
    }
}

// spec: admin-recovery/admin-re-key-forces-peer-re-trust
// spec: invite-proof/safety-numbers-can-be-compared
#[tokio::test(flavor = "multi_thread")]
async fn after_an_admin_reset_both_sides_compare_numbers() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    admin.client.stop();
    server.reset_admin().await;

    let new_admin = join(&server.bootstrap).await;
    new_admin.client.create_group().await.check("create group");
    let refused = new_admin.client.add_user(&user("bob")).await;
    assert!(
        matches!(refused, Err(ClientError::NotProven(_))),
        "{refused:?}"
    );
    new_admin
        .client
        .begin_comparison(&user("bob"))
        .await
        .check("begin");
    assert!(
        new_admin
            .client
            .confirm_scanned(&user("bob"), &number(&bob))
            .await
            .check("scan")
    );
    bob.wait_event("bob holds the new lobby", |e| {
        matches!(e, Event::LobbyHeld { .. })
    })
    .await;
    bob.client
        .begin_comparison(&user("akira"))
        .await
        .check("begin");
    assert!(
        bob.client
            .confirm_scanned(&user("akira"), &number(&new_admin))
            .await
            .check("scan")
    );
    bob.wait_members(&[member(&new_admin), member(&bob)]).await;
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[tokio::test(flavor = "multi_thread")]
async fn one_invite_lets_in_one_key_only() {
    let server = TestServer::start().await;
    let admin = admin_with_old_lobby(&server).await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    let authorization: Vec<u8> = server
        .query(|c| {
            c.query_row(
                "SELECT authorization FROM invites WHERE username = 'bob'",
                [],
                |r| r.get(0),
            )
        })
        .await;
    let mut bob = join(&invite.payload).await;
    bob.wait_event("bob joined", joined).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    // The host makes the used invite good again for somebody who saw it.
    server
        .query(|c| c.execute("DELETE FROM invites WHERE username = 'bob'", []))
        .await;
    host_invite(&server, "bob", invite.code.clone(), Some(authorization)).await;
    let mut thief = join(&invite.payload).await;
    wait_waiting(&admin, "bob", WaitingReason::UsedByAnother).await;
    assert!(!thief.sees_within_quiet(joined).await);
}

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_person_gets_into_no_other_group_either() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin
        .client
        .create_channel("music")
        .await
        .check("create a channel");
    alice
        .wait_until("alice has the channel", |c| {
            c.channels().is_ok_and(|channels| !channels.is_empty())
        })
        .await;
    let group = admin
        .client
        .create_named_group(Some("Family"), &[user("alice")])
        .await
        .check("create a group");
    let mut eve = eve(&server, &admin).await;
    wait_waiting(&admin, "eve", WaitingReason::NoProof).await;
    let refused = admin.client.add_to_group(group, &user("eve")).await;
    assert!(
        matches!(refused, Err(ClientError::NotProven(_))),
        "{refused:?}"
    );
    assert!(!eve.sees_within_quiet(joined).await);
    assert!(eve.client.chats().check("chats").is_empty());
    assert!(eve.client.channels().check("channels").is_empty());

    // Once the admin let her in, the channels follow.
    admin
        .client
        .begin_comparison(&user("eve"))
        .await
        .check("begin");
    assert!(
        admin
            .client
            .confirm_scanned(&user("eve"), &number(&eve))
            .await
            .check("scan")
    );
    eve.wait_until("eve has the channel", |c| {
        c.channels().is_ok_and(|channels| !channels.is_empty())
    })
    .await;
}

// --- Commits a member's modified app could make, past the server ---

/// The lobby of `setup` with the inviters confirmed, and an invited Bob.
struct Lobby {
    setup: Setup,
    bob: User,
    bob_phone: Member,
    proof: InviteProof,
}

fn lobby() -> Lobby {
    let mut setup = setup();
    let context =
        mls_group::with_inviter_list(setup.admin.group().extensions(), &InviterList::default())
            .check("inviters");
    let commit = setup.admin.commit(CommitPlan {
        context: Some(context),
        ..Default::default()
    });
    setup.alice.stage_and_merge(&commit.commit);
    setup.carol.stage_and_merge(&commit.commit);
    let bob = User::new("bob");
    let bob_phone = bob.device();
    let proof = proof(&setup, &bob, &bob_phone);
    Lobby {
        setup,
        bob,
        bob_phone,
        proof,
    }
}

fn proof(setup: &Setup, invited: &User, device: &Member) -> InviteProof {
    let secret = secret(1);
    let authorization = SignedAuthorization::sign(
        InviteAuthorization {
            server_id: SERVER.to_owned(),
            lobby_group_id: setup.admin.group().group_id().as_slice().to_vec(),
            inviter: "akira@chat".to_owned(),
            inviter_device_id: setup.admin.keys.device_id(),
            invited: invited.id.to_string(),
            invite_public_key: secret.invite_public_key(),
            created_at: 0,
            expires_at: WEEK_MS,
        },
        |body| {
            let signature = setup.admin.keys.mls_signer().sign(body).check("sign");
            Ok::<[u8; 64], std::convert::Infallible>(signature.try_into().check("64 bytes"))
        },
    )
    .check("authorization");
    let claim = SignedClaim::sign(
        InviteClaim {
            authorization_digest: authorization.digest(),
            user: invited.id.to_string(),
            identity_public_key: invited.identity.verifying_key().to_bytes(),
            device_id: device.keys.device_id(),
        },
        &secret,
    );
    InviteProof {
        authorization,
        claim,
    }
}

/// Alice commits `adds` and `removes` with `authenticated_data`; Carol's device
/// judges it by what it carries, as the engine does.
fn judged(
    lobby: &mut Lobby,
    authenticated_data: Vec<u8>,
    adds: Vec<KeyPackage>,
    removes: Vec<LeafNodeIndex>,
    others: &[&User],
) -> Result<verify::CommitReview, LeafProblem> {
    let alice = &mut lobby.setup.alice;
    let signer = alice.keys.mls_signer();
    let provider = alice.store.mls();
    let group = alice.group.as_mut().check("group");
    group.set_aad(authenticated_data);
    let bundle = group
        .commit_builder()
        .propose_adds(adds)
        .propose_removals(removes)
        .load_psks(openmls_traits::OpenMlsProvider::storage(provider))
        .check("psks")
        .build(
            openmls_traits::OpenMlsProvider::rand(provider),
            openmls_traits::OpenMlsProvider::crypto(provider),
            &signer,
            |_| true,
        )
        .check("build")
        .stage_commit(provider)
        .check("stage");
    let commit = wire(bundle.commit());

    let mut users = lobby.setup.users.clone();
    users.insert(lobby.bob.id.clone(), lobby.bob.public());
    for other in others {
        users.insert(other.id.clone(), other.public());
    }
    let carol = &mut lobby.setup.carol;
    let message = MlsMessageIn::tls_deserialize_exact(&commit)
        .check("commit")
        .try_into_protocol_message()
        .check("protocol message");
    let group = carol.group.as_mut().check("group");
    let processed = group
        .process_message(carol.store.mls(), message)
        .check("process");
    let Sender::Member(committer) = *processed.sender() else {
        panic!("not from a member");
    };
    let data = processed.aad().to_vec();
    let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
        panic!("not a commit");
    };
    let carried = carried_by(group, &staged, &data, SERVER);
    verify::review_commit(
        group,
        &staged,
        committer,
        None,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
        carried
            .as_ref()
            .map_or(verify::CommitRule::Group, |carried| {
                verify::CommitRule::Invited(&carried.invited)
            }),
    )
}

// spec: group-membership/commit-authority
// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_member_adds_the_proven_device_and_nothing_else() {
    let mut ok = lobby();
    let (data, bob) = (ok.proof.to_bytes(), ok.bob_phone.key_package());
    let review = judged(&mut ok, data, vec![bob], vec![], &[]).check("bob's proof");
    assert_eq!(
        review.added,
        [(ok.bob.id.clone(), ok.bob_phone.keys.device_id())]
    );

    let refused = |result: Result<verify::CommitReview, LeafProblem>, what: &str| {
        assert!(
            matches!(result, Err(LeafProblem::Authority(_))),
            "{what}: {result:?}"
        );
    };

    let mut none = lobby();
    let bob = none.bob_phone.key_package();
    refused(
        judged(&mut none, Vec::new(), vec![bob], vec![], &[]),
        "no proof",
    );

    let mut other = lobby();
    let (data, tablet) = (other.proof.to_bytes(), other.bob.device().key_package());
    refused(
        judged(&mut other, data, vec![tablet], vec![], &[]),
        "another device of bob",
    );

    let mut two = lobby();
    let eve = User::new("eve");
    let adds = vec![two.bob_phone.key_package(), eve.device().key_package()];
    let data = two.proof.to_bytes();
    refused(
        judged(&mut two, data, adds, vec![], &[&eve]),
        "bob and a stranger",
    );

    let mut with_remove = lobby();
    let (data, bob) = (
        with_remove.proof.to_bytes(),
        with_remove.bob_phone.key_package(),
    );
    let akira = with_remove.setup.alice.leaf_of(&with_remove.setup.admin);
    refused(
        judged(&mut with_remove, data, vec![bob], vec![akira], &[]),
        "bob in, the admin out",
    );
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_proof_for_another_lobby_or_by_a_member_lets_nobody_in() {
    let refused = |mut lobby: Lobby, proof: InviteProof, what: &str| {
        let bob = lobby.bob_phone.key_package();
        let result = judged(&mut lobby, proof.to_bytes(), vec![bob], vec![], &[]);
        assert!(
            matches!(result, Err(LeafProblem::Authority(_))),
            "{what}: {result:?}"
        );
    };
    let here = lobby();
    let elsewhere = proof(&setup(), &here.bob, &here.bob_phone);
    refused(here, elsewhere, "another lobby");

    // Alice authorizes the invite herself, with her own, real device.
    let here = lobby();
    let secret = secret(1);
    let alice = &here.setup.alice;
    let authorization = SignedAuthorization::sign(
        InviteAuthorization {
            inviter: alice.user.to_string(),
            inviter_device_id: alice.keys.device_id(),
            ..here.proof.authorization.fields().clone()
        },
        |body| {
            let signature = alice.keys.mls_signer().sign(body).check("sign");
            Ok::<[u8; 64], std::convert::Infallible>(signature.try_into().check("64 bytes"))
        },
    )
    .check("authorization");
    let claim = SignedClaim::sign(
        InviteClaim {
            authorization_digest: authorization.digest(),
            ..here.proof.claim.fields().clone()
        },
        &secret,
    );
    refused(
        here,
        InviteProof {
            authorization,
            claim,
        },
        "a member who may not invite",
    );
}

// spec: admin-recovery/admin-re-key-forces-peer-re-trust
// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_message_under_a_new_admin_key_does_not_change_the_admin() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let real = bob
        .client
        .safety_number(&user("akira"))
        .check("number")
        .check("bob knows the admin");
    admin.client.stop();
    // The host takes the admin seat, opens a lobby and writes to Bob as the admin.
    server.reset_admin().await;
    let host = join(&server.bootstrap).await;
    host.client.create_group().await.check("create group");
    let dm = host
        .client
        .open_dm(&user("bob"))
        .await
        .check("the host opens a DM");
    host.client
        .begin_comparison(&user("bob"))
        .await
        .check("begin");
    host.client
        .confirm_scanned(&user("bob"), &number(&bob))
        .await
        .check("the host knows bob's key");
    host.client
        .send_message_in(dm, "it is me, akira", &[], None)
        .check("send");
    bob.wait_event("bob holds the lobby", |e| {
        matches!(e, Event::LobbyHeld { .. })
    })
    .await;
    let taken_in = |e: &Event| joined(e) || matches!(e, Event::Rejoined | Event::Message(_));
    assert!(!bob.sees_within_quiet(taken_in).await);
    bob.restart().await;
    assert!(!bob.sees_within_quiet(taken_in).await);
    assert_eq!(
        bob.client.safety_number(&user("akira")).check("number"),
        Some(real)
    );
    assert_eq!(bob.client.held_admin().check("held"), Some(user("akira")));
}

// spec: admin-recovery/admin-re-key-forces-peer-re-trust
#[tokio::test(flavor = "multi_thread")]
async fn a_recovered_admins_message_arrives_after_the_comparison() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    admin.client.stop();
    server.reset_admin().await;
    let new_admin = join(&server.bootstrap).await;
    new_admin.client.create_group().await.check("create group");
    let dm = new_admin.client.open_dm(&user("bob")).await.check("dm");
    new_admin
        .client
        .begin_comparison(&user("bob"))
        .await
        .check("begin");
    new_admin
        .client
        .confirm_scanned(&user("bob"), &number(&bob))
        .await
        .check("scan");
    new_admin
        .wait_members(&[member(&new_admin), member(&bob)])
        .await;
    new_admin.client.send_text("welcome back").check("send");
    bob.wait_event("bob holds the new lobby", |e| {
        matches!(e, Event::LobbyHeld { .. })
    })
    .await;
    assert!(
        !bob.sees_within_quiet(|e| matches!(e, Event::Rejoined))
            .await
    );
    bob.client
        .begin_comparison(&user("akira"))
        .await
        .check("begin");
    bob.client
        .confirm_scanned(&user("akira"), &number(&new_admin))
        .await
        .check("scan");
    bob.wait_event("bob is back", |e| matches!(e, Event::Rejoined))
        .await;
    bob.wait_event(
        "what was written meanwhile",
        |e| matches!(e, Event::Message(m) if matches!(&m.body, MessageBody::Text(text) if text == "welcome back")),
    )
    .await;
    new_admin
        .client
        .send_message_in(dm, "back again", &[], None)
        .check("send");
    bob.wait_event("the message", |e| matches!(e, Event::Message(_)))
        .await;
}

/// A Welcome for `bob`, stopped, into a chat `host` makes with the MLS group id
/// of the lobby.
async fn welcome_in_place_of_the_lobby(
    server: &TestServer,
    host: &Device,
    bob: &Device,
) -> (Vec<u8>, Vec<u8>) {
    let of = bob.device_id();
    let (lobby_id, key_package): (Vec<u8>, Vec<u8>) = server
        .query(move |c| {
            c.query_row(
                "SELECT g.group_id, k.key_package FROM mls_groups g, key_packages k
                 WHERE g.kind = 'system' AND k.device_id = ?1 AND k.last_resort = 0 LIMIT 1",
                [&of[..]],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await;
    let store =
        Store::open(&host.data_dir().join(DATABASE_FILE), &host.keys).check("the host's store");
    let account = store.account().check("account").check("registered");
    let sender =
        mls_group::server_external_sender(&account.pi_sender_key, &account.pi_sender_credential)
            .check("sender");
    let mut inside = Member::installed(
        host.user(),
        store,
        DeviceKeys::load_or_create(&host.keys).check("keys"),
        (account.certificate, account.certificate_signature),
    );
    let key_package = KeyPackageIn::tls_deserialize_exact(&key_package)
        .check("KeyPackage")
        .validate(inside.store.mls().crypto(), ProtocolVersion::Mls10)
        .check("valid KeyPackage");
    inside.group = Some(
        mls_group::create_named_group(
            inside.store.mls(),
            &inside.keys.mls_signer(),
            inside.credential(),
            GroupId::from_slice(&lobby_id),
            sender,
            &host.user().to_string(),
        )
        .check("a false chat"),
    );
    let (_, welcome) = inside.add(vec![key_package]);
    (lobby_id, welcome)
}

// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn a_welcome_never_takes_the_place_of_the_lobby() {
    for under_its_own_id in [true, false] {
        let server = TestServer::start().await;
        let admin = device::admin_with_group(&server).await;
        let mut bob = device::member_of_group(&admin, "bob").await;
        let everyone = [member(&admin), member(&bob)];
        bob.wait_members(&everyone).await;
        let host = eve(&server, &admin).await;
        go_offline(&server, &host).await;
        go_offline(&server, &bob).await;
        let (lobby_id, welcome) = welcome_in_place_of_the_lobby(&server, &host, &bob).await;
        let envelope_group = if under_its_own_id {
            lobby_id
        } else {
            vec![9; 16]
        };
        let (to, from) = (bob.device_id(), host.device_id());
        server
            .query(move |c| {
                c.execute_batch(
                    "PRAGMA foreign_keys = OFF;
                     UPDATE sequence SET last_server_seq = last_server_seq + 1;",
                )?;
                c.execute(
                    "INSERT INTO envelopes (server_seq, msg_id, sender_device_id, kind, epoch,
                                            ciphertext, welcome, accepted_at, group_id)
                     SELECT last_server_seq, randomblob(16), ?1, 2, 0, x'', ?2, ?3, ?4
                     FROM sequence",
                    rusqlite::params![&from[..], welcome, 1_794_268_800_000_i64, envelope_group],
                )?;
                c.execute(
                    "INSERT INTO deliveries (device_id, server_seq, welcome)
                     SELECT ?1, last_server_seq, 1 FROM sequence",
                    [&to[..]],
                )?;
                c.execute_batch("PRAGMA foreign_keys = ON;")
            })
            .await;
        start(&mut bob).await;
        admin.client.send_text("still our lobby").check("send");
        bob.wait_event("bob reads the lobby", |e| {
            matches!(e, Event::Message(m)
                if matches!(&m.body, MessageBody::Text(text) if text == "still our lobby"))
        })
        .await;
        assert_eq!(bob.members().len(), everyone.len());
        bob.wait_members(&everyone).await;
        let unread = async || -> i64 {
            server
                .query(move |c| {
                    c.query_row(
                        "SELECT count(*) FROM deliveries WHERE device_id = ?1 AND welcome = 1",
                        [&to[..]],
                        |r| r.get(0),
                    )
                })
                .await
        };
        let read = async {
            while unread().await > 0 {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        };
        tokio::time::timeout(device::WAIT, read)
            .await
            .check("the false Welcome was read");
        assert_eq!(bob.members().len(), everyone.len());
    }
}

/// The host keeps what it needs to bring Bob back once he is removed.
async fn keep_bob(server: &TestServer) {
    server
        .query(|c| {
            c.execute_batch(
                "DROP TABLE IF EXISTS kept_users;
                 DROP TABLE IF EXISTS kept_packages;
                 CREATE TABLE kept_users AS SELECT * FROM users WHERE username = 'bob';
                 CREATE TABLE kept_packages AS SELECT k.* FROM key_packages k
                     JOIN devices d USING (device_id) WHERE d.username = 'bob';",
            )
        })
        .await;
}

/// The host announces the removed Bob again, with the records he joined with. The
/// restart ends the round in which the server offered him the first time.
async fn bring_bob_back(server: &mut TestServer) {
    server.restart().await;
    server
        .query(|c| {
            c.execute_batch(
                "UPDATE users SET removed_at = NULL,
                     invite_authorization = (SELECT invite_authorization FROM kept_users),
                     invite_claim = (SELECT invite_claim FROM kept_users)
                 WHERE username = 'bob';
                 UPDATE devices SET revoked_at = NULL, was_member = 0 WHERE username = 'bob';
                 INSERT INTO key_packages SELECT * FROM kept_packages;",
            )
        })
        .await;
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_persons_old_invite_does_not_let_them_back_in() {
    let mut server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    let mut bob = join(&invite.payload).await;
    bob.wait_event("bob joined", joined).await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    bob.wait_members(&everyone).await;
    alice.wait_members(&everyone).await;
    go_offline(&server, &bob).await;
    keep_bob(&server).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    let left = [member(&admin), member(&alice)];
    admin.wait_members(&left).await;
    alice.wait_members(&left).await;
    bring_bob_back(&mut server).await;
    admin.restart().await;
    wait_waiting(&admin, "bob", WaitingReason::Revoked).await;
    go_offline(&server, &admin).await;
    alice.restart().await;
    bob.restart().await;
    assert!(
        !bob.sees_within_quiet(|e| joined(e) || matches!(e, Event::Rejoined))
            .await
    );
    alice.wait_members(&left).await;
}

// spec: invite-proof/a-new-device-checks-who-let-it-in
#[tokio::test(flavor = "multi_thread")]
async fn the_server_cannot_make_an_invited_person_the_owner() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    admin.client.stop();
    server.restart_as_if_admin_were("bob").await;
    let bob = join(&invite.payload).await;
    assert!(!bob.client.is_admin().check("registered"));
    assert_eq!(
        bob.client.verified_state(&user("akira")).ok(),
        Some(VerifiedState::Admin)
    );
}

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[tokio::test(flavor = "multi_thread")]
async fn somebody_gone_from_the_server_waits_no_longer() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let eve = eve(&server, &admin).await;
    wait_waiting(&admin, "eve", WaitingReason::NoProof).await;
    go_offline(&server, &eve).await;
    server
        .query(|c| {
            c.execute(
                "UPDATE devices SET revoked_at = 1 WHERE username = 'eve'",
                [],
            )
        })
        .await;
    admin.restart().await;
    admin
        .wait_until("nobody waits", |c| {
            c.waiting_people().is_ok_and(|people| people.is_empty())
        })
        .await;
}

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[test]
fn the_server_cannot_fill_the_phone_with_newcomers() {
    use client::store::invite_proof::MAX_NEWCOMERS;

    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &client::keystore::MemoryKeyStore::new());
    let now = crate::support::start_time();
    let id = |n: u32| {
        let mut id = [0; 16];
        id[..4].copy_from_slice(&n.to_be_bytes());
        id
    };
    let long = vec![1; protocol::invite_proof::MAX_PROOF_BYTES + 1];
    for n in 0..MAX_NEWCOMERS + 5 {
        store
            .note_newcomer(&id(n), "eve@chat", &long, &long, now)
            .check("note");
    }
    let rows = store.newcomers().check("newcomers");
    assert_eq!(rows.len(), MAX_NEWCOMERS as usize);
    assert!(
        rows.iter()
            .all(|row| row.claim.is_empty() && row.authorization.is_empty())
    );
    store
        .note_newcomer(&id(MAX_NEWCOMERS), "eve@chat", b"a", b"c", now)
        .check("a known one is still updated");
    let rows = store.newcomers().check("newcomers");
    assert!(
        rows.iter()
            .any(|row| row.device_id == id(MAX_NEWCOMERS) && row.claim == b"c")
    );
}

/// A lobby, and Bob in it, offline now; the host kept
/// his records.
async fn lobby_with_bob(server: &TestServer) -> (Device, Device) {
    let admin = device::admin_with_group(server).await;
    let invite = admin.client.create_invite("bob").await.check("invite");
    let mut bob = join(&invite.payload).await;
    bob.wait_event("bob joined", joined).await;
    bob.wait_members(&[member(&admin), member(&bob)]).await;
    go_offline(server, &bob).await;
    keep_bob(server).await;
    (admin, bob)
}

/// Carol, whose phone may let people in.
async fn carol_with_her_badge(admin: &Device) -> Device {
    let carol = device::member_of_group(admin, "carol").await;
    admin
        .wait_until("carol gets her badge", |c| {
            c.verified_state(&user("carol")).ok() == Some(VerifiedState::Invite)
        })
        .await;
    carol
}

/// Carol joins once Bob is out, the admin leaves, and the host brings Bob back:
/// Carol's phone, which never saw Bob, does not let him in.
async fn a_later_joiner_keeps_bob_out(server: &mut TestServer, admin: &Device, bob: &mut Device) {
    let mut carol = carol_with_her_badge(admin).await;
    let left = [member(admin), member(&carol)];
    carol.wait_members(&left).await;
    go_offline(server, admin).await;
    bring_bob_back(server).await;
    carol.restart().await;
    bob.restart().await;
    assert!(
        !bob.sees_within_quiet(|e| joined(e) || matches!(e, Event::Rejoined))
            .await
    );
    carol.wait_members(&left).await;
}

// spec: invite-proof/every-device-checks-the-proof-itself
// spec: invite-proof/the-lobby-names-who-may-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_joined_later_keeps_a_removed_person_out() {
    let mut server = TestServer::start().await;
    let (admin, mut bob) = lobby_with_bob(&server).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    admin.wait_members(&[member(&admin)]).await;
    a_later_joiner_keeps_bob_out(&mut server, &admin, &mut bob).await;
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[tokio::test(flavor = "multi_thread")]
async fn somebody_who_left_by_themselves_is_recorded_too() {
    let mut server = TestServer::start().await;
    let (admin, mut bob) = lobby_with_bob(&server).await;
    let copy = bob.snapshot();
    let keys: Vec<_> = KeyName::ALL
        .into_iter()
        .filter_map(|name| Some((name, bob.keys.get(name).check("key")?)))
        .collect();
    start(&mut bob).await;
    bob.client.delete_account().await.check("bob leaves");
    admin.wait_members(&[member(&admin)]).await;
    // His phone forgot everything; he has a copy.
    for (name, key) in keys {
        bob.keys.set(name, &key).check("the kept key");
    }
    let mut bob = bob.restored(copy.path()).await;
    a_later_joiner_keeps_bob_out(&mut server, &admin, &mut bob).await;
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_person_comes_back_with_a_new_invite() {
    let server = TestServer::start().await;
    let (admin, _bob) = lobby_with_bob(&server).await;
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    admin.wait_members(&[member(&admin)]).await;
    let carol = carol_with_her_badge(&admin).await;
    // The clocks stand still: the new invite is as old as the removal.
    let invite = admin.client.create_invite("bob").await.check("invite");
    let left = [member(&admin), member(&carol)];
    carol.wait_members(&left).await;
    go_offline(&server, &admin).await;
    let mut bob = join(&invite.payload).await;
    bob.wait_event("bob is back", joined).await;
    carol
        .wait_members(&[member(&admin), member(&carol), member(&bob)])
        .await;
}

// spec: invite-proof/the-lobby-names-who-may-invite
// spec: reinvite-user/re-key-evicts-the-user-s-old-group-leaves-and-rejoins-through-the-normal-path
#[tokio::test(flavor = "multi_thread")]
async fn somebody_invited_again_while_still_in_comes_back() {
    let server = TestServer::start().await;
    let (admin, _old_phone) = lobby_with_bob(&server).await;
    let carol = carol_with_her_badge(&admin).await;
    admin.clock.advance(Duration::from_secs(60));
    let invite = admin.client.create_invite("bob").await.check("invite");
    let mut bob = Device::new().await;
    bob.client.register(&invite.payload).await.check("register");
    // The server had his old phone removed when the new one registered.
    let without_bob = [member(&admin), member(&carol)];
    admin.wait_members(&without_bob).await;
    carol.wait_members(&without_bob).await;
    bob.client.start().await.check("start");
    admin
        .wait_until("the new key is accepted", |c| {
            c.accept_identity_key(&user("bob")).is_ok_and(|done| done)
        })
        .await;
    admin
        .client
        .add_user(&user("bob"))
        .await
        .check("the new invite counts");
    bob.wait_event("bob is back", joined).await;
    let now_in = [member(&admin), member(&carol), member(&bob)];
    admin.wait_members(&now_in).await;
    carol.wait_members(&now_in).await;
}

// spec: invite-proof/a-new-device-checks-who-let-it-in
#[test]
fn a_held_lobby_keeps_its_welcome_and_no_more_than_fits() {
    use client::store::invite_proof::{MAX_HELD_BYTES, MAX_HELD_LOBBIES};

    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &client::keystore::MemoryKeyStore::new());
    let kept = |group: &[u8]| store.has_held_envelopes(group).check("held");
    let hold = |group: &[u8], seq: u64| {
        store
            .hold_lobby(group, "akira@chat", b"key", false, seq, b"welcome")
            .check("hold")
    };
    assert!(hold(b"first", 1));
    let half = vec![0; MAX_HELD_BYTES as usize / 2];
    for seq in 2..5 {
        store.hold_envelope(b"more", seq, &half).check("envelope");
    }
    let bytes: i64 = {
        store.hold_envelope(b"small", 5, b"x").check("envelope");
        i64::from(kept(b"small")) + i64::from(kept(b"more"))
    };
    assert_eq!(
        bytes, 2,
        "one half fits, the second does not, a small one does"
    );
    store.hold_envelope(b"late", 6, &half).check("envelope");
    assert!(!kept(b"late"));
    assert!(hold(b"second", 7));
    assert!(
        kept(b"second"),
        "the Welcome is kept when nothing else fits"
    );
    for n in 0..MAX_HELD_LOBBIES as u64 {
        hold(&n.to_be_bytes(), 100 + n);
    }
    assert_eq!(store.held_lobbies().check("held").len(), MAX_HELD_LOBBIES);
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[tokio::test(flavor = "multi_thread")]
async fn each_removal_ends_the_invites_until_then() {
    let mut server = TestServer::start().await;
    let (admin, _first_phone) = lobby_with_bob(&server).await;
    let unused = admin.client.create_invite("bob").await.check("invite");
    let remove = async || {
        admin
            .client
            .remove_user(&user("bob"))
            .await
            .check("remove bob");
        admin.wait_members(&[member(&admin)]).await;
    };
    remove().await;
    // The clock stands still, as if the phone that removed him ran ahead.
    let invite = admin.client.create_invite("bob").await.check("invite");
    assert_ne!(
        invite.code, unused.code,
        "an ended invite is not shown again"
    );
    let mut bob = join(&invite.payload).await;
    admin
        .wait_until("the new key is accepted", |c| {
            c.accept_identity_key(&user("bob")).is_ok_and(|done| done)
        })
        .await;
    admin
        .client
        .add_user(&user("bob"))
        .await
        .check("the new invite counts");
    bob.wait_event("bob is back", joined).await;
    go_offline(&server, &bob).await;
    keep_bob(&server).await;
    remove().await;
    a_later_joiner_keeps_bob_out(&mut server, &admin, &mut bob).await;
}
