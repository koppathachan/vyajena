//! group-roster: Pseudonymous member reference (change `roster-of-record`). The
//! per-group `member_ref` derivation and the `MemberRefProof` signature.

use ed25519_dalek::SigningKey;
use protocol::group_roster::{
    MEMBER_REF_LEN, member_ref, sign_member_ref_proof, verify_member_ref_proof,
};

fn auth_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

// spec: group-roster/pseudonymous-member-reference
#[test]
fn a_ref_is_deterministic_and_sixteen_bytes() {
    let secret = [7u8; 32];
    let group = b"thalasserykalaapam";
    assert_eq!(member_ref(&secret, group), member_ref(&secret, group));
    assert_eq!(member_ref(&secret, group).len(), MEMBER_REF_LEN);
}

// spec: group-roster/pseudonymous-member-reference
#[test]
fn a_ref_is_unlinkable_across_groups() {
    let secret = [7u8; 32];
    assert_ne!(
        member_ref(&secret, b"group-one"),
        member_ref(&secret, b"group-two"),
    );
}

// spec: group-roster/pseudonymous-member-reference
#[test]
fn a_ref_rotates_when_the_identity_secret_changes() {
    let group = b"group-one";
    assert_ne!(member_ref(&[1u8; 32], group), member_ref(&[2u8; 32], group));
}

// spec: group-roster/pseudonymous-member-reference
#[test]
fn a_proof_verifies_under_the_devices_own_auth_key() {
    let auth = auth_key(9);
    let group = b"group-one";
    let reference = member_ref(&[3u8; 32], group);
    let signature = sign_member_ref_proof(&auth, &reference, group);
    assert!(
        verify_member_ref_proof(
            &auth.verifying_key().to_bytes(),
            &reference,
            group,
            &signature
        )
        .is_ok()
    );
}

// spec: group-roster/pseudonymous-member-reference
#[test]
fn a_forged_proof_is_rejected() {
    let auth = auth_key(9);
    let other = auth_key(10);
    let group = b"group-one";
    let reference = member_ref(&[3u8; 32], group);
    let signature = sign_member_ref_proof(&auth, &reference, group);
    let good = auth.verifying_key().to_bytes();

    // A different device's auth key does not verify this signature.
    assert!(
        verify_member_ref_proof(
            &other.verifying_key().to_bytes(),
            &reference,
            group,
            &signature
        )
        .is_err()
    );
    // A tampered ref does not verify.
    let mut tampered = reference;
    tampered[0] ^= 1;
    assert!(verify_member_ref_proof(&good, &tampered, group, &signature).is_err());
    // The signature is bound to the group id.
    assert!(verify_member_ref_proof(&good, &reference, b"group-two", &signature).is_err());
    // A ref of the wrong length is refused outright.
    assert!(verify_member_ref_proof(&good, &reference[..8], group, &signature).is_err());
}
