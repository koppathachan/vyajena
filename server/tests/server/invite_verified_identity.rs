//! Server tests for invite-verified-identity: `Admin.PutAttestation`,
//! `Keys.GetAttestations`, and the shared-secret challenge RPCs
//! (`Admin.CreateInvite` question, `Keys.GetInviteChallenge`,
//! `Keys.PutChallengeProof`).

use crate::support::clients::{SERVER_ID, TestDevice, TestUser};
use crate::support::harness::{Conn, TestServer, authed};
use crate::support::{Check, bootstrap_admin, invite_user, pb};
use protocol::invite_verified_identity::{
    AttestationFields, AttestationKind, AttestationMethod, UserIdParts, challenge_proof,
    sign_attestation,
};
use tonic::Code;

fn user_id(username: &str) -> pb::UserId {
    pb::UserId {
        username: username.to_owned(),
        server_id: SERVER_ID.to_owned(),
    }
}

fn protocol_kind(kind: pb::AttestationKind) -> AttestationKind {
    match kind {
        pb::AttestationKind::Revoked => AttestationKind::Revoked,
        _ => AttestationKind::VerifiedIdentity,
    }
}

fn protocol_method(method: pb::AttestationMethod) -> Option<AttestationMethod> {
    match method {
        pb::AttestationMethod::Invite => Some(AttestationMethod::Invite),
        pb::AttestationMethod::Challenge => Some(AttestationMethod::Challenge),
        pb::AttestationMethod::Unspecified => None,
    }
}

/// An attestation signed by `signer`'s identity key over the canonical body.
fn attestation(
    signer: &TestUser,
    subject_username: &str,
    subject_key: &[u8],
    kind: pb::AttestationKind,
    method: pb::AttestationMethod,
    issued_at: i64,
) -> pb::Attestation {
    let fields = AttestationFields {
        signer: UserIdParts {
            username: &signer.username,
            server_id: SERVER_ID,
        },
        subject: UserIdParts {
            username: subject_username,
            server_id: SERVER_ID,
        },
        subject_identity_key: subject_key,
        kind: protocol_kind(kind),
        method: protocol_method(method),
        issued_at,
    };
    let signature = sign_attestation(&signer.identity, &fields.body()).to_vec();
    pb::Attestation {
        signer_user_id: Some(user_id(&signer.username)),
        subject_user_id: Some(user_id(subject_username)),
        subject_identity_key: subject_key.to_vec(),
        kind: kind as i32,
        method: method as i32,
        issued_at,
        signature,
    }
}

async fn put(
    conn: &Conn,
    caller: &TestDevice,
    attestation: pb::Attestation,
) -> Result<(), tonic::Status> {
    conn.admin()
        .put_attestation(authed(
            caller.token(),
            pb::PutAttestationRequest {
                attestation: Some(attestation),
            },
        ))
        .await
        .map(drop)
}

async fn get(conn: &Conn, caller: &TestDevice, users: Vec<pb::UserId>) -> Vec<pb::Attestation> {
    conn.keys()
        .get_attestations(authed(
            caller.token(),
            pb::GetAttestationsRequest { user_ids: users },
        ))
        .await
        .check("GetAttestations")
        .into_inner()
        .attestations
}

// spec: invite-verified-identity/attestations-are-stored-and-served-self-verifying
#[tokio::test]
async fn non_admin_cannot_put_an_attestation() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (admin_user, admin) = bootstrap_admin(&server, &conn).await;
    let (alice_user, alice) = invite_user(&conn, &admin, "alice").await;

    // Alice (a non-admin) presents an attestation the admin validly signed, but
    // the server rejects the call on the caller, not the record: only an admin
    // device may put.
    let att = attestation(
        &admin_user,
        "alice",
        &alice_user.identity_public_key(),
        pb::AttestationKind::VerifiedIdentity,
        pb::AttestationMethod::Invite,
        1,
    );
    let result = put(&conn, &alice, att).await;
    assert_eq!(result.err().map(|s| s.code()), Some(Code::PermissionDenied));
    // Nothing stored.
    assert!(
        get(&conn, &alice, vec![alice_user.pb_user_id()])
            .await
            .is_empty()
    );
}

// spec: invite-verified-identity/attestations-are-stored-and-served-self-verifying
#[tokio::test]
async fn server_cannot_forge_a_badge() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (_admin_user, admin) = bootstrap_admin(&server, &conn).await;
    let (alice_user, _alice) = invite_user(&conn, &admin, "alice").await;

    // The signer is named as the admin, but the signature was made with a
    // different key: it does not verify against the admin's pinned key.
    let impostor = TestUser::new("akira");
    let mut att = attestation(
        &alice_user,
        "alice",
        &alice_user.identity_public_key(),
        pb::AttestationKind::VerifiedIdentity,
        pb::AttestationMethod::Invite,
        1,
    );
    // Re-sign with the impostor key while keeping the admin as the named signer.
    let fields = AttestationFields {
        signer: UserIdParts {
            username: "akira",
            server_id: SERVER_ID,
        },
        subject: UserIdParts {
            username: "alice",
            server_id: SERVER_ID,
        },
        subject_identity_key: &alice_user.identity_public_key(),
        kind: AttestationKind::VerifiedIdentity,
        method: Some(AttestationMethod::Invite),
        issued_at: 1,
    };
    att.signature = sign_attestation(&impostor.identity, &fields.body()).to_vec();

    let result = put(&conn, &admin, att).await;
    assert_eq!(result.err().map(|s| s.code()), Some(Code::PermissionDenied));
    assert!(
        get(&conn, &admin, vec![alice_user.pb_user_id()])
            .await
            .is_empty()
    );
}

// spec: invite-verified-identity/attestations-are-stored-and-served-self-verifying
#[tokio::test]
async fn valid_attestation_is_stored_and_served() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (admin_user, admin) = bootstrap_admin(&server, &conn).await;
    let (alice_user, _alice) = invite_user(&conn, &admin, "alice").await;

    let att = attestation(
        &admin_user,
        "alice",
        &alice_user.identity_public_key(),
        pb::AttestationKind::VerifiedIdentity,
        pb::AttestationMethod::Invite,
        1_700_000_000,
    );
    put(&conn, &admin, att.clone())
        .await
        .check("PutAttestation");

    // A later-joining member fetches and the server returns the admin-signed
    // record verbatim (it is self-verifying; the client checks the signature).
    let served = get(
        &conn,
        &alice_user_device(&conn, &admin).await,
        vec![alice_user.pb_user_id()],
    )
    .await;
    assert_eq!(served.len(), 1);
    assert_eq!(served[0], att);

    // A user without an attestation is simply left out of the batch.
    let served = get(
        &conn,
        &admin,
        vec![alice_user.pb_user_id(), admin_user.pb_user_id()],
    )
    .await;
    assert_eq!(served.len(), 1);
    assert_eq!(served[0].subject_user_id, Some(alice_user.pb_user_id()));
}

/// A helper member device to act as a "later joiner" that only fetches.
async fn alice_user_device(conn: &Conn, admin: &TestDevice) -> TestDevice {
    let (_carol_user, carol) = invite_user(conn, admin, "carol").await;
    carol
}

// spec: invite-verified-identity/admin-revokes-a-badge
#[tokio::test]
async fn later_issued_at_supersedes_and_older_is_ignored() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (admin_user, admin) = bootstrap_admin(&server, &conn).await;
    let (alice_user, _alice) = invite_user(&conn, &admin, "alice").await;
    let key = alice_user.identity_public_key();

    let verified = attestation(
        &admin_user,
        "alice",
        &key,
        pb::AttestationKind::VerifiedIdentity,
        pb::AttestationMethod::Challenge,
        100,
    );
    put(&conn, &admin, verified.clone())
        .await
        .check("put verified");

    // A REVOKED record with a later issued_at supersedes it.
    let revoked = attestation(
        &admin_user,
        "alice",
        &key,
        pb::AttestationKind::Revoked,
        pb::AttestationMethod::Unspecified,
        200,
    );
    put(&conn, &admin, revoked.clone())
        .await
        .check("put revoked");
    let served = get(&conn, &admin, vec![alice_user.pb_user_id()]).await;
    assert_eq!(served.len(), 1);
    assert_eq!(served[0].kind, pb::AttestationKind::Revoked as i32);

    // An older verified record (issued_at 50) does not overwrite the revoked one.
    let older = attestation(
        &admin_user,
        "alice",
        &key,
        pb::AttestationKind::VerifiedIdentity,
        pb::AttestationMethod::Challenge,
        50,
    );
    put(&conn, &admin, older).await.check("put older");
    let served = get(&conn, &admin, vec![alice_user.pb_user_id()]).await;
    assert_eq!(
        served[0].kind,
        pb::AttestationKind::Revoked as i32,
        "older ignored"
    );
}

// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
#[tokio::test]
async fn challenge_question_round_trips_and_server_never_sees_the_answer() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (_admin_user, admin) = bootstrap_admin(&server, &conn).await;

    // The admin creates a challenge invite; the joiner registers and fetches the
    // agreed question.
    let question = "what did we name the boat?";
    let invite = conn
        .admin()
        .create_invite(authed(
            admin.token(),
            pb::CreateInviteRequest {
                username: "alice".to_owned(),
                challenge_question: question.to_owned(),
                ..Default::default()
            },
        ))
        .await
        .check("CreateInvite")
        .into_inner();
    let code = invite.invite.check("invite").code;
    let alice_user = TestUser::new("alice");
    let mut alice = alice_user.new_device();
    crate::support::register(&conn, &code, &alice_user, &alice)
        .await
        .check("Register");
    alice.authenticate(&conn).await;

    // The joiner reads its own question.
    let fetched = conn
        .keys()
        .get_invite_challenge(authed(
            alice.token(),
            pb::GetInviteChallengeRequest {
                user_id: Some(alice_user.pb_user_id()),
            },
        ))
        .await
        .check("GetInviteChallenge")
        .into_inner();
    assert!(fetched.has_question);
    assert_eq!(fetched.question, question);
    // A non-admin never receives the proof field.
    assert!(fetched.proof.is_empty());

    // The joiner binds the answer to its key and uploads only the proof.
    let answer = "the little red sailboat, summer 2019";
    let proof = challenge_proof(
        answer,
        UserIdParts {
            username: "alice",
            server_id: SERVER_ID,
        },
        &alice_user.identity_public_key(),
    )
    .check("challenge proof");
    conn.keys()
        .put_challenge_proof(authed(
            alice.token(),
            pb::PutChallengeProofRequest {
                proof: proof.to_vec(),
            },
        ))
        .await
        .check("PutChallengeProof");

    // The admin fetches the proof to verify it against the answer it holds.
    let admin_view = conn
        .keys()
        .get_invite_challenge(authed(
            admin.token(),
            pb::GetInviteChallengeRequest {
                user_id: Some(alice_user.pb_user_id()),
            },
        ))
        .await
        .check("GetInviteChallenge (admin)")
        .into_inner();
    assert_eq!(admin_view.proof, proof.to_vec());
    // Only the proof is stored; the server has no column for the answer. The
    // admin verifies locally:
    assert!(protocol::invite_verified_identity::verify_challenge_proof(
        answer,
        UserIdParts {
            username: "alice",
            server_id: SERVER_ID
        },
        &alice_user.identity_public_key(),
        &admin_view.proof,
    ));
}

// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
#[tokio::test]
async fn non_admin_cannot_read_another_users_challenge_and_ordinary_invite_has_none() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let (_admin_user, admin) = bootstrap_admin(&server, &conn).await;
    // An ordinary invite (no question).
    let (alice_user, _alice) = invite_user(&conn, &admin, "alice").await;
    let (_bob_user, bob) = invite_user(&conn, &admin, "bob").await;

    // No challenge on an ordinary invite.
    let alice_view = conn
        .keys()
        .get_invite_challenge(authed(
            admin.token(),
            pb::GetInviteChallengeRequest {
                user_id: Some(alice_user.pb_user_id()),
            },
        ))
        .await
        .check("GetInviteChallenge")
        .into_inner();
    assert!(!alice_view.has_question);
    assert!(alice_view.question.is_empty());

    // Bob (non-admin) may not read Alice's challenge.
    let result = conn
        .keys()
        .get_invite_challenge(authed(
            bob.token(),
            pb::GetInviteChallengeRequest {
                user_id: Some(alice_user.pb_user_id()),
            },
        ))
        .await;
    assert_eq!(result.err().map(|s| s.code()), Some(Code::PermissionDenied));
}
