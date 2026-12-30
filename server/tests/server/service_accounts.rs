//! service-accounts on the server (change `service-class-referee`): the
//! `[referee_account]` and `[game]` config, the startup reconcile and its audit
//! trail, `Devices.RegisterService`, the identity lookup with the class, and
//! what the server refuses a service account.
//!
//! Cast: the admin (`akira`), Alice and Bob on server `chat`
//! (crate::support::messaging::World), and the service account `referee`.

use ed25519_dalek::SigningKey;
use protocol::service_accounts::fingerprint;
use server::runtime::Config;
use tonic::Code;

use crate::support::clients::{TestDevice, new_key};
use crate::support::harness::{TestServer, authed};
use crate::support::messaging::{Stream, World, commit_envelope_in, offline, reconnect, world_on};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{
    Check, config_text, pb, referee_account_config, register_service, server_external_sender,
};

const REFEREE: &str = "referee";
const NAMED: &[u8] = b"weekend-named-gr";

fn config(extra: &str) -> Result<Config, server::runtime::ConfigError> {
    Config::from_toml(
        &format!("{}\n{extra}\n", config_text()),
        std::path::Path::new("/tmp"),
    )
}

/// The audit rows: (event, old fingerprint, new fingerprint), oldest first.
async fn audit(server: &TestServer) -> Vec<(String, Option<String>, Option<String>)> {
    server
        .query(|db| {
            let mut stmt = db.prepare(
                "SELECT event, old_fingerprint, new_fingerprint FROM service_account_audit
                 WHERE username = 'referee' ORDER BY id",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
        .await
}

fn fp(identity: &SigningKey) -> String {
    fingerprint(&identity.verifying_key().to_bytes())
}

/// A World on a server that holds the service account `referee` with
/// `identity`'s key.
async fn referee_world(identity: &SigningKey) -> World {
    world_on(TestServer::start_with_config(&referee_account_config(REFEREE, identity)).await).await
}

/// The referee's device, registered and authenticated, with game-capable
/// KeyPackages uploaded.
async fn register_referee(w: &World, identity: &SigningKey) -> TestDevice {
    let mut device = TestDevice::new(REFEREE, identity);
    register_service(&w.conn, identity, &device)
        .await
        .check("RegisterService");
    device.authenticate(&w.conn).await;
    device.upload_game_key_packages(&w.conn, 5).await;
    device
}

// spec: service-accounts/the-referee-lives-on-its-own-game-server
#[test]
fn a_server_offers_only_a_referee_on_another_server() {
    let identity = new_key();
    let account = referee_account_config(REFEREE, &identity);

    let offered = config("[game]\nreferee = \"referee@game\"\n").check("offered referee");
    assert_eq!(offered.game.referee.as_deref(), Some("referee@game"));
    assert_eq!(offered.game.referee_parts(), Some(("referee", "game")));

    let own = config("[game]\nreferee = \"referee@chat\"\n").err();
    assert_eq!(own.check("own server").field(), Some("game.referee"));

    let both = config(&format!("{account}\n[game]\nreferee = \"referee@game\"\n")).err();
    assert_eq!(both.check("both sections").field(), Some("game.referee"));

    let holder = config(&account).check("the game server's config");
    assert_eq!(holder.game.referee, None);
    assert_eq!(
        holder.referee_account.check("referee account").username,
        REFEREE
    );
}

// spec: service-accounts/service-account-is-provisioned-from-host-config
// spec: device-identity/usernames-are-unique-across-account-classes
#[test]
fn a_malformed_referee_account_is_refused() {
    let bad_key =
        config("[referee_account]\nusername = \"referee\"\nidentity_public_key = \"00\"\n");
    assert_eq!(
        bad_key.err().check("short key").field(),
        Some("referee_account.identity_public_key")
    );
    let admin = config(&referee_account_config("akira", &new_key())).err();
    assert_eq!(
        admin.check("the admin's username").field(),
        Some("referee_account.username")
    );
}

// spec: service-accounts/service-account-changes-are-audited
// spec: service-accounts/service-account-is-provisioned-from-host-config
// spec: service-accounts/rotating-or-revoking-the-service-key
#[tokio::test]
async fn provisioning_rotation_and_revocation_leave_an_append_only_trail() {
    let first = new_key();
    let mut server = TestServer::start_with_config(&referee_account_config(REFEREE, &first)).await;
    let (users, class): (i64, String) = server
        .query(|db| {
            db.query_row(
                "SELECT (SELECT count(*) FROM users WHERE username = 'referee'),
                        (SELECT class FROM service_accounts WHERE username = 'referee')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await;
    assert_eq!((users, class.as_str()), (0, "referee"));
    assert_eq!(
        audit(&server).await,
        vec![("provisioned".into(), None, Some(fp(&first)))]
    );

    let second = new_key();
    server
        .restart_with_config(&referee_account_config(REFEREE, &second))
        .await
        .check("restart with a rotated key");
    server.restart().await;
    server
        .restart_with_config("")
        .await
        .check("restart without the section");
    assert_eq!(
        audit(&server).await,
        vec![
            ("provisioned".into(), None, Some(fp(&first))),
            ("key_rotated".into(), Some(fp(&first)), Some(fp(&second))),
            ("revoked".into(), Some(fp(&second)), None),
        ],
        "one row per change, none for an unchanged restart"
    );

    let changed: Result<usize, _> = server
        .state
        .store
        .call(|db| Ok(db.execute("UPDATE service_account_audit SET event = 'revoked'", [])))
        .await
        .check("store");
    assert!(changed.is_err(), "an audit row is never updated");
    let deleted: Result<usize, _> = server
        .state
        .store
        .call(|db| Ok(db.execute("DELETE FROM service_account_audit", [])))
        .await
        .check("store");
    assert!(deleted.is_err(), "an audit row is never deleted");

    let reused = server
        .restart_with_config(&referee_account_config(REFEREE, &first))
        .await;
    assert!(
        reused.is_err(),
        "a revoked service username is never reused"
    );
}

// spec: service-accounts/a-server-holds-at-most-one-service-account
// spec: device-identity/usernames-are-unique-across-account-classes
#[tokio::test]
async fn a_username_names_one_account_only() {
    let mut w = world_on(TestServer::start().await).await;
    let taken = w
        .server
        .restart_with_config(&referee_account_config("bob", &new_key()))
        .await;
    assert!(
        taken.is_err(),
        "a user's username is never the service account's"
    );

    w.server
        .restart_with_config(&referee_account_config(REFEREE, &new_key()))
        .await
        .check("provision referee");
    let second = w
        .server
        .restart_with_config(&referee_account_config("umpire", &new_key()))
        .await;
    assert!(second.is_err(), "a second service account is refused");

    w.server
        .restart_with_config(&referee_account_config(REFEREE, &new_key()))
        .await
        .check("restart");
    let orphan: Result<usize, _> = w
        .server
        .state
        .store
        .call(|db| {
            Ok(db.execute(
                "INSERT INTO devices (device_id, username, auth_public_key,
                     mls_signature_public_key, certificate, certificate_signature, created_at)
                 VALUES (zeroblob(16), 'nobody', x'', x'', x'', x'', 0)",
                [],
            ))
        })
        .await
        .check("store");
    assert!(orphan.is_err(), "a device names an existing account");
    let user: Result<usize, _> = w
        .server
        .state
        .store
        .call(|db| {
            Ok(db.execute(
                "INSERT INTO users (username, identity_public_key, created_at)
                 VALUES ('referee', x'00', 0)",
                [],
            ))
        })
        .await
        .check("store");
    assert!(user.is_err(), "the service username is never a user's");
}

// spec: service-accounts/service-device-registers-without-an-invite
// spec: group-membership/automatic-add-of-new-users
// spec: service-accounts/service-account-changes-are-audited
#[tokio::test]
async fn the_referee_registers_and_is_never_announced_for_the_lobby() {
    let identity = new_key();
    let mut w = referee_world(&identity).await;

    let mallory = new_key();
    let forged = TestDevice::new(REFEREE, &mallory);
    let refused = register_service(&w.conn, &mallory, &forged).await.err();
    assert_eq!(refused.check("Mallory").code(), Code::PermissionDenied);

    let referee = register_referee(&w, &identity).await;
    w.admin_stream.assert_no_join_notice().await;
    let replay = register_service(&w.conn, &identity, &referee).await.err();
    assert_eq!(replay.check("replay").code(), Code::AlreadyExists);

    let mut replacement = TestDevice::new(REFEREE, &identity);
    register_service(&w.conn, &identity, &replacement)
        .await
        .check("RegisterService again");
    replacement.authenticate(&w.conn).await;
    let old = referee;
    let stale = old
        .try_authenticate_with(&w.conn, &w.conn.exporter)
        .await
        .err();
    assert_eq!(stale.check("old device").code(), Code::PermissionDenied);

    let events: Vec<String> = audit(&w.server)
        .await
        .into_iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(
        events,
        ["provisioned", "device_registered", "device_replaced"]
    );
}

// spec: key-directory/identity-key-lookup
#[tokio::test]
async fn identity_lookup_serves_the_referee_with_its_class() {
    let identity = new_key();
    let w = referee_world(&identity).await;
    let referee = register_referee(&w, &identity).await;
    let referee_id = pb::UserId {
        username: REFEREE.into(),
        server_id: "chat".into(),
    };
    let keys = w
        .conn
        .keys()
        .get_identity_keys(authed(
            w.laptop.token(),
            pb::GetIdentityKeysRequest {
                user_ids: vec![w.alice.pb_user_id(), referee_id.clone()],
            },
        ))
        .await
        .check("GetIdentityKeys")
        .into_inner()
        .keys;
    let classes: Vec<i32> = keys.iter().map(|key| key.account_class).collect();
    assert_eq!(
        classes,
        [
            pb::AccountClass::User as i32,
            pb::AccountClass::Referee as i32
        ]
    );
    assert_eq!(
        keys[1].identity_public_key,
        identity.verifying_key().to_bytes()
    );

    let fetched = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            referee.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(referee_id),
                device_ids: vec![],
                group_id: Vec::new(),
            },
        ))
        .await
        .check("FetchKeyPackages")
        .into_inner();
    assert_eq!(fetched.account_class, pb::AccountClass::Referee as i32);
    assert_eq!(fetched.devices.len(), 1);
}

fn is_refused<T: std::fmt::Debug>(result: Result<T, tonic::Status>, what: &str) {
    let status = result.err().check(what);
    assert_eq!(
        status.code(),
        Code::FailedPrecondition,
        "{what}: {status:?}"
    );
}

// spec: service-accounts/server-refuses-service-accounts-outside-game-play
// spec: device-identity/usernames-are-unique-across-account-classes
// spec: direct-messages/no-dm-with-a-service-account
#[tokio::test]
async fn the_server_refuses_the_service_account_everything_but_game_play() {
    let identity = new_key();
    let w = referee_world(&identity).await;
    let referee = register_referee(&w, &identity).await;
    let referee_id = pb::UserId {
        username: REFEREE.into(),
        server_id: "chat".into(),
    };
    let (admin, conn) = (&w.admin, &w.conn);

    let invite = conn
        .admin()
        .create_invite(authed(
            admin.token(),
            pb::CreateInviteRequest {
                username: REFEREE.into(),
                challenge_question: String::new(),
                ..Default::default()
            },
        ))
        .await;
    is_refused(invite, "CreateInvite for the service username");
    let remove = conn
        .admin()
        .remove_user(authed(
            admin.token(),
            pb::RemoveUserRequest {
                user_id: Some(referee_id.clone()),
            },
        ))
        .await;
    is_refused(remove, "RemoveUser of the service account");
    let dm_with = conn
        .dms()
        .create_dm(authed(
            w.laptop.token(),
            pb::CreateDmRequest {
                peer: Some(referee_id),
                ..Default::default()
            },
        ))
        .await;
    is_refused(dm_with, "CreateDm naming the service account");

    let token = referee.token();
    let link = conn
        .devices()
        .link_device(authed(
            token,
            pb::LinkDeviceRequest {
                certificate: Some(TestDevice::new(REFEREE, &identity).certificate),
            },
        ))
        .await;
    is_refused(link, "LinkDevice");
    let push = conn
        .devices()
        .update_push_token(authed(
            token,
            pb::UpdatePushTokenRequest { push_token: None },
        ))
        .await;
    is_refused(push, "UpdatePushToken");
    let delete = conn
        .devices()
        .delete_account(authed(token, pb::DeleteAccountRequest {}))
        .await;
    is_refused(delete, "DeleteAccount");
    let list = conn
        .admin()
        .list_admins(authed(token, pb::ListAdminsRequest {}))
        .await;
    is_refused(list, "an Admin RPC");
    let dm_by = conn
        .dms()
        .create_dm(authed(
            token,
            pb::CreateDmRequest {
                peer: Some(w.alice.pb_user_id()),
                ..Default::default()
            },
        ))
        .await;
    is_refused(dm_by, "CreateDm by the service account");

    let me = conn
        .devices()
        .get_self(authed(token, pb::GetSelfRequest {}))
        .await
        .check("GetSelf")
        .into_inner();
    assert!(!me.is_admin && !me.is_server_admin);
    assert_eq!(me.referee, None, "the holder of the referee offers none");
}

// spec: service-accounts/rotating-or-revoking-the-service-key
// spec: service-accounts/a-compromised-referee-key-stays-inside-game-groups
#[tokio::test]
async fn a_rotated_key_revokes_the_referee_and_its_groups_get_the_server_remove() {
    let identity = new_key();
    let mut w = referee_world(&identity).await;
    let referee = register_referee(&w, &identity).await;
    let mut referee_stream = Stream::open(&w.conn, &referee).await;

    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(NAMED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
    let mut keys = w.conn.keys();
    let key_package = keys.fetch_key_packages(authed(
        w.admin.token(),
        pb::FetchKeyPackagesRequest {
            user_id: Some(pb::UserId {
                username: REFEREE.into(),
                server_id: "chat".into(),
            }),
            device_ids: vec![],
            group_id: NAMED.to_vec(),
        },
    ));
    let key_packages: Vec<Vec<u8>> = key_package
        .await
        .check("fetch the referee")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect();
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&key_packages);
    w.admin_stream
        .accepted(commit_envelope_in(
            NAMED,
            epoch,
            commit,
            Some((welcome, &[&referee])),
        ))
        .await;
    w.admin.confirm();
    let welcome = loop {
        if let Out::Envelope(envelope) = referee_stream.next().await {
            break envelope;
        }
    };
    assert_eq!(welcome.kind, Kind::Welcome as i32);
    let _ = offline(&w.conn, &referee).await;

    w.server
        .restart_with_config(&referee_account_config(REFEREE, &new_key()))
        .await
        .check("restart with a rotated key");
    let conn = w.server.connect().await;
    let revoked = referee
        .try_authenticate_with(&conn, &conn.exporter)
        .await
        .err();
    assert_eq!(
        revoked.check("old key's device").code(),
        Code::PermissionDenied
    );

    let mut admin_stream = reconnect(&conn, &mut w.admin).await;
    let proposal = admin_stream.envelope().await;
    assert_eq!(proposal.kind, Kind::Proposal as i32);
    assert_eq!(
        proposal.group_id, NAMED,
        "the server Removes the referee's leaf"
    );
    assert!(proposal.sender.is_none());
}
