//! External tests for `protocol::wire_transport` (public API only).

use protocol::wire_transport::{
    AUTH_TLS_EXPORTER_LABEL, MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES,
    SESSION_TOKEN_MAX_LIFETIME,
};

// spec: wire-transport/session-authentication
#[test]
fn session_tokens_last_at_most_six_hours() {
    assert_eq!(SESSION_TOKEN_MAX_LIFETIME.as_secs(), 6 * 60 * 60);
}

// spec: wire-transport/session-authentication
#[test]
fn tls_exporter_label_uses_the_exporter_prefix() {
    // RFC 5705 / RFC 8446: application exporter labels start with "EXPORTER-".
    assert!(AUTH_TLS_EXPORTER_LABEL.starts_with(b"EXPORTER-"));
}

// spec: wire-transport/size-limits
#[test]
fn size_caps_are_64_and_256_kib() {
    assert_eq!(MAX_APPLICATION_CIPHERTEXT_BYTES, 64 * 1024);
    assert_eq!(MAX_HANDSHAKE_ENVELOPE_BYTES, 256 * 1024);
}

mod auth_signature {
    use ed25519_dalek::SigningKey;
    use protocol::wire_transport::{
        AUTH_CONTEXT, AuthSignatureError, auth_signing_input, sign_auth_challenge,
        verify_auth_signature,
    };

    const NONCE: [u8; 32] = [7; 32];
    const EXPORTER: [u8; 32] = [9; 32];

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[42; 32])
    }

    // spec: wire-transport/session-authentication
    #[test]
    fn signing_input_is_context_nonce_exporter() {
        let input = auth_signing_input(&NONCE, &EXPORTER);
        assert_eq!(&input[..AUTH_CONTEXT.len()], b"vyajena2-auth-v1");
        assert_eq!(&input[AUTH_CONTEXT.len()..AUTH_CONTEXT.len() + 32], &NONCE);
        assert_eq!(&input[AUTH_CONTEXT.len() + 32..], &EXPORTER);
    }

    // spec: wire-transport/session-authentication
    #[test]
    fn a_signed_challenge_verifies() {
        let key = key();
        let signature = sign_auth_challenge(&key, &NONCE, &EXPORTER);
        assert_eq!(
            verify_auth_signature(
                &key.verifying_key().to_bytes(),
                &NONCE,
                &EXPORTER,
                &signature
            ),
            Ok(())
        );
    }

    // spec: wire-transport/session-authentication
    #[test]
    fn another_connections_exporter_does_not_verify() {
        let key = key();
        let signature = sign_auth_challenge(&key, &NONCE, &EXPORTER);
        let other = [10; 32];
        assert_eq!(
            verify_auth_signature(&key.verifying_key().to_bytes(), &NONCE, &other, &signature),
            Err(AuthSignatureError::BadSignature)
        );
    }

    // spec: wire-transport/session-authentication
    #[test]
    fn another_nonce_or_key_does_not_verify() {
        let key = key();
        let signature = sign_auth_challenge(&key, &NONCE, &EXPORTER);
        let public = key.verifying_key().to_bytes();
        assert_eq!(
            verify_auth_signature(&public, &[8; 32], &EXPORTER, &signature),
            Err(AuthSignatureError::BadSignature)
        );
        let stranger = SigningKey::from_bytes(&[43; 32]).verifying_key().to_bytes();
        assert_eq!(
            verify_auth_signature(&stranger, &NONCE, &EXPORTER, &signature),
            Err(AuthSignatureError::BadSignature)
        );
    }

    // spec: wire-transport/session-authentication
    #[test]
    fn wrong_lengths_are_refused() {
        let key = key();
        let public = key.verifying_key().to_bytes();
        let signature = sign_auth_challenge(&key, &NONCE, &EXPORTER);
        assert_eq!(
            verify_auth_signature(&public, &NONCE[..31], &EXPORTER, &signature),
            Err(AuthSignatureError::InvalidInputLength)
        );
        assert_eq!(
            verify_auth_signature(&public, &NONCE, &EXPORTER[..31], &signature),
            Err(AuthSignatureError::InvalidInputLength)
        );
        assert_eq!(
            verify_auth_signature(&public[..31], &NONCE, &EXPORTER, &signature),
            Err(AuthSignatureError::InvalidAuthKey)
        );
        assert_eq!(
            verify_auth_signature(&public, &NONCE, &EXPORTER, &signature[..63]),
            Err(AuthSignatureError::InvalidSignatureLength)
        );
    }
}

// spec: wire-transport/minimum-app-version-is-enforced
#[test]
fn the_app_version_rides_in_the_user_agent() {
    use protocol::wire_transport::app_version::{from_user_agent, user_agent};
    let header = format!("{} tonic/0.14.2", user_agent("1.15.0+25"));
    assert_eq!(from_user_agent(&header), Some("1.15.0+25"));
    assert_eq!(from_user_agent("tonic/0.14.2"), None);
    assert_eq!(from_user_agent("vyajena-app/ tonic/0.14.2"), None);
    assert_eq!(from_user_agent("vyajena-appx/1.0.0"), None);
}

// spec: wire-transport/minimum-app-version-is-enforced
#[test]
fn versions_compare_as_major_minor_patch() {
    use protocol::wire_transport::app_version::parse;
    assert_eq!(parse("1.15.0+25"), Some([1, 15, 0]));
    assert_eq!(parse("2"), Some([2, 0, 0]));
    assert_eq!(parse("1.2.3.0"), Some([1, 2, 3]));
    assert_eq!(parse("1.2.3.4"), None);
    assert_eq!(parse("1.15.0-beta"), None);
    assert_eq!(parse(""), None);
    assert_eq!(parse("+25"), None);
}

// spec: wire-transport/minimum-app-version-is-enforced
#[test]
fn the_minimum_is_fail_closed_for_the_app() {
    use protocol::wire_transport::app_version::meets_minimum;
    assert!(meets_minimum(Some("1.15.0"), "1.15.0"));
    assert!(meets_minimum(Some("1.15.0+25"), "1.15"));
    assert!(meets_minimum(Some("1.16.0"), "1.15.0"));
    assert!(meets_minimum(Some("2.0.0"), "1.15.0"));
    assert!(!meets_minimum(Some("1.14.9"), "1.15.0"));
    assert!(!meets_minimum(Some("1.9.0"), "1.15.0"));
    assert!(!meets_minimum(None, "1.15.0"));
    assert!(!meets_minimum(Some("newest"), "1.15.0"));
}

// spec: wire-transport/protocol-version-negotiation
#[test]
fn version_8_is_the_only_one() {
    use protocol::wire_transport::{
        PROTOCOL_VERSION, SUPPORTED_PROTOCOL_VERSIONS, negotiate_protocol_version,
    };
    assert_eq!(PROTOCOL_VERSION, 8);
    assert_eq!(SUPPORTED_PROTOCOL_VERSIONS, [8]);
    // Server 0.17.0 lists every version up to 8.
    assert_eq!(
        negotiate_protocol_version(&[1, 2, 3, 4, 5, 6, 7, 8]),
        Some(8)
    );
    assert_eq!(negotiate_protocol_version(&[1, 2, 3, 4, 5, 6, 7]), None);
    assert_eq!(negotiate_protocol_version(&[9]), None);
}

// spec: wire-transport/oldest-supported-app
#[test]
fn a_minimum_below_1_21_0_serves_unsupported_apps() {
    use protocol::wire_transport::app_version::{OLDEST_SUPPORTED_APP, serves_unsupported_apps};
    assert_eq!(OLDEST_SUPPORTED_APP, "1.21.0");
    for min in [None, Some("1.15.0"), Some("1.20.9"), Some("")] {
        assert!(serves_unsupported_apps(min), "{min:?}");
    }
    for min in [Some("1.21.0"), Some("1.21"), Some("1.21.1"), Some("2.0.0")] {
        assert!(!serves_unsupported_apps(min), "{min:?}");
    }
}
