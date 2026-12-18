//! External tests for the TLS key rotation rules in `protocol::wire_transport`
//! (change `tls-key-rotation`): the statement, its chain, the certificate
//! extensions and the pin rule devices and federated peers share.

use ed25519_dalek::SigningKey;
use protocol::wire_transport::{
    HeldTrust, MAX_ROTATION_CHAIN_LEN, PinDecision, ROTATION_AUTHORITY_EXTENSION_OID,
    ROTATION_CHAIN_EXTENSION_OID, ROTATION_STATEMENT_LABEL, RotationError, RotationExtensions,
    RotationStatement, authority_extension_value, chain_extension_value, check_next_statement,
    decide_pin, decode_chain, encode_chain, pruned_chain, rotation_extensions, verify_chain,
};

const SERVER: &str = "chat";
const K0: [u8; 32] = [0x10; 32];
const K1: [u8; 32] = [0x11; 32];
const K2: [u8; 32] = [0x12; 32];
const K3: [u8; 32] = [0x13; 32];

fn authority(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn public(key: &SigningKey) -> [u8; 32] {
    key.verifying_key().to_bytes()
}

fn statement(signer: &SigningKey, seq: u64, spki: [u8; 32]) -> RotationStatement {
    RotationStatement::sign(signer, SERVER, seq, spki, public(signer)).expect("sign")
}

fn held(pin: [u8; 32], authority: Option<[u8; 32]>, seq: u64) -> HeldTrust<'static> {
    HeldTrust {
        pin,
        authority,
        seq,
        server_id: SERVER,
    }
}

fn presented(authority: Option<[u8; 32]>, chain: Vec<RotationStatement>) -> RotationExtensions {
    RotationExtensions {
        authority,
        chain: Some(chain),
    }
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_statement_round_trips_and_signs_the_label_and_body() {
    let a = authority(1);
    let s = statement(&a, 7, K1);
    let bytes = s.encode();
    assert_eq!(RotationStatement::decode(&bytes), Ok(s.clone()));
    assert!(s.signing_input().starts_with(ROTATION_STATEMENT_LABEL));
    assert!(s.verify(&public(&a)));
    assert!(!s.verify(&public(&authority(2))));
    // Any changed byte breaks the signature.
    let mut tampered = s.clone();
    tampered.seq = 8;
    assert!(!tampered.verify(&public(&a)));
}

// spec: wire-transport/tls-key-rotation
#[test]
fn malformed_statements_and_chains_are_refused() {
    let s = statement(&authority(1), 1, K1);
    let bytes = s.encode();
    for cut in [0, 1, 9, bytes.len() - 1] {
        assert!(
            RotationStatement::decode(&bytes[..cut]).is_err(),
            "cut {cut}"
        );
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(RotationStatement::decode(&longer).is_err());
    let mut version = bytes.clone();
    version[0] = 2;
    assert!(RotationStatement::decode(&version).is_err());

    let chain = encode_chain(std::slice::from_ref(&s));
    assert_eq!(decode_chain(&chain), Ok(vec![s.clone()]));
    assert!(decode_chain(&[0]).is_err(), "an empty chain");
    assert!(decode_chain(&chain[..chain.len() - 1]).is_err());
    let too_many = vec![s; MAX_ROTATION_CHAIN_LEN + 1];
    assert!(decode_chain(&encode_chain(&too_many)).is_err());
    assert!(
        RotationStatement::sign(&authority(1), "", 1, K1, [0; 32]).is_err(),
        "an empty server id"
    );
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_device_follows_a_statement_from_its_authority() {
    let a = authority(1);
    let decision = decide_pin(
        &K1,
        &held(K0, Some(public(&a)), 0),
        &presented(Some(public(&a)), vec![statement(&a, 1, K1)]),
    );
    assert_eq!(
        decision,
        PinDecision::Rotated {
            spki: K1,
            seq: 1,
            authority: public(&a)
        }
    );
}

// spec: wire-transport/tls-key-rotation
#[test]
fn several_missed_rotations_are_followed_to_the_latest() {
    let a = authority(1);
    // The server keeps only the latest statement when the authority never
    // changed; a device at sequence 1 jumps to 4.
    let decision = decide_pin(
        &K3,
        &held(K0, Some(public(&a)), 1),
        &presented(Some(public(&a)), vec![statement(&a, 4, K3)]),
    );
    assert!(matches!(decision, PinDecision::Rotated { seq: 4, .. }));
}

// spec: wire-transport/tls-key-rotation
#[test]
fn an_old_key_with_its_old_statement_is_refused() {
    let a = authority(1);
    let decision = decide_pin(
        &K1,
        &held(K2, Some(public(&a)), 2),
        &presented(Some(public(&a)), vec![statement(&a, 1, K1)]),
    );
    assert_eq!(decision, PinDecision::Refuse);
    // The same sequence again is not higher either.
    let decision = decide_pin(
        &K1,
        &held(K2, Some(public(&a)), 1),
        &presented(Some(public(&a)), vec![statement(&a, 1, K1)]),
    );
    assert_eq!(decision, PinDecision::Refuse);
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_statement_from_another_signer_is_refused() {
    let a = authority(1);
    let thief = authority(9);
    // The certificate even names the thief as authority: it counts for nothing.
    let decision = decide_pin(
        &K1,
        &held(K0, Some(public(&a)), 0),
        &presented(Some(public(&thief)), vec![statement(&thief, 1, K1)]),
    );
    assert_eq!(decision, PinDecision::Refuse);
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_statement_for_another_server_or_another_key_is_refused() {
    let a = authority(1);
    let review = RotationStatement::sign(&a, "review", 1, K1, public(&a)).expect("sign");
    assert_eq!(
        decide_pin(
            &K1,
            &held(K0, Some(public(&a)), 0),
            &presented(Some(public(&a)), vec![review]),
        ),
        PinDecision::Refuse
    );
    assert_eq!(
        decide_pin(
            &K2,
            &held(K0, Some(public(&a)), 0),
            &presented(Some(public(&a)), vec![statement(&a, 1, K1)]),
        ),
        PinDecision::Refuse,
        "the statement names another key hash"
    );
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_chain_whose_sequence_does_not_go_up_is_refused() {
    let a = authority(1);
    let chain = vec![statement(&a, 2, K2), statement(&a, 2, K1)];
    assert_eq!(
        decide_pin(
            &K1,
            &held(K0, Some(public(&a)), 0),
            &presented(Some(public(&a)), chain),
        ),
        PinDecision::Refuse
    );
}

// spec: wire-transport/rotation-authority
#[test]
fn a_chain_that_changes_the_authority_is_followed_from_the_old_one() {
    let a = authority(1);
    let b = authority(2);
    let change = RotationStatement::sign(&a, SERVER, 1, K1, public(&b)).expect("sign");
    let latest = statement(&b, 2, K2);
    let chain = vec![change.clone(), latest.clone()];
    // A device holding A at sequence 0 walks to B and accepts K2.
    assert_eq!(
        decide_pin(
            &K2,
            &held(K0, Some(public(&a)), 0),
            &presented(Some(public(&b)), chain.clone()),
        ),
        PinDecision::Rotated {
            spki: K2,
            seq: 2,
            authority: public(&b)
        }
    );
    // A device that joined holding B already skips the A-signed change.
    assert!(matches!(
        decide_pin(
            &K2,
            &held(K0, Some(public(&b)), 0),
            &presented(Some(public(&b)), chain.clone()),
        ),
        PinDecision::Rotated { seq: 2, .. }
    ));
    // Without the change statement a device holding A cannot reach B.
    assert_eq!(
        decide_pin(
            &K2,
            &held(K0, Some(public(&a)), 0),
            &presented(Some(public(&b)), vec![latest]),
        ),
        PinDecision::Refuse
    );
}

// spec: wire-transport/rotation-authority
#[test]
fn a_device_with_no_authority_accepts_only_its_pin() {
    let a = authority(1);
    assert_eq!(
        decide_pin(
            &K1,
            &held(K0, None, 0),
            &presented(Some(public(&a)), vec![statement(&a, 1, K1)]),
        ),
        PinDecision::Refuse
    );
}

// spec: wire-transport/rotation-authority
#[test]
fn the_authority_is_learned_only_on_the_pinned_key() {
    let a = authority(1);
    assert_eq!(
        decide_pin(
            &K0,
            &held(K0, None, 0),
            &RotationExtensions {
                authority: Some(public(&a)),
                chain: None
            },
        ),
        PinDecision::Pinned {
            learn_authority: Some(public(&a)),
            learn_seq: None
        }
    );
    assert_eq!(
        decide_pin(&K0, &held(K0, None, 0), &RotationExtensions::default()),
        PinDecision::Pinned {
            learn_authority: None,
            learn_seq: None
        }
    );
}

// spec: wire-transport/rotation-authority
#[test]
fn a_held_authority_is_kept_when_the_certificate_shows_another() {
    let a = authority(1);
    let other = authority(3);
    assert_eq!(
        decide_pin(
            &K0,
            &held(K0, Some(public(&a)), 0),
            &RotationExtensions {
                authority: Some(public(&other)),
                chain: None
            },
        ),
        PinDecision::Pinned {
            learn_authority: None,
            learn_seq: None
        }
    );
}

// spec: wire-transport/tls-key-rotation
#[test]
fn a_pinned_connection_learns_the_sequence_of_its_own_key() {
    // A device that joined after rotation 2 pins K2 at sequence 0; its first
    // connection learns sequence 2, so K1 with statement 1 is refused later.
    let a = authority(1);
    let decision = decide_pin(
        &K2,
        &held(K2, Some(public(&a)), 0),
        &presented(Some(public(&a)), vec![statement(&a, 2, K2)]),
    );
    assert_eq!(
        decision,
        PinDecision::Pinned {
            learn_authority: None,
            learn_seq: Some(2)
        }
    );
}

// spec: server-runtime/rotation-statement-in-the-certificate
#[test]
fn the_server_verifies_its_chain_strictly() {
    let a = authority(1);
    let b = authority(2);
    let change = RotationStatement::sign(&a, SERVER, 1, K1, public(&b)).expect("sign");
    let latest = statement(&b, 2, K2);
    assert_eq!(
        verify_chain(&public(&a), &[change.clone(), latest.clone()], SERVER, &K2),
        Ok(public(&b))
    );
    assert_eq!(verify_chain(&public(&a), &[], SERVER, &K0), Ok(public(&a)));
    assert_eq!(
        verify_chain(&public(&a), &[change.clone(), latest.clone()], SERVER, &K1),
        Err(RotationError::KeyMismatch { seq: 2 })
    );
    assert_eq!(
        verify_chain(&public(&b), &[change.clone(), latest.clone()], SERVER, &K2),
        Err(RotationError::BadSignature { seq: 1 })
    );
    assert!(matches!(
        verify_chain(
            &public(&a),
            &[change.clone(), latest.clone()],
            "review",
            &K2
        ),
        Err(RotationError::ServerId { .. })
    ));
    assert!(matches!(
        verify_chain(
            &public(&a),
            &[statement(&a, 2, K2), statement(&a, 1, K1)],
            SERVER,
            &K1
        ),
        Err(RotationError::Sequence { .. })
    ));
}

// spec: server-runtime/rotation-commands
#[test]
fn commit_checks_the_next_statement() {
    let a = authority(1);
    let good = statement(&a, 3, K3);
    assert_eq!(
        check_next_statement(&good, &public(&a), SERVER, &K3, 2),
        Ok(())
    );
    assert!(matches!(
        check_next_statement(&good, &public(&a), SERVER, &K3, 3),
        Err(RotationError::Sequence { .. })
    ));
    assert!(matches!(
        check_next_statement(&good, &public(&a), SERVER, &K2, 2),
        Err(RotationError::KeyMismatch { .. })
    ));
    assert!(matches!(
        check_next_statement(&good, &public(&authority(9)), SERVER, &K3, 2),
        Err(RotationError::BadSignature { .. })
    ));
    assert!(matches!(
        check_next_statement(&good, &public(&a), "review", &K3, 2),
        Err(RotationError::ServerId { .. })
    ));
}

// spec: server-runtime/rotation-commands
#[test]
fn a_commit_keeps_only_the_statements_that_changed_the_authority() {
    let a = authority(1);
    let b = authority(2);
    let first = statement(&a, 1, K1);
    let change = RotationStatement::sign(&a, SERVER, 2, K2, public(&b)).expect("sign");
    let latest = statement(&b, 3, K3);
    let kept = pruned_chain(&public(&a), &[first, change.clone()], latest.clone());
    assert_eq!(kept, vec![change, latest]);
}

// spec: server-runtime/rotation-statement-in-the-certificate
#[test]
fn the_extensions_are_read_back_from_a_certificate() {
    let a = authority(1);
    let chain = vec![statement(&a, 1, K1)];
    let key = rcgen::KeyPair::generate().expect("key");
    let mut params =
        rcgen::CertificateParams::new(vec!["vyajena2-server".to_owned()]).expect("params");
    params.custom_extensions = vec![
        rcgen::CustomExtension::from_oid_content(
            ROTATION_AUTHORITY_EXTENSION_OID,
            authority_extension_value(&public(&a)),
        ),
        rcgen::CustomExtension::from_oid_content(
            ROTATION_CHAIN_EXTENSION_OID,
            chain_extension_value(&chain),
        ),
    ];
    let cert = params.self_signed(&key).expect("cert");
    assert_eq!(
        rotation_extensions(cert.der()),
        Ok(RotationExtensions {
            authority: Some(public(&a)),
            chain: Some(chain)
        })
    );

    let plain = rcgen::CertificateParams::new(vec!["vyajena2-server".to_owned()])
        .expect("params")
        .self_signed(&key)
        .expect("cert");
    assert_eq!(
        rotation_extensions(plain.der()),
        Ok(RotationExtensions::default())
    );
    assert!(rotation_extensions(&plain.der()[..40]).is_err());
    assert!(rotation_extensions(b"not a certificate").is_err());
}
