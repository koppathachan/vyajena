//! server-runtime: Rotation statement in the certificate, Rotation commands;
//! wire-transport: Rotation readiness report; device-identity: Invites (change
//! `tls-key-rotation`). The key-folder rules run on temp folders without a
//! server; one in-process flow covers the readiness report, the invite and the
//! certificate, and one flow runs the real binary through prepare, sign and
//! commit.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use protocol::wire_transport::{RotationExtensions, encode_chain, rotation_extensions};
use server::runtime::rotation::{
    self, AuthorityKey, Readiness, RotateError, StatusEntry, StatusReport, Subject,
    device_readiness, link_readiness,
};
use server::runtime::server_keys::{
    NEXT_TLS_KEY_FILE, ROTATION_AUTHORITY_FILE, ROTATION_CHAIN_FILE, TLS_KEY_FILE, hex,
};
use server::runtime::{Config, KeyError, ServerKeys};
use sha2::{Digest, Sha256};

use crate::support::binary::Home;
use crate::support::harness::TestServer;
use crate::support::{Check, bootstrap_admin, create_invite, register, tls_client};

fn authority(n: u8) -> AuthorityKey {
    AuthorityKey::from_seed([n; 32])
}

/// A key folder (mode 0700) holding `authority`'s public half, as deploy
/// installs it.
fn install_authority(key_dir: &Path, authority: &AuthorityKey) {
    if !key_dir.is_dir() {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(key_dir)
            .check("key folder");
    }
    std::fs::write(
        key_dir.join(ROTATION_AUTHORITY_FILE),
        format!("{}\n", hex(&authority.public())),
    )
    .check("authority file");
}

/// Prepare, sign with `authority` and commit: one rotation of the key folder.
fn rotate(key_dir: &Path, authority: &AuthorityKey) -> rotation::Committed {
    let prepared = rotation::prepare(key_dir, "chat").check("prepare");
    let statement = authority
        .sign("chat", prepared.seq, prepared.spki_sha256, None)
        .check("sign");
    rotation::commit(key_dir, "chat", &statement.encode()).check("commit")
}

fn folder_with_authority() -> (tempfile::TempDir, std::path::PathBuf, AuthorityKey) {
    let tmp = tempfile::tempdir().check("temp dir");
    let key_dir = tmp.path().join("keys");
    let owner = authority(1);
    install_authority(&key_dir, &owner);
    (tmp, key_dir, owner)
}

// spec: server-runtime/first-start
// spec: server-runtime/rotation-statement-in-the-certificate
#[test]
fn an_installed_authority_keeps_the_pin_and_holds_no_statement() {
    let (_tmp, key_dir, owner) = folder_with_authority();
    let first = ServerKeys::load_or_create(&key_dir).check("first start");
    let again = ServerKeys::load_or_create(&key_dir).check("restart");
    assert_eq!(first.tls_spki_sha256(), again.tls_spki_sha256());
    let rotation = again.rotation().check("rotation");
    assert!(rotation.chain.is_empty());
    assert_eq!(again.rotation_authority(), Some(owner.public()));
    assert!(!key_dir.join(ROTATION_CHAIN_FILE).exists());
}

// spec: server-runtime/rotation-commands
#[test]
fn commit_swaps_in_the_prepared_key_and_removes_the_old_one() {
    let (_tmp, key_dir, owner) = folder_with_authority();
    let before = ServerKeys::load_or_create(&key_dir).check("first start");
    let old_pem = std::fs::read(key_dir.join(TLS_KEY_FILE)).check("old key");
    let prepared = rotation::prepare(&key_dir, "chat").check("prepare");
    assert_eq!(prepared.seq, 1);
    let next = key_dir.join(NEXT_TLS_KEY_FILE);
    assert_eq!(
        std::fs::metadata(&next).check("next").permissions().mode() & 0o777,
        0o600
    );
    let statement = owner
        .sign("chat", 1, prepared.spki_sha256, None)
        .check("sign");
    let committed = rotation::commit(&key_dir, "chat", &statement.encode()).check("commit");
    assert_eq!(committed.spki_sha256, prepared.spki_sha256);
    assert!(!next.exists(), "the prepared key is now tls_key.pem");
    assert_ne!(
        std::fs::read(key_dir.join(TLS_KEY_FILE)).check("key"),
        old_pem,
        "the old private key is gone"
    );
    let after = ServerKeys::load_or_create(&key_dir).check("restart");
    assert_eq!(after.tls_spki_sha256(), prepared.spki_sha256);
    assert_ne!(after.tls_spki_sha256(), before.tls_spki_sha256());
    assert_eq!(after.rotation().check("rotation").last_seq(), 1);

    // Sequence numbers go on; the chain keeps only the latest statement.
    let second = rotate(&key_dir, &owner);
    assert_eq!(second.seq, 2);
    let keys = ServerKeys::load_or_create(&key_dir).check("restart");
    assert_eq!(keys.rotation().check("rotation").chain.len(), 1);
}

// spec: server-runtime/rotation-commands
#[test]
fn commit_refuses_a_wrong_statement_and_leaves_the_key() {
    let (_tmp, key_dir, owner) = folder_with_authority();
    let before = ServerKeys::load_or_create(&key_dir).check("first start");
    let prepared = rotation::prepare(&key_dir, "chat").check("prepare");
    let wrong = [
        authority(9)
            .sign("chat", 1, prepared.spki_sha256, None)
            .check("sign"),
        owner
            .sign("chat", 2, prepared.spki_sha256, None)
            .check("sign"),
        owner
            .sign("review", 1, prepared.spki_sha256, None)
            .check("sign"),
        owner.sign("chat", 1, [7; 32], None).check("sign"),
    ];
    for statement in wrong {
        let refused = rotation::commit(&key_dir, "chat", &statement.encode());
        assert!(
            matches!(refused, Err(RotateError::Statement(_))),
            "{refused:?}"
        );
    }
    assert!(matches!(
        rotation::commit(&key_dir, "chat", b"garbage"),
        Err(RotateError::Undecodable(_))
    ));
    let after = ServerKeys::load_or_create(&key_dir).check("restart");
    assert_eq!(after.tls_spki_sha256(), before.tls_spki_sha256());
    assert!(key_dir.join(NEXT_TLS_KEY_FILE).exists());
    assert!(!key_dir.join(ROTATION_CHAIN_FILE).exists());
}

// spec: server-runtime/rotation-commands
#[test]
fn nothing_rotates_without_an_authority() {
    let tmp = tempfile::tempdir().check("temp dir");
    let key_dir = tmp.path().join("keys");
    ServerKeys::load_or_create(&key_dir).check("first start");
    assert!(matches!(
        rotation::prepare(&key_dir, "chat"),
        Err(RotateError::NoAuthority)
    ));
}

// spec: server-runtime/rotation-statement-in-the-certificate
#[test]
fn a_statement_for_another_key_stops_the_load_naming_the_statement() {
    let (_tmp, key_dir, owner) = folder_with_authority();
    ServerKeys::load_or_create(&key_dir).check("first start");
    let statement = owner.sign("chat", 1, [7; 32], None).check("sign");
    std::fs::write(
        key_dir.join(ROTATION_CHAIN_FILE),
        encode_chain(&[statement]),
    )
    .check("chain");
    let error = ServerKeys::load_or_create(&key_dir).expect_err("a statement for another key");
    assert!(matches!(error, KeyError::Rotation { .. }), "{error:?}");
    assert!(error.to_string().contains("rotation statement"), "{error}");
}

// spec: server-runtime/rotation-commands
#[test]
fn a_commit_stopped_before_the_rename_is_finished_on_the_next_load() {
    let (_tmp, key_dir, owner) = folder_with_authority();
    ServerKeys::load_or_create(&key_dir).check("first start");
    let prepared = rotation::prepare(&key_dir, "chat").check("prepare");
    let statement = owner
        .sign("chat", 1, prepared.spki_sha256, None)
        .check("sign");
    // The chain is written, the key not yet renamed.
    std::fs::write(
        key_dir.join(ROTATION_CHAIN_FILE),
        encode_chain(&[statement]),
    )
    .check("chain");
    let keys = ServerKeys::load_or_create(&key_dir).check("load");
    assert_eq!(keys.tls_spki_sha256(), prepared.spki_sha256);
    assert!(!key_dir.join(NEXT_TLS_KEY_FILE).exists());
}

// spec: server-deployment/rotation-authority-key
#[test]
fn the_authority_key_line_round_trips_and_a_bad_line_is_refused() {
    let key = authority(5);
    let line = key.to_line();
    assert!(line.starts_with("vyajena-rotation-key-v1:"));
    assert_eq!(line.len(), "vyajena-rotation-key-v1:".len() + 43);
    let back = AuthorityKey::from_line(&format!("{line}\n")).check("parse");
    assert_eq!(back.public(), key.public());
    for bad in [
        "",
        "vyajena-rotation-key-v1:",
        "vyajena-rotation-key-v2:AAAA",
        &line[..30],
    ] {
        assert!(AuthorityKey::from_line(bad).is_err(), "{bad:?}");
    }
}

fn entry(subject: Subject, readiness: Readiness, stranded: bool) -> StatusEntry {
    StatusEntry {
        subject,
        readiness,
        stranded,
    }
}

fn device(user: &str) -> Subject {
    Subject::Device {
        user: user.to_owned(),
        device: "00".to_owned(),
    }
}

// spec: server-runtime/rotation-commands
// spec: server-deployment/scripted-tls-key-rotation
#[test]
fn the_readiness_rule_and_the_strand_override() {
    let current = [1u8; 32];
    let now = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let week = Duration::from_secs(7 * 24 * 3600);
    let yesterday = now - Duration::from_secs(24 * 3600);
    let last_month = now - Duration::from_secs(30 * 24 * 3600);
    assert_eq!(
        device_readiness(Some(&current), &current, last_month, now, week),
        Readiness::Ready
    );
    assert_eq!(
        device_readiness(None, &current, yesterday, now, week),
        Readiness::NotReady
    );
    assert_eq!(
        device_readiness(Some(&[2; 32]), &current, yesterday, now, week),
        Readiness::NotReady,
        "an older authority is not the current one"
    );
    assert_eq!(
        device_readiness(None, &current, last_month, now, week),
        Readiness::Inactive
    );
    assert_eq!(link_readiness(None, &current), Readiness::NotReady);
    assert_eq!(link_readiness(Some(&current), &current), Readiness::Ready);

    let dave = entry(device("dave@chat"), Readiness::NotReady, false);
    let erin = entry(device("erin@chat"), Readiness::NotReady, false);
    let ready = entry(device("alice@chat"), Readiness::Ready, false);
    let inactive = entry(device("frank@chat"), Readiness::Inactive, false);
    assert!(
        StatusReport {
            entries: vec![ready.clone(), inactive.clone()]
        }
        .passes()
    );
    let blocked = StatusReport {
        entries: vec![ready.clone(), dave.clone()],
    };
    assert!(!blocked.passes());
    assert!(
        blocked
            .lines()
            .iter()
            .any(|l| l.starts_with("not ready") && l.contains("dave@chat"))
    );
    // Dave named, Erin not: still refused.
    let one_named = StatusReport {
        entries: vec![
            entry(device("dave@chat"), Readiness::NotReady, true),
            erin.clone(),
        ],
    };
    assert!(!one_named.passes());
    let both_named = StatusReport {
        entries: vec![
            entry(device("dave@chat"), Readiness::NotReady, true),
            entry(device("erin@chat"), Readiness::NotReady, true),
        ],
    };
    assert!(both_named.passes());
    assert!(both_named.lines().iter().all(|l| l.contains("stranded")));
    // spec: server-federation/a-link-follows-the-peers-tls-key-rotation
    let link = StatusReport {
        entries: vec![entry(
            Subject::Link {
                peer: "game".to_owned(),
            },
            Readiness::NotReady,
            false,
        )],
    };
    assert!(!link.passes());
    assert!(link.lines()[0].contains("federation link to game"));
}

/// The rotation extensions of the certificate `server` presents.
async fn presented(server: &TestServer) -> RotationExtensions {
    let tls = tls_client::connect_pinned(server.addr, server.pin)
        .await
        .check("pinned connection");
    let cert = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certs| certs.first())
        .check("server certificate")
        .clone();
    rotation_extensions(cert.as_ref()).check("extensions")
}

// spec: wire-transport/rotation-readiness-report
// spec: device-identity/invites
// spec: server-runtime/rotation-statement-in-the-certificate
// spec: server-runtime/rotation-commands
#[tokio::test]
async fn devices_report_the_authority_and_status_gates_on_it() {
    let mut server = TestServer::start().await;
    // Before an authority: no extension, and invites carry none.
    assert_eq!(presented(&server).await, RotationExtensions::default());
    let conn = server.connect().await;
    let (_, admin) = bootstrap_admin(&server, &conn).await;
    let plain = create_invite(&conn, &admin, "bob").await;
    assert!(
        plain
            .payload
            .check("payload")
            .tls_rotation_authority
            .is_empty()
    );

    let owner = authority(1);
    let pin = server.pin;
    install_authority(&server.state.config.key_dir, &owner);
    server.restart().await;
    assert_eq!(server.pin, pin, "installing the authority keeps the pin");
    assert_eq!(
        presented(&server).await,
        RotationExtensions {
            authority: Some(owner.public()),
            chain: None
        }
    );

    // The admin's device re-authenticates on an old app version: no field.
    let conn = server.connect().await;
    let mut admin = admin;
    admin.authenticate(&conn).await;
    let invite = create_invite(&conn, &admin, "alice").await;
    let payload = invite.payload.check("payload");
    assert_eq!(payload.tls_rotation_authority, owner.public().to_vec());

    // Alice's updated phone reports the authority it holds.
    let alice = crate::support::clients::TestUser::new("alice");
    let alice_device = alice.new_device();
    register(&conn, &payload.invite_code, &alice, &alice_device)
        .await
        .check("Register");
    let nonce = conn
        .devices()
        .get_challenge(crate::support::pb::GetChallengeRequest {})
        .await
        .check("GetChallenge")
        .into_inner()
        .nonce;
    let hash = Sha256::digest(owner.public()).to_vec();
    alice_device
        .answer_reporting(&conn, &nonce, &conn.exporter, hash.clone())
        .await
        .check("Authenticate");

    let (admin_id, alice_id) = (admin.device_id.to_vec(), alice_device.device_id.to_vec());
    let (admin_row, alice_row) = server
        .query(move |conn| {
            let get = |id: &[u8]| {
                conn.query_row(
                    "SELECT tls_rotation_authority_sha256 FROM devices WHERE device_id = ?1",
                    [id],
                    |row| row.get::<_, Option<Vec<u8>>>(0),
                )
            };
            Ok((get(&admin_id)?, get(&alice_id)?))
        })
        .await;
    assert_eq!(admin_row, None, "an old app version reports none");
    assert_eq!(alice_row, Some(hash));

    let config: &Config = &server.state.config;
    let now = server.clock_now();
    let report = rotation::status(config, now, &[]).await.check("status");
    assert!(!report.passes(), "the admin's active device is not ready");
    let lines = report.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("not ready") && l.contains("akhil@chat")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("ready") && l.contains("alice@chat")),
        "{lines:?}"
    );

    let stranded = rotation::status(config, now, &["akhil@chat".to_owned()])
        .await
        .check("status");
    assert!(stranded.passes());

    let later = now + Duration::from_secs(8 * 24 * 3600);
    let quiet = rotation::status(config, later, &[]).await.check("status");
    assert!(
        quiet.passes(),
        "a device inactive for longer does not block"
    );
    assert!(quiet.lines().iter().any(|l| l.starts_with("inactive")));
}

fn run(home: &Home, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("rotate-tls")
        .args(args)
        .env("RUST_LOG", "warn")
        .current_dir(home.path())
        .output()
        .check("server rotate-tls")
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn value(out: &std::process::Output, key: &str) -> String {
    stdout(out)
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")).map(str::to_owned))
        .check(key)
}

// spec: server-runtime/rotation-commands
// spec: server-runtime/rotation-statement-in-the-certificate
#[tokio::test]
async fn the_binary_rotates_its_key_with_prepare_sign_and_commit() {
    let home = Home::new();
    let key_dir = home.path().join("keys");
    let owner = authority(1);
    install_authority(&key_dir, &owner);
    let key_file = home.path().join("tls-rotation.key");
    std::fs::write(&key_file, format!("{}\n", owner.to_line())).check("key file");
    let thief_file = home.path().join("thief.key");
    std::fs::write(&thief_file, authority(9).to_line()).check("thief file");
    let config = home.config();
    let config = config.to_str().check("config path");
    let key = key_file.to_str().check("key path");

    let first = home.start();
    first.signal("TERM");
    first.wait().await;

    let public = run(&home, &["public", "--key", key]);
    assert!(public.status.success());
    assert_eq!(stdout(&public).trim(), hex(&owner.public()));

    let prepared = run(&home, &["prepare", "--config", config]);
    assert!(prepared.status.success(), "{prepared:?}");
    let spki = value(&prepared, "spki_sha256");
    assert_eq!(value(&prepared, "seq"), "1");

    let sign = |key: &str| {
        let out = run(
            &home,
            &[
                "sign",
                "--key",
                key,
                "--server-id",
                "chat",
                "--seq",
                "1",
                "--spki",
                &spki,
            ],
        );
        assert!(out.status.success(), "{out:?}");
        stdout(&out).trim().to_owned()
    };
    let refused = run(
        &home,
        &[
            "commit",
            "--config",
            config,
            &sign(thief_file.to_str().check("path")),
        ],
    );
    assert!(!refused.status.success(), "a statement from another signer");
    let committed = run(&home, &["commit", "--config", config, &sign(key)]);
    assert!(committed.status.success(), "{committed:?}");

    let second = home.start();
    assert_eq!(hex(&second.pin), spki, "the server presents the new key");
    second.signal("TERM");
    second.wait().await;

    // A chain whose last statement names another key stops the start.
    let bogus = owner.sign("chat", 2, [7; 32], None).check("sign");
    let keys = ServerKeys::load_or_create(&key_dir).check("keys");
    let mut chain = keys.rotation().check("rotation").chain.clone();
    chain.push(bogus);
    std::fs::write(key_dir.join(ROTATION_CHAIN_FILE), encode_chain(&chain)).check("chain");
    let start = Command::new(env!("CARGO_BIN_EXE_server"))
        .args(["--config", config])
        .env("RUST_LOG", "info")
        .output()
        .check("server start");
    assert!(!start.status.success());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&start.stdout),
        String::from_utf8_lossy(&start.stderr)
    );
    assert!(all.contains("rotation statement"), "{all}");
    assert!(!all.contains("listening"), "{all}");
}
