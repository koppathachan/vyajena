//! External tests for `protocol::invite_verified_identity` (public API only).

use ed25519_dalek::SigningKey;
use protocol::device_identity::CertificateError;
use protocol::invite_verified_identity::{
    ATTESTATION_CONTEXT, AttestationFields, AttestationKind, AttestationMethod,
    CHALLENGE_PROOF_LEN, PIN_FINGERPRINT_CHARS, UserIdParts, attestation_signing_input,
    challenge_answer_problem, challenge_proof, pin_fingerprint_canonical, pin_fingerprint_grouped,
    pin_fingerprint_matches, sign_attestation, verify_attestation, verify_challenge_proof,
};
use sha2::{Digest, Sha256};

fn identity_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn admin() -> UserIdParts<'static> {
    UserIdParts {
        username: "akhil",
        server_id: "chat",
    }
}

fn alice() -> UserIdParts<'static> {
    UserIdParts {
        username: "alice",
        server_id: "chat",
    }
}

fn verified_invite<'a>(subject_key: &'a [u8]) -> AttestationFields<'a> {
    AttestationFields {
        signer: admin(),
        subject: alice(),
        subject_identity_key: subject_key,
        kind: AttestationKind::VerifiedIdentity,
        method: Some(AttestationMethod::Invite),
        issued_at: 1_700_000_000,
    }
}

// spec: invite-verified-identity/attestation-format-and-signing
#[test]
fn signing_input_is_context_then_body() {
    let key = identity_key(5).verifying_key().to_bytes();
    let body = verified_invite(&key).body();
    let input = attestation_signing_input(&body);
    assert_eq!(&input[..ATTESTATION_CONTEXT.len()], ATTESTATION_CONTEXT);
    assert_eq!(&input[ATTESTATION_CONTEXT.len()..], &body[..]);
}

// spec: invite-verified-identity/attestation-format-and-signing
#[test]
fn valid_attestation_verifies_against_the_signer_key() {
    let admin_key = identity_key(9);
    let subject_key = identity_key(20).verifying_key().to_bytes();
    let body = verified_invite(&subject_key).body();
    let signature = sign_attestation(&admin_key, &body);
    assert_eq!(
        verify_attestation(&admin_key.verifying_key().to_bytes(), &body, &signature),
        Ok(())
    );
}

// spec: invite-verified-identity/attestation-format-and-signing
#[test]
fn attestation_signed_by_another_key_is_forged() {
    let admin_key = identity_key(9);
    let mallory = identity_key(11);
    let subject_key = identity_key(20).verifying_key().to_bytes();
    let body = verified_invite(&subject_key).body();
    let signature = sign_attestation(&mallory, &body);
    assert_eq!(
        verify_attestation(&admin_key.verifying_key().to_bytes(), &body, &signature),
        Err(CertificateError::BadSignature)
    );
}

// spec: invite-verified-identity/attestation-format-and-signing
#[test]
fn any_changed_field_breaks_the_signature() {
    let admin_key = identity_key(9);
    let subject_key = identity_key(20).verifying_key().to_bytes();
    let base = verified_invite(&subject_key);
    let signature = sign_attestation(&admin_key, &base.body());
    let admin_public = admin_key.verifying_key().to_bytes();

    // Changing the method (INVITE -> CHALLENGE) must not verify under the old
    // signature: the two tiers are distinguishable in the signed body.
    let mut as_challenge = base;
    as_challenge.method = Some(AttestationMethod::Challenge);
    assert_eq!(
        verify_attestation(&admin_public, &as_challenge.body(), &signature),
        Err(CertificateError::BadSignature)
    );

    // Changing the kind (VERIFIED -> REVOKED) likewise.
    let mut revoked = base;
    revoked.kind = AttestationKind::Revoked;
    revoked.method = None;
    assert_eq!(
        verify_attestation(&admin_public, &revoked.body(), &signature),
        Err(CertificateError::BadSignature)
    );

    // A different subject key.
    let other_key = identity_key(21).verifying_key().to_bytes();
    let rebound = verified_invite(&other_key);
    assert_eq!(
        verify_attestation(&admin_public, &rebound.body(), &signature),
        Err(CertificateError::BadSignature)
    );

    // A later issued_at.
    let mut later = base;
    later.issued_at += 1;
    assert_eq!(
        verify_attestation(&admin_public, &later.body(), &signature),
        Err(CertificateError::BadSignature)
    );
}

// spec: invite-verified-identity/attestation-format-and-signing
#[test]
fn malformed_keys_and_signatures_are_rejected() {
    let admin_key = identity_key(9);
    let subject_key = identity_key(20).verifying_key().to_bytes();
    let body = verified_invite(&subject_key).body();
    let signature = sign_attestation(&admin_key, &body);
    let admin_public = admin_key.verifying_key().to_bytes();

    assert_eq!(
        verify_attestation(&admin_public[..31], &body, &signature),
        Err(CertificateError::InvalidIdentityKey)
    );
    assert_eq!(
        verify_attestation(&admin_public, &body, &signature[..63]),
        Err(CertificateError::InvalidSignatureLength)
    );
}

// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
#[test]
fn challenge_proof_round_trips_for_the_right_answer_and_key() {
    // Spike 2.2: the device produces a proof over its identity key; the admin
    // verifies it with the agreed answer; the proof binds the exact key.
    let answer = "the little café on the beach in Goa, 2019";
    let subject_key = identity_key(30).verifying_key().to_bytes();
    let proof = challenge_proof(answer, alice(), &subject_key).expect("derive proof");
    assert_eq!(proof.len(), CHALLENGE_PROOF_LEN);
    assert!(verify_challenge_proof(
        answer,
        alice(),
        &subject_key,
        &proof
    ));
}

// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
#[test]
fn challenge_proof_fails_for_wrong_answer_key_or_subject() {
    let answer = "the little café on the beach in Goa, 2019";
    let subject_key = identity_key(30).verifying_key().to_bytes();
    let proof = challenge_proof(answer, alice(), &subject_key).expect("derive proof");

    // Wrong answer -> no match (so the admin mints no CHALLENGE attestation).
    assert!(!verify_challenge_proof(
        "a completely different wrong answer here",
        alice(),
        &subject_key,
        &proof
    ));
    // The proof is bound to the key: a substituted key does not verify. This is
    // why a server holding only the proof cannot swap the key.
    let other_key = identity_key(31).verifying_key().to_bytes();
    assert!(!verify_challenge_proof(answer, alice(), &other_key, &proof));
    // Bound to the subject, through the salt.
    assert!(!verify_challenge_proof(
        answer,
        admin(),
        &subject_key,
        &proof
    ));
}

// spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance
#[test]
fn case_and_inner_spaces_are_significant() {
    let subject_key = identity_key(30).verifying_key().to_bytes();
    let agreed = "The Blue Door on Marina Road, 2019";
    let proof = challenge_proof(agreed, alice(), &subject_key).expect("derive proof");
    // Different case does not verify.
    assert!(!verify_challenge_proof(
        "the blue door on marina road, 2019",
        alice(),
        &subject_key,
        &proof
    ));
    // Collapsed inner spacing does not verify.
    assert!(!verify_challenge_proof(
        "The Blue Door on Marina Road,2019",
        alice(),
        &subject_key,
        &proof
    ));
    // Only outer whitespace is trimmed, so padding the same answer still verifies.
    assert!(verify_challenge_proof(
        "   The Blue Door on Marina Road, 2019\n",
        alice(),
        &subject_key,
        &proof
    ));
}

// spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance
#[test]
fn short_or_weak_answers_are_rejected() {
    // Too short.
    assert!(challenge_answer_problem("only ten!!").is_some());
    assert!(challenge_answer_problem("exactly twenty-three ch").is_some());
    // 24 characters but one character repeated -> rejected.
    assert!(challenge_answer_problem(&"a".repeat(24)).is_some());
    // A tiny-alphabet repetitive string -> rejected.
    assert!(challenge_answer_problem(&"ab".repeat(16)).is_some());
    // A real, varied 24+ char answer -> accepted.
    assert!(challenge_answer_problem("the little café on the beach in Goa, 2019").is_none());
    // Outer whitespace is trimmed before the length check (this is only 20
    // non-space chars once trimmed).
    assert!(challenge_answer_problem("   a short padded one   ").is_some());
}

// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
#[test]
fn pin_fingerprint_is_short_typeable_and_binds_the_pin() {
    let pin: [u8; 32] = Sha256::digest(b"a server's SubjectPublicKeyInfo").into();
    let canonical = pin_fingerprint_canonical(&pin);
    assert_eq!(canonical.len(), PIN_FINGERPRINT_CHARS);
    assert!(
        canonical
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    );

    let grouped = pin_fingerprint_grouped(&pin);
    assert_eq!(
        grouped,
        format!(
            "{}-{}-{}-{}",
            &canonical[0..4],
            &canonical[4..8],
            &canonical[8..12],
            &canonical[12..16]
        )
    );

    // The grouped paper form, case and whitespace all normalize to a match.
    assert!(pin_fingerprint_matches(&pin, &grouped));
    assert!(pin_fingerprint_matches(&pin, &grouped.to_lowercase()));
    assert!(pin_fingerprint_matches(&pin, &format!("  {}  ", canonical)));
}

// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
#[test]
fn a_different_cert_does_not_match_the_fingerprint() {
    let pin: [u8; 32] = Sha256::digest(b"the pinned server's SPKI").into();
    let impostor: [u8; 32] = Sha256::digest(b"a different server's SPKI").into();
    let fingerprint = pin_fingerprint_grouped(&pin);
    // The fingerprint of the pinned server verifies; an impostor's SPKI does not.
    assert!(pin_fingerprint_matches(&pin, &fingerprint));
    assert!(!pin_fingerprint_matches(&impostor, &fingerprint));
    // An empty or garbage typed value never matches.
    assert!(!pin_fingerprint_matches(&pin, ""));
    assert!(!pin_fingerprint_matches(&pin, "----"));
}
