//! invite-proof on the server: what an authorized invite stores, who a newcomer
//! is offered to, and which commit a proof buys.
//!
//! Cast: the owner Akira, Alice (an ordinary lobby member), Bob (invited) and
//! Eve (a stranger). Some tests play a dishonest host by writing to the
//! database directly.

use std::convert::Infallible;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    Capabilities, Extension, ExtensionType, Extensions, GroupContext, GroupId, KeyPackage,
    MlsGroup, PURE_PLAINTEXT_WIRE_FORMAT_POLICY, RequiredCapabilitiesExtension, UnknownExtension,
};
use openmls_traits::signatures::Signer as _;
use protocol::group_membership::{ADMIN_EXTENSION_TYPE, admin_extension_data};
use protocol::invite_proof::{
    INVITER_LIST_EXTENSION_TYPE, InviteAuthorization, InviteClaim, InviteProof, InviteSecret,
    InviterList, SignedAuthorization, SignedClaim,
};
use protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;

use crate::support::clients::{CIPHERSUITE, TestDevice, TestUser, external_sender, random32};
use crate::support::harness::{Conn, TestServer, authed};
use crate::support::messaging::{
    GROUP_ID, Stream, add_over_stream, commit_envelope, fetch, offline, receive, wait_offline,
};
use crate::support::{Check, bootstrap_admin, pb, register, server_external_sender};

const WEEK_MS: u64 = 7 * 24 * 3600 * 1000;

fn capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(INVITER_LIST_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

fn key_package(device: &TestDevice) -> Vec<u8> {
    KeyPackage::builder()
        .leaf_node_capabilities(capabilities())
        .build(
            CIPHERSUITE,
            &device.provider,
            &device.signer,
            device.credential_with_key(),
        )
        .check("KeyPackage")
        .key_package()
        .tls_serialize_detached()
        .check("KeyPackage bytes")
}

async fn upload(conn: &Conn, device: &TestDevice) {
    conn.keys()
        .upload_key_packages(authed(
            device.token(),
            pb::UploadKeyPackagesRequest {
                key_packages: (0..10).map(|_| key_package(device)).collect(),
                last_resort_key_package: key_package(device),
            },
        ))
        .await
        .check("UploadKeyPackages");
}

struct Lobby {
    server: TestServer,
    conn: Conn,
    owner: TestDevice,
    owner_stream: Stream,
    alice: TestDevice,
    alice_stream: Stream,
}

/// The owner and Alice in the lobby, both with an app that knows invite proofs.
async fn lobby() -> Lobby {
    let server = TestServer::start_with_config("[limits]\noffer_interval = 1\n").await;
    let conn = server.connect().await;
    let (_, mut owner) = bootstrap_admin(&server, &conn).await;
    let sender = external_sender(&server_external_sender(&conn).await);
    let extensions: Extensions<GroupContext> = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![sender]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(&["akira@chat"])),
        ),
    ])
    .check("extensions");
    owner.group = Some(
        MlsGroup::builder()
            .with_group_id(GroupId::from_slice(GROUP_ID))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(capabilities())
            .with_group_context_extensions(extensions)
            .build(&owner.provider, &owner.signer, owner.credential_with_key())
            .check("MlsGroup"),
    );
    conn.admin()
        .create_group(authed(owner.token(), owner.public_state()))
        .await
        .check("CreateGroup");
    upload(&conn, &owner).await;

    let alice_user = TestUser::new("alice");
    let mut alice = alice_user.new_device();
    let code = crate::support::create_invite(&conn, &owner, "alice")
        .await
        .invite
        .check("invite")
        .code;
    register(&conn, &code, &alice_user, &alice)
        .await
        .check("Register");
    alice.authenticate(&conn).await;
    upload(&conn, &alice).await;
    let mut owner_stream = Stream::open(&conn, &owner).await;
    let mut alice_stream = Stream::open(&conn, &alice).await;
    let packages = fetch(&conn, &owner, &alice_user).await;
    add_over_stream(
        &mut owner,
        &mut owner_stream,
        &packages,
        &mut [],
        &mut [(&mut alice, &mut alice_stream)],
    )
    .await;
    owner_stream.sync().await;
    alice_stream.sync().await;
    owner_stream.forget_join_notices();
    Lobby {
        server,
        conn,
        owner,
        owner_stream,
        alice,
        alice_stream,
    }
}

impl Lobby {
    /// The owner commits an inviter list of `inviters`.
    async fn set_inviters(&mut self, inviters: &[&str]) {
        let epoch = self.owner.epoch();
        let group = self.owner.group.as_mut().check("group");
        let mut extensions = group.extensions().clone();
        extensions
            .add_or_replace(Extension::Unknown(
                INVITER_LIST_EXTENSION_TYPE,
                UnknownExtension(
                    InviterList {
                        inviters: inviters.iter().map(ToString::to_string).collect(),
                        ..Default::default()
                    }
                    .encode(),
                ),
            ))
            .check("inviter list");
        extensions
            .add_or_replace(Extension::RequiredCapabilities(
                RequiredCapabilitiesExtension::new(
                    &[
                        ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
                        ExtensionType::Unknown(INVITER_LIST_EXTENSION_TYPE),
                    ],
                    &[],
                    &[],
                ),
            ))
            .check("required capabilities");
        let (commit, _, _) = group
            .update_group_context_extensions(&self.owner.provider, extensions, &self.owner.signer)
            .check("inviter list commit");
        let commit = crate::support::clients::wire(&commit);
        self.owner_stream
            .accepted(commit_envelope(epoch, commit, None))
            .await;
        self.owner.confirm();
        receive(&mut self.alice_stream, &mut self.alice).await;
    }

    fn now(&self) -> u64 {
        self.server
            .clock_now()
            .duration_since(std::time::UNIX_EPOCH)
            .check("clock")
            .as_millis() as u64
    }

    /// The owner's authorization for `username`, signed by `signer`.
    fn authorize(&self, username: &str, secret: &InviteSecret, signer: &TestDevice) -> Vec<u8> {
        let fields = InviteAuthorization {
            server_id: "chat".into(),
            lobby_group_id: GROUP_ID.to_vec(),
            inviter: "akira@chat".into(),
            inviter_device_id: self.owner.device_id,
            invited: format!("{username}@chat"),
            invite_public_key: secret.invite_public_key(),
            created_at: self.now(),
            expires_at: self.now() + WEEK_MS,
        };
        SignedAuthorization::sign(fields, |input| {
            let signature = signer.signer.sign(input).check("sign");
            Ok::<_, Infallible>(signature.try_into().check("64 bytes"))
        })
        .check("authorization")
        .to_bytes()
    }

    async fn create(
        &self,
        username: &str,
        secret: &InviteSecret,
        authorization: Vec<u8>,
        replace: bool,
    ) -> Result<pb::CreateInviteResponse, tonic::Status> {
        self.conn
            .admin()
            .create_invite(authed(
                self.owner.token(),
                pb::CreateInviteRequest {
                    username: username.to_owned(),
                    code: secret.code(),
                    authorization,
                    replace,
                    ..Default::default()
                },
            ))
            .await
            .map(tonic::Response::into_inner)
    }

    async fn get_invite(&self, code: &str) -> Result<pb::GetInviteResponse, tonic::Status> {
        self.conn
            .devices()
            .get_invite(pb::GetInviteRequest {
                invite_code: code.to_owned(),
            })
            .await
            .map(tonic::Response::into_inner)
    }

    /// Signs up `user` with `secret` and `claim_secret`'s claim, and uploads its
    /// KeyPackages, which makes it wait for its first add.
    async fn join(&self, user: &TestUser, secret: &InviteSecret) -> TestDevice {
        let mut device = user.new_device();
        let authorization = self
            .get_invite(&secret.code())
            .await
            .check("GetInvite")
            .authorization;
        let claim = SignedClaim::sign(
            InviteClaim {
                authorization_digest: SignedAuthorization::parse(&authorization)
                    .check("authorization")
                    .digest(),
                user: user.user_id(),
                identity_public_key: user.identity.verifying_key().to_bytes(),
                device_id: device.device_id,
            },
            secret,
        );
        self.conn
            .devices()
            .register(pb::RegisterRequest {
                invite_code: secret.code(),
                identity_public_key: user.identity_public_key(),
                certificate: Some(device.certificate.clone()),
                claim: claim.to_bytes(),
            })
            .await
            .check("Register");
        device.authenticate(&self.conn).await;
        upload(&self.conn, &device).await;
        device
    }

    /// Akira invites Bob, and Bob signs up.
    async fn bob_joins(&self) -> (TestUser, TestDevice) {
        let secret = new_secret();
        let authorization = self.authorize("bob", &secret, &self.owner);
        self.create("bob", &secret, authorization, false)
            .await
            .check("CreateInvite");
        let bob = TestUser::new("bob");
        let phone = self.join(&bob, &secret).await;
        (bob, phone)
    }

    /// How many users the server keeps records of `bob` for.
    async fn kept_records(&self) -> i64 {
        self.server
            .query(|conn| {
                conn.query_row(
                    "SELECT count(*) FROM users WHERE username = 'bob'
                       AND (invite_claim IS NOT NULL OR invite_authorization IS NOT NULL)",
                    [],
                    |row| row.get(0),
                )
            })
            .await
    }

    async fn owner_leaves(&mut self) {
        self.owner_stream = offline(&self.conn, &self.owner).await;
        wait_offline(&self.server, &self.owner).await;
    }
}

fn new_secret() -> InviteSecret {
    InviteSecret::from_bytes(random32()[..16].try_into().check("16 bytes"))
}

fn proof_in(notice: &pb::JoinNotice) -> Vec<u8> {
    InviteProof {
        authorization: SignedAuthorization::parse(&notice.authorization).check("authorization"),
        claim: SignedClaim::parse(&notice.claim).check("claim"),
    }
    .to_bytes()
}

fn is_policy(rejected: &pb::send_result::Rejected) -> bool {
    rejected.reason == pb::RejectionReason::PolicyViolation as i32
}

// spec: invite-proof/any-member-s-device-lets-in-an-invited-person
#[tokio::test]
async fn a_member_lets_bob_in_while_the_owner_is_away() {
    let mut w = lobby().await;
    w.set_inviters(&[]).await;
    w.owner_leaves().await;
    let (bob, mut phone) = w.bob_joins().await;

    let notice = w.alice_stream.join_notice().await;
    assert_eq!(notice.device.as_ref(), Some(&phone.device_ref()));
    let mut phone_stream = Stream::open(&w.conn, &phone).await;
    let packages = fetch(&w.conn, &w.alice, &bob).await;
    let epoch = w.alice.epoch();
    w.alice
        .group
        .as_mut()
        .check("group")
        .set_aad(proof_in(&notice));
    let (commit, welcome) = w.alice.add(&packages);
    w.alice_stream
        .accepted(commit_envelope(epoch, commit, Some((welcome, &[&phone]))))
        .await;
    w.alice.confirm();
    receive(&mut phone_stream, &mut phone).await;
    assert_eq!(phone.epoch(), w.alice.epoch());

    let text = phone.message(b"hello");
    assert_eq!(w.alice.read_message(&text), b"hello");
}

// spec: group-membership/commit-authority
#[tokio::test]
async fn a_member_adds_nobody_without_a_proof() {
    let mut w = lobby().await;
    w.set_inviters(&[]).await;
    let (bob, phone) = w.bob_joins().await;
    let packages = fetch(&w.conn, &w.alice, &bob).await;
    let epoch = w.alice.epoch();
    let (commit, welcome) = w.alice.add(&packages);
    let rejected = w
        .alice_stream
        .rejected(commit_envelope(epoch, commit, Some((welcome, &[&phone]))))
        .await;
    assert!(is_policy(&rejected), "{rejected:?}");
}

// spec: group-membership/commit-authority
#[tokio::test]
async fn a_proof_is_worth_nothing_before_the_list_is_set() {
    let mut w = lobby().await;
    let (bob, phone) = w.bob_joins().await;
    let notice = w.owner_stream.join_notice().await;
    w.alice_stream.assert_no_join_notice().await;
    let packages = fetch(&w.conn, &w.alice, &bob).await;
    let epoch = w.alice.epoch();
    w.alice
        .group
        .as_mut()
        .check("group")
        .set_aad(proof_in(&notice));
    let (commit, welcome) = w.alice.add(&packages);
    let rejected = w
        .alice_stream
        .rejected(commit_envelope(epoch, commit, Some((welcome, &[&phone]))))
        .await;
    assert!(is_policy(&rejected), "{rejected:?}");
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[tokio::test]
async fn an_invite_the_host_made_up_lets_nobody_in() {
    let mut w = lobby().await;
    w.set_inviters(&[]).await;
    w.owner_leaves().await;
    let secret = new_secret();
    let stranger = TestUser::new("eve").new_device();
    let authorization = w.authorize("eve", &secret, &stranger);
    let (code, expires) = (secret.code(), (w.now() + WEEK_MS) as i64);
    w.server
        .query(move |conn| {
            conn.execute(
                "INSERT INTO invites (code, username, created_at, expires_at, authorization)
                 VALUES (?1, 'eve', 0, ?2, ?3)",
                rusqlite::params![code, expires, authorization],
            )
        })
        .await;
    let eve = TestUser::new("eve");
    let phone = w.join(&eve, &secret).await;

    let notice = w.alice_stream.join_notice().await;
    let packages = fetch(&w.conn, &w.alice, &eve).await;
    let epoch = w.alice.epoch();
    w.alice
        .group
        .as_mut()
        .check("group")
        .set_aad(proof_in(&notice));
    let (commit, welcome) = w.alice.add(&packages);
    let rejected = w
        .alice_stream
        .rejected(commit_envelope(epoch, commit, Some((welcome, &[&phone]))))
        .await;
    assert!(is_policy(&rejected), "{rejected:?}");
}

// spec: invite-proof/any-member-s-device-lets-in-an-invited-person
#[tokio::test]
async fn a_newcomer_is_offered_to_one_device_at_a_time() {
    let mut w = lobby().await;
    w.set_inviters(&[]).await;
    let started = tokio::time::Instant::now();
    let (_, phone) = w.bob_joins().await;
    let first = w.owner_stream.join_notice().await;
    assert_eq!(first.device.as_ref(), Some(&phone.device_ref()));
    let second = w.alice_stream.join_notice().await;
    assert_eq!(second, first);
    assert!(started.elapsed() >= Duration::from_secs(1));
    w.owner_stream.assert_no_join_notice().await;
}

// spec: invite-proof/any-member-s-device-lets-in-an-invited-person
#[tokio::test]
async fn the_first_member_to_connect_hears_of_a_newcomer() {
    let mut w = lobby().await;
    w.set_inviters(&[]).await;
    w.owner_leaves().await;
    w.alice_stream = offline(&w.conn, &w.alice).await;
    wait_offline(&w.server, &w.alice).await;
    let (_, phone) = w.bob_joins().await;
    w.alice_stream = Stream::open(&w.conn, &w.alice).await;
    let notice = w.alice_stream.join_notice().await;
    assert_eq!(notice.device.as_ref(), Some(&phone.device_ref()));
}

// spec: invite-proof/invites-are-authorized-by-an-admin-s-device
#[tokio::test]
async fn an_authorized_invite_is_stored_as_signed_and_not_replaced_unasked() {
    let w = lobby().await;
    let (first, second) = (new_secret(), new_secret());
    let authorization = w.authorize("bob", &first, &w.owner);
    let created = w
        .create("bob", &first, authorization.clone(), false)
        .await
        .check("CreateInvite");
    assert_eq!(created.invite.check("invite").code, first.code());
    let payload = created.payload.check("payload");
    assert!(payload.invite_secret.is_empty() && payload.owner.is_none());

    let served = w.get_invite(&first.code()).await.check("GetInvite");
    assert_eq!(served.authorization, authorization);
    assert_eq!(served.owner.check("owner").username, "akira");
    assert_eq!(served.owner_identity_public_key.len(), 32);

    let again = w.create("bob", &first, authorization, false).await;
    assert_eq!(
        again.check("the same invite").invite.check("invite").code,
        first.code()
    );
    let other = w.authorize("bob", &second, &w.owner);
    let refused = w.create("bob", &second, other.clone(), false).await;
    assert_eq!(refused.unwrap_err().code(), tonic::Code::AlreadyExists);
    w.create("bob", &second, other, true)
        .await
        .check("replacing");
    let gone = w.get_invite(&first.code()).await;
    assert_eq!(gone.unwrap_err().code(), tonic::Code::NotFound);
    assert!(w.get_invite(&second.code()).await.is_ok());
}

// spec: invite-proof/invites-are-authorized-by-an-admin-s-device
#[tokio::test]
async fn an_authorization_for_something_else_is_refused() {
    let w = lobby().await;
    let secret = new_secret();
    let for_eve = w.authorize("eve", &secret, &w.owner);
    let refused = w.create("bob", &secret, for_eve, false).await;
    assert_eq!(refused.unwrap_err().code(), tonic::Code::PermissionDenied);
    let garbage = w.create("bob", &secret, vec![1; 40], false).await;
    assert_eq!(garbage.unwrap_err().code(), tonic::Code::InvalidArgument);
}

// spec: invite-proof/the-joining-device-proves-it-holds-the-invite
#[tokio::test]
async fn the_records_go_when_the_user_is_removed() {
    let w = lobby().await;
    let (bob, _) = w.bob_joins().await;
    assert_eq!(w.kept_records().await, 1);
    w.conn
        .admin()
        .remove_user(authed(
            w.owner.token(),
            pb::RemoveUserRequest {
                user_id: Some(bob.pb_user_id()),
            },
        ))
        .await
        .check("RemoveUser");
    assert_eq!(w.kept_records().await, 0);
}

// spec: invite-proof/the-joining-device-proves-it-holds-the-invite
#[tokio::test]
async fn an_oversized_claim_is_refused() {
    let w = lobby().await;
    let user = TestUser {
        username: "bob".into(),
        identity: SigningKey::from_bytes(&random32()),
    };
    let device = user.new_device();
    let refused = w
        .conn
        .devices()
        .register(pb::RegisterRequest {
            invite_code: new_secret().code(),
            identity_public_key: user.identity_public_key(),
            certificate: Some(device.certificate.clone()),
            claim: vec![0; MAX_APPLICATION_CIPHERTEXT_BYTES],
        })
        .await;
    assert_eq!(refused.unwrap_err().code(), tonic::Code::InvalidArgument);
}
