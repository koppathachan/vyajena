//! invite-verified-identity: the user-level attestation format, the
//! shared-secret challenge proof, and the paper-invite TLS pin fingerprint.
//!
//! Like [`crate::device_identity`], this module works on plain bytes and small
//! value types, never generated protobuf or OpenMLS types: the server and the
//! core each decode the wire themselves and call these functions, so the two
//! sides produce and verify byte-for-byte identical signing inputs
//! (server-core design D3).

use argon2::{Algorithm, Argon2, Params, Version};
use ed25519_dalek::{Signer, SigningKey};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::device_identity::{CertificateError, ED25519_SIGNATURE_LEN};

/// Signing context for a user-level attestation, defined once here beside
/// [`crate::device_identity::DEVICE_CERT_CONTEXT`] (Attestation format and
/// signing).
pub const ATTESTATION_CONTEXT: &[u8] = b"vyajena2-attestation-v1";

/// Domain-separation prefix for the challenge-proof salt (design OQ2).
pub const CHALLENGE_SALT_CONTEXT: &[u8] = b"vyajena2-challenge-salt-v1";

/// A challenge answer is at least this many characters (owner-locked; Challenge
/// answer strength and offline-guess resistance).
pub const MIN_CHALLENGE_ANSWER_CHARS: usize = 24;

/// The most bytes an agreed challenge question may be. The question is a short
/// human prompt, never message content; the server rejects a longer one.
pub const MAX_CHALLENGE_QUESTION_BYTES: usize = 512;

/// Argon2id memory cost in KiB (design OQ2: OWASP interactive minimum, 19 MiB).
pub const CHALLENGE_ARGON2_MEM_KIB: u32 = 19456;
/// Argon2id iterations (design OQ2).
pub const CHALLENGE_ARGON2_ITERS: u32 = 2;
/// Argon2id lanes / parallelism (design OQ2).
pub const CHALLENGE_ARGON2_LANES: u32 = 1;
/// Length of the Argon2id-derived key that feeds the proof HMAC.
pub const CHALLENGE_KDF_OUTPUT_LEN: usize = 32;
/// Length of a challenge proof (HMAC-SHA256 output).
pub const CHALLENGE_PROOF_LEN: usize = 32;

/// Bytes of the SPKI hash the paper fingerprint carries (design OQ1): 80 bits,
/// a second-preimage margin over the 64-bit floor while staying writable (16
/// base32 characters, shown in four groups of four).
pub const PIN_FINGERPRINT_BYTES: usize = 10;
/// Length of the canonical (ungrouped) base32 fingerprint string.
pub const PIN_FINGERPRINT_CHARS: usize = 16;

/// What an attestation asserts about the subject's key (Attestation format and
/// signing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttestationKind {
    /// The subject's identity key is verified (carries a [`AttestationMethod`]).
    VerifiedIdentity,
    /// The subject's badge is revoked (no method).
    Revoked,
}

impl AttestationKind {
    /// The byte that encodes the kind in the canonical body. Matches the
    /// non-zero `AttestationKind` proto enum values.
    fn code(self) -> u8 {
        match self {
            AttestationKind::VerifiedIdentity => 1,
            AttestationKind::Revoked => 2,
        }
    }
}

/// How a [`AttestationKind::VerifiedIdentity`] badge was earned (Attestation
/// format and signing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttestationMethod {
    /// Admitted through an ordinary single-use invite (invite-verified).
    Invite,
    /// Answered a shared-secret challenge (challenge-verified, stronger).
    Challenge,
}

impl AttestationMethod {
    /// The byte that encodes the method; `0` stands for "no method", used on a
    /// [`AttestationKind::Revoked`] record. Matches the `AttestationMethod`
    /// proto enum values.
    fn code(method: Option<AttestationMethod>) -> u8 {
        match method {
            None => 0,
            Some(AttestationMethod::Invite) => 1,
            Some(AttestationMethod::Challenge) => 2,
        }
    }
}

/// The two textual parts of a user id (`username@server_id`), borrowed. Keeping
/// the parts separate makes the canonical encoding unambiguous without parsing
/// a joined string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserIdParts<'a> {
    pub username: &'a str,
    pub server_id: &'a str,
}

/// The fields an attestation binds. Both the signer and every verifier build
/// the signing input from exactly these, through [`AttestationFields::body`].
#[derive(Debug, Clone, Copy)]
pub struct AttestationFields<'a> {
    pub signer: UserIdParts<'a>,
    pub subject: UserIdParts<'a>,
    /// The exact subject identity public key attested (Ed25519, 32 bytes).
    pub subject_identity_key: &'a [u8],
    pub kind: AttestationKind,
    /// Set on a `VerifiedIdentity`; `None` on a `Revoked`.
    pub method: Option<AttestationMethod>,
    /// Unix seconds.
    pub issued_at: i64,
}

pub(crate) fn put_len_prefixed(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn put_user_id(out: &mut Vec<u8>, user_id: UserIdParts<'_>) {
    put_len_prefixed(out, user_id.username.as_bytes());
    put_len_prefixed(out, user_id.server_id.as_bytes());
}

impl AttestationFields<'_> {
    /// The canonical, length-prefixed, fixed-order body that is signed. The
    /// encoding is deterministic so the server and the core agree byte for byte
    /// (Attestation format and signing).
    pub fn body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_user_id(&mut out, self.signer);
        put_user_id(&mut out, self.subject);
        put_len_prefixed(&mut out, self.subject_identity_key);
        out.push(self.kind.code());
        out.push(AttestationMethod::code(self.method));
        out.extend_from_slice(&self.issued_at.to_be_bytes());
        out
    }
}

/// The exact bytes an identity key signs for an attestation:
/// [`ATTESTATION_CONTEXT`] followed by the canonical body.
pub fn attestation_signing_input(body: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(ATTESTATION_CONTEXT.len() + body.len());
    input.extend_from_slice(ATTESTATION_CONTEXT);
    input.extend_from_slice(body);
    input
}

/// Signs an attestation body with the signer's identity key (Attestation format
/// and signing).
pub fn sign_attestation(
    signer_identity_key: &SigningKey,
    body: &[u8],
) -> [u8; ED25519_SIGNATURE_LEN] {
    signer_identity_key
        .sign(&attestation_signing_input(body))
        .to_bytes()
}

/// Verifies an attestation `signature` over its canonical `body` against the
/// signer's identity public key. Strict Ed25519, like
/// [`crate::device_identity::verify_device_certificate`], so both sides accept exactly the same
/// signatures. Returns the same [`CertificateError`] kinds.
pub fn verify_attestation(
    signer_identity_public_key: &[u8],
    body: &[u8],
    signature: &[u8],
) -> Result<(), CertificateError> {
    verify_device_certificate_like(
        signer_identity_public_key,
        &attestation_signing_input(body),
        signature,
    )
}

/// Verifies an Ed25519 signature over an arbitrary signing input, reusing the
/// exact strictness and weak-key rejection of
/// [`crate::device_identity::verify_device_certificate`]. (`verify_device_certificate` prepends its own
/// context, so it cannot be called directly here.)
pub(crate) fn verify_device_certificate_like(
    identity_public_key: &[u8],
    signing_input: &[u8],
    signature: &[u8],
) -> Result<(), CertificateError> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let key_bytes: &[u8; 32] = identity_public_key
        .try_into()
        .map_err(|_| CertificateError::InvalidIdentityKey)?;
    let key =
        VerifyingKey::from_bytes(key_bytes).map_err(|_| CertificateError::InvalidIdentityKey)?;
    if key.is_weak() {
        return Err(CertificateError::InvalidIdentityKey);
    }
    let signature =
        Signature::from_slice(signature).map_err(|_| CertificateError::InvalidSignatureLength)?;
    key.verify_strict(signing_input, &signature)
        .map_err(|_| CertificateError::BadSignature)
}

/// Why a challenge proof could not be derived (Challenge invite binds a
/// shared-secret answer to the joiner's key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChallengeError {
    /// The Argon2id key-derivation failed (bad parameters or output length).
    #[error("could not derive the challenge key")]
    KeyDerivation,
}

/// Trims only outer whitespace, preserving inner spacing, as the comparison
/// requires (Challenge answer strength and offline-guess resistance).
pub fn normalize_challenge_answer(answer: &str) -> &str {
    answer.trim()
}

/// Whether a challenge answer is unacceptable, and why, after
/// [`normalize_challenge_answer`]: too short (< [`MIN_CHALLENGE_ANSWER_CHARS`]),
/// or too predictable (a repeated or tiny-alphabet string, by a Shannon-entropy
/// estimate). Case and inner whitespace are significant and are not altered
/// here. This is a floor, not a password-strength oracle; the real defense is
/// length plus Argon2id (design D4). The client enforces it.
pub fn challenge_answer_problem(answer: &str) -> Option<&'static str> {
    let answer = normalize_challenge_answer(answer);
    let char_count = answer.chars().count();
    if char_count < MIN_CHALLENGE_ANSWER_CHARS {
        return Some("must be at least 24 characters");
    }
    let distinct = answer
        .chars()
        .collect::<std::collections::BTreeSet<char>>()
        .len();
    if distinct < 5 {
        return Some("has too few distinct characters");
    }
    if shannon_entropy_bits(answer) < 40.0 {
        return Some("is too predictable; use a longer, less repetitive answer");
    }
    None
}

/// A rough Shannon-entropy estimate (total bits) over the answer's character
/// frequencies: `len * H`, where `H = -Σ p·log2 p`. A single repeated character
/// scores 0; a varied phrase scores well above the floor.
fn shannon_entropy_bits(answer: &str) -> f64 {
    let mut counts = std::collections::BTreeMap::<char, usize>::new();
    let mut total = 0usize;
    for c in answer.chars() {
        *counts.entry(c).or_default() += 1;
        total += 1;
    }
    if total == 0 {
        return 0.0;
    }
    let total_f = total as f64;
    let per_char: f64 = counts
        .values()
        .map(|&count| {
            let p = count as f64 / total_f;
            -p * p.log2()
        })
        .sum();
    per_char * total_f
}

/// The deterministic challenge salt for a subject (design OQ2): derived from the
/// subject user id alone, so any admin device can recompute it with only the
/// agreed answer and the subject's id — no stored per-join state. The subject id
/// is unique per invite (one pending invite per username, single-use), which
/// also separates salts across users.
pub fn challenge_salt(subject: UserIdParts<'_>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(CHALLENGE_SALT_CONTEXT);
    let mut parts = Vec::new();
    put_user_id(&mut parts, subject);
    hasher.update(&parts);
    hasher.finalize().into()
}

fn argon2() -> Argon2<'static> {
    // `Params::new` only fails on out-of-range constants, which are fixed here.
    let params = Params::new(
        CHALLENGE_ARGON2_MEM_KIB,
        CHALLENGE_ARGON2_ITERS,
        CHALLENGE_ARGON2_LANES,
        Some(CHALLENGE_KDF_OUTPUT_LEN),
    )
    .expect("fixed Argon2id parameters are in range");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Derives the key-bound challenge proof the joiner uploads: `HMAC-SHA256(k,
/// identity_public_key)` where `k = Argon2id(answer, salt)` and the salt comes
/// from [`challenge_salt`]. The proof binds the exact identity key, so a server
/// that holds it cannot substitute a different key without re-deriving `k`,
/// which needs the answer (Challenge invite binds a shared-secret answer to the
/// joiner's key). The answer is normalized (outer whitespace trimmed) but
/// otherwise taken as typed.
pub fn challenge_proof(
    answer: &str,
    subject: UserIdParts<'_>,
    identity_public_key: &[u8],
) -> Result<[u8; CHALLENGE_PROOF_LEN], ChallengeError> {
    let answer = normalize_challenge_answer(answer);
    let salt = challenge_salt(subject);
    let mut key = [0u8; CHALLENGE_KDF_OUTPUT_LEN];
    argon2()
        .hash_password_into(answer.as_bytes(), &salt, &mut key)
        .map_err(|_| ChallengeError::KeyDerivation)?;
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(&key).map_err(|_| ChallengeError::KeyDerivation)?;
    mac.update(identity_public_key);
    let tag = mac.finalize().into_bytes();
    let mut proof = [0u8; CHALLENGE_PROOF_LEN];
    proof.copy_from_slice(&tag);
    Ok(proof)
}

/// Whether `proof` is the challenge proof for `answer` over `identity_public_key`
/// for `subject`, compared in constant time. The admin device calls this with
/// the answer it holds to decide whether to mint a `CHALLENGE` attestation
/// (Challenge invite binds a shared-secret answer to the joiner's key).
pub fn verify_challenge_proof(
    answer: &str,
    subject: UserIdParts<'_>,
    identity_public_key: &[u8],
    proof: &[u8],
) -> bool {
    let answer = normalize_challenge_answer(answer);
    let salt = challenge_salt(subject);
    let mut key = [0u8; CHALLENGE_KDF_OUTPUT_LEN];
    if argon2()
        .hash_password_into(answer.as_bytes(), &salt, &mut key)
        .is_err()
    {
        return false;
    }
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(&key) else {
        return false;
    };
    mac.update(identity_public_key);
    mac.verify_slice(proof).is_ok()
}

/// The canonical, ungrouped fingerprint of a TLS SPKI pin: base32 (RFC 4648, no
/// padding) of the first [`PIN_FINGERPRINT_BYTES`] bytes of the SPKI SHA-256,
/// uppercase. `tls_spki_sha256` is the 32-byte pin; a shorter input yields a
/// shorter (still well-defined) fingerprint, but a paper invite always carries
/// the full 32-byte pin's fingerprint.
pub fn pin_fingerprint_canonical(tls_spki_sha256: &[u8]) -> String {
    let take = tls_spki_sha256.len().min(PIN_FINGERPRINT_BYTES);
    data_encoding::BASE32_NOPAD.encode(&tls_spki_sha256[..take])
}

/// The paper rendering of a pin fingerprint: the canonical fingerprint in four
/// hyphen-separated groups of four, e.g. `AB2C-4DEF-GH5J-6KLM` (design OQ1).
pub fn pin_fingerprint_grouped(tls_spki_sha256: &[u8]) -> String {
    let canonical = pin_fingerprint_canonical(tls_spki_sha256);
    canonical
        .as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("-")
}

/// Normalizes a typed fingerprint for comparison: drops ASCII whitespace and
/// hyphens and uppercases, so the hyphenated paper form and a plain typed form
/// compare equal. Also maps the digits `0`/`1`/`8` that writers confuse with
/// `O`/`I`/`B` — base32 (RFC 4648) has no `0`/`1`/`8`, so this forgives the
/// common slips.
pub(crate) fn normalize_typed_fingerprint(typed: &str) -> String {
    typed
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '-')
        .map(|c| match c.to_ascii_uppercase() {
            '0' => 'O',
            '1' => 'I',
            '8' => 'B',
            other => other,
        })
        .collect()
}

/// Whether a `typed` fingerprint matches the pin's fingerprint, tolerating
/// hyphenation, whitespace and case. The paper path verifies the server's
/// presented certificate's SPKI SHA-256 against the typed fingerprint before
/// registering, so pinned TLS holds with no trust-on-first-use (Paper invite is
/// typeable and preserves pinned TLS). The client enforces this.
pub fn pin_fingerprint_matches(tls_spki_sha256: &[u8], typed: &str) -> bool {
    let expected = pin_fingerprint_canonical(tls_spki_sha256);
    let typed = normalize_typed_fingerprint(typed);
    // Constant-timeness is not needed: the pin and fingerprint are public.
    !typed.is_empty() && typed == expected
}
