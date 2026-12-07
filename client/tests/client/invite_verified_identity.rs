//! invite-verified-identity, end to end against the real server: the admin
//! mints an INVITE badge when an invited user joins, a joiner binds a
//! shared-secret answer to its key for the stronger CHALLENGE badge, a paper
//! invite is typeable and preserves pinned TLS, a re-key stales the badge until
//! re-mint, and the admin can revoke.

use crate::support::Check;
use crate::support::device::{self, member, user};
use crate::support::server::TestServer;
use client::{ChallengeOutcome, ClientError, Event, MessageBody, VerifiedState};

/// A strong shared-secret answer (passes the strength floor).
const ANSWER: &str = "the maple tree by the old blue house";
/// A different, also-strong answer, for the wrong-answer case.
const WRONG: &str = "a completely unrelated passphrase of length";

/// Registers a device from an invite payload, starts it and waits until it has
/// joined the lobby (the admin adds it on its own).
async fn join_from(payload: &[u8], username: &str) -> device::Device {
    let mut device = device::Device::new().await;
    let id = device.client.register(payload).await.check("register");
    assert_eq!(id, user(username));
    device.client.start().await.check("start");
    device
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    device
}

// The admin mints a VERIFIED_IDENTITY/INVITE attestation when an invited user
// joins the lobby, and the admin itself reads as intrinsically verified.
//
// spec: invite-verified-identity/admin-mints-an-invite-method-attestation-when-an-invited-user-joins
// spec: invite-verified-identity/admin-badge-is-intrinsic
#[tokio::test(flavor = "multi_thread")]
async fn invited_user_gets_an_invite_badge() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;

    admin
        .wait_until("bob has an invite badge", |c| {
            c.verified_state(&user("bob"))
                .unwrap_or(VerifiedState::Unverified)
                == VerifiedState::Invite
        })
        .await;
    // The admin is intrinsically verified, needing no minted attestation.
    assert_eq!(
        admin
            .client
            .verified_state(&user(crate::support::server::ADMIN))
            .check("admin state"),
        VerifiedState::Admin
    );
    // The joiner, from its own device, reads the admin as the admin.
    assert_eq!(
        bob.client
            .verified_state(&user(crate::support::server::ADMIN))
            .check("bob sees admin"),
        VerifiedState::Admin
    );
    // A message from the admin makes bob pin the admin's identity key (it
    // verifies the sender); bob can then fetch and verify its own attestation
    // against the admin's pinned key.
    let mut bob = bob;
    admin.client.send_text("hello bob").check("admin sends");
    bob.wait_event(
        "admin's message",
        |e| matches!(e, Event::Message(m) if m.body == MessageBody::Text("hello bob".to_string())),
    )
    .await;
    bob.client
        .refresh_attestations(&[user("bob")])
        .await
        .check("refresh");
    assert_eq!(
        bob.client
            .verified_state(&user("bob"))
            .check("bob sees self"),
        VerifiedState::Invite
    );
}

// A typeable paper invite (relay address + user id + code + short fingerprint)
// registers over pinned TLS with no trust-on-first-use, and the joiner then
// joins and is invite-verified. A wrong fingerprint is refused.
//
// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
#[tokio::test(flavor = "multi_thread")]
async fn paper_invite_connects_over_pinned_tls() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;

    let info = admin.client.create_invite("carol").await.check("invite");
    let paper = admin
        .client
        .paper_invite(&info.code, &info.user)
        .check("paper fields");

    // A wrong fingerprint must be rejected: there is no TOFU fallback.
    let wrong = device::Device::new().await;
    let refused = wrong
        .client
        .register_paper(
            &paper.relay_address,
            &paper.user_id,
            &paper.code,
            "AAAA-BBBB-CCCC-DDDD",
        )
        .await;
    assert!(
        matches!(
            refused,
            Err(ClientError::Net(_)) | Err(ClientError::ServerMismatch(_))
        ),
        "wrong fingerprint must be refused, got {refused:?}"
    );
    drop(wrong);

    // The real fingerprint registers and the user joins.
    let mut carol = device::Device::new().await;
    let id = carol
        .client
        .register_paper(
            &paper.relay_address,
            &paper.user_id,
            &paper.code,
            &paper.fingerprint,
        )
        .await
        .check("register paper");
    assert_eq!(id, user("carol"));
    carol.client.start().await.check("start");
    carol
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    admin
        .wait_until("carol invite-verified", |c| {
            c.verified_state(&user("carol"))
                .unwrap_or(VerifiedState::Unverified)
                == VerifiedState::Invite
        })
        .await;
}

// A challenge invite binds a shared-secret answer to the joiner's identity key:
// the joiner uploads a key-bound proof, the admin verifies it against the agreed
// answer and mints the stronger CHALLENGE badge. The server never sees the
// answer. A wrong answer does not verify.
//
// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
// spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance
#[tokio::test(flavor = "multi_thread")]
async fn challenge_answer_upgrades_to_a_challenge_badge() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;

    let info = admin
        .client
        .create_invite_with_challenge("dave", "Our agreed phrase?", ANSWER)
        .await
        .check("challenge invite");
    let dave = join_from(&info.payload, "dave").await;

    // Before any proof, the admin cannot verify yet.
    assert_eq!(
        admin
            .client
            .verify_challenge(&user("dave"))
            .await
            .check("pre-verify"),
        ChallengeOutcome::ProofNotUploaded
    );

    // The joiner sees the agreed question and answers it.
    assert_eq!(
        dave.client.challenge_question().await.check("question"),
        Some("Our agreed phrase?".to_string())
    );
    dave.client.answer_challenge(ANSWER).await.check("answer");

    // The admin verifies and mints CHALLENGE.
    assert_eq!(
        admin
            .client
            .verify_challenge(&user("dave"))
            .await
            .check("verify"),
        ChallengeOutcome::Verified
    );
    assert_eq!(
        admin
            .client
            .verified_state(&user("dave"))
            .check("dave challenge"),
        VerifiedState::Challenge
    );
}

// A too-weak answer is refused up front, and a wrong (but strong) answer
// uploads a proof that does not verify — the badge stays at INVITE.
//
// spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance
#[tokio::test(flavor = "multi_thread")]
async fn weak_and_wrong_answers_do_not_verify() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;

    // A weak answer is refused at invite creation.
    let weak = admin
        .client
        .create_invite_with_challenge("erin", "q?", "short")
        .await;
    assert!(
        matches!(weak, Err(ClientError::WeakChallengeAnswer(_))),
        "{weak:?}"
    );

    let info = admin
        .client
        .create_invite_with_challenge("erin", "q?", ANSWER)
        .await
        .check("challenge invite");
    let erin = join_from(&info.payload, "erin").await;
    admin
        .wait_until("erin invite-verified", |c| {
            c.verified_state(&user("erin"))
                .unwrap_or(VerifiedState::Unverified)
                == VerifiedState::Invite
        })
        .await;

    // The joiner answers with the wrong phrase.
    erin.client
        .answer_challenge(WRONG)
        .await
        .check("wrong answer");
    assert_eq!(
        admin
            .client
            .verify_challenge(&user("erin"))
            .await
            .check("verify wrong"),
        ChallengeOutcome::WrongAnswer
    );
    // The badge is unchanged: still only invite-verified.
    assert_eq!(
        admin
            .client
            .verified_state(&user("erin"))
            .check("erin still invite"),
        VerifiedState::Invite
    );
}

// A re-key stales the badge until the admin re-adds the re-keyed device and
// re-mints, and the admin can revoke a badge outright.
//
// spec: invite-verified-identity/a-changed-identity-key-stales-the-badge-until-re-mint
// spec: invite-verified-identity/admin-revokes-a-badge
#[tokio::test(flavor = "multi_thread")]
async fn rekey_stales_then_remints_and_revoke_unverifies() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let old_bob = device::member_of_group(&admin, "bob").await;
    admin
        .wait_members(&[member(&admin), member(&old_bob)])
        .await;
    admin
        .wait_until("bob invite-verified", |c| {
            c.verified_state(&user("bob"))
                .unwrap_or(VerifiedState::Unverified)
                == VerifiedState::Invite
        })
        .await;
    drop(old_bob);

    // Bob's reinstalled phone re-keys under the same user id.
    let mut new_bob = device::invited(&admin, "bob").await;
    admin
        .wait_event(
            "safety-number warning",
            |e| matches!(e, Event::IdentityKeyChanged { user: u } if *u == user("bob")),
        )
        .await;
    // The changed key stales the badge: it no longer binds the pinned key.
    assert_eq!(
        admin.client.verified_state(&user("bob")).check("bob stale"),
        VerifiedState::Unverified
    );

    // The admin accepts the new key and re-adds; the re-add re-mints INVITE.
    assert!(
        admin
            .client
            .accept_identity_key(&user("bob"))
            .check("accept")
    );
    admin
        .client
        .add_user(&user("bob"))
        .await
        .check("re-add bob");
    new_bob
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    admin
        .wait_until("bob re-verified", |c| {
            c.verified_state(&user("bob"))
                .unwrap_or(VerifiedState::Unverified)
                == VerifiedState::Invite
        })
        .await;

    // The admin revokes the badge; it reads as revoked, not verified.
    admin
        .client
        .revoke_badge(&user("bob"))
        .await
        .check("revoke");
    assert_eq!(
        admin
            .client
            .verified_state(&user("bob"))
            .check("bob revoked"),
        VerifiedState::Revoked
    );
}
