//! wire-transport: TLS key rotation and Rotation authority (change
//! `tls-key-rotation`, design D3-D5, D9).
//!
//! A rotation statement says: for server `server_id`, at sequence `seq`, the TLS
//! key is the one whose SubjectPublicKeyInfo hashes to `spki_sha256`, and the
//! authority from now on is `next_authority`. The rotation authority (an Ed25519
//! key the owner keeps off the host) signs it. The server carries the current
//! authority's public key and a short chain of statements in two non-critical
//! extensions of its self-signed certificate; the device core and a federated
//! peer server read them with [`rotation_extensions`] and decide with
//! [`decide_pin`]. The server checks its own chain with [`verify_chain`] at
//! start and a new statement with [`check_next_statement`] at commit.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// Prefix of the bytes the rotation authority signs:
/// `ROTATION_STATEMENT_LABEL || body`, where body is the encoded statement
/// without its signature (TLS key rotation).
pub const ROTATION_STATEMENT_LABEL: &[u8] = b"vyajena2-tls-rotation-v1";

/// The first byte of an encoded statement.
pub const ROTATION_STATEMENT_VERSION: u8 = 1;

/// Length of a rotation authority public key (Ed25519).
pub const ROTATION_AUTHORITY_LEN: usize = 32;

/// Longest server id a statement can name (its length is one byte).
pub const MAX_ROTATION_SERVER_ID_LEN: usize = 255;

/// Most statements a certificate's chain may carry: the latest and every
/// earlier one that changed the authority.
pub const MAX_ROTATION_CHAIN_LEN: usize = 32;

const SIGNATURE_LEN: usize = 64;
const HASH_LEN: usize = 32;
/// version, seq, spki hash, next authority, server id length.
const FIXED_LEN: usize = 1 + 8 + HASH_LEN + ROTATION_AUTHORITY_LEN + 1;

/// Longest encoded statement.
pub const MAX_ROTATION_STATEMENT_LEN: usize =
    FIXED_LEN + MAX_ROTATION_SERVER_ID_LEN + SIGNATURE_LEN;

/// Longest encoded chain: a count byte, then each statement with a two-byte
/// length.
pub const MAX_ROTATION_CHAIN_BYTES: usize =
    1 + MAX_ROTATION_CHAIN_LEN * (2 + MAX_ROTATION_STATEMENT_LEN);

/// The private arc under `2.25` both certificate extensions live under. The
/// `2.25` arc is meant for UUIDs, which are 128-bit; rcgen takes 64-bit arcs, so
/// this is a random 63-bit value (design D4).
const ROTATION_ARC: u64 = 6_476_793_810_953_905_079;

/// Object identifier of the certificate extension carrying the rotation
/// authority's public key (32 raw bytes in an OCTET STRING), as arcs.
pub const ROTATION_AUTHORITY_EXTENSION_OID: &[u64] = &[2, 25, ROTATION_ARC, 1];

/// Object identifier of the certificate extension carrying the statement chain
/// ([`encode_chain`] in an OCTET STRING), as arcs.
pub const ROTATION_CHAIN_EXTENSION_OID: &[u64] = &[2, 25, ROTATION_ARC, 2];

/// Why rotation data was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RotationError {
    /// The bytes do not have the layout this module writes.
    #[error("malformed rotation data: {0}")]
    Malformed(&'static str),
    /// A statement in the chain is not signed by the authority current at its
    /// place in the chain.
    #[error("rotation statement {seq} is not signed by the rotation authority")]
    BadSignature {
        /// The statement's sequence number.
        seq: u64,
    },
    /// Sequence numbers do not go up.
    #[error("rotation statement {seq} does not follow {previous}")]
    Sequence {
        /// The statement's sequence number.
        seq: u64,
        /// The one before it.
        previous: u64,
    },
    /// A statement names another server.
    #[error("rotation statement {seq} names server {found:?}, not {expected:?}")]
    ServerId {
        /// The statement's sequence number.
        seq: u64,
        /// The server id it names.
        found: String,
        /// The server id it should name.
        expected: String,
    },
    /// The last statement names another TLS key.
    #[error("rotation statement {seq} names another TLS key than the current one")]
    KeyMismatch {
        /// The statement's sequence number.
        seq: u64,
    },
}

/// A signed rotation statement (TLS key rotation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotationStatement {
    /// The server it is for.
    pub server_id: String,
    /// Its sequence number: 1 for the first rotation, one more per rotation.
    pub seq: u64,
    /// SHA-256 of the new TLS key's SubjectPublicKeyInfo.
    pub spki_sha256: [u8; HASH_LEN],
    /// The rotation authority from this statement on (normally the signer).
    pub next_authority: [u8; ROTATION_AUTHORITY_LEN],
    /// Ed25519 signature over [`RotationStatement::signing_input`].
    pub signature: [u8; SIGNATURE_LEN],
}

impl RotationStatement {
    /// Signs a statement with the authority's private key. Refuses a server id
    /// that is empty or longer than [`MAX_ROTATION_SERVER_ID_LEN`] bytes.
    pub fn sign(
        authority: &SigningKey,
        server_id: &str,
        seq: u64,
        spki_sha256: [u8; HASH_LEN],
        next_authority: [u8; ROTATION_AUTHORITY_LEN],
    ) -> Result<Self, RotationError> {
        if server_id.is_empty() || server_id.len() > MAX_ROTATION_SERVER_ID_LEN {
            return Err(RotationError::Malformed("server id length"));
        }
        let mut statement = Self {
            server_id: server_id.to_owned(),
            seq,
            spki_sha256,
            next_authority,
            signature: [0; SIGNATURE_LEN],
        };
        statement.signature = authority.sign(&statement.signing_input()).to_bytes();
        Ok(statement)
    }

    fn body(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(FIXED_LEN + self.server_id.len());
        body.push(ROTATION_STATEMENT_VERSION);
        body.extend_from_slice(&self.seq.to_be_bytes());
        body.extend_from_slice(&self.spki_sha256);
        body.extend_from_slice(&self.next_authority);
        // `sign` and `decode` keep the id within one byte's length.
        body.push(u8::try_from(self.server_id.len()).unwrap_or(u8::MAX));
        body.extend_from_slice(self.server_id.as_bytes());
        body
    }

    /// The exact bytes the authority signs: [`ROTATION_STATEMENT_LABEL`]
    /// followed by the encoded statement without its signature.
    pub fn signing_input(&self) -> Vec<u8> {
        let mut input = ROTATION_STATEMENT_LABEL.to_vec();
        input.extend_from_slice(&self.body());
        input
    }

    /// Whether `authority` signed this statement. Strict Ed25519; a weak or
    /// invalid key verifies nothing.
    pub fn verify(&self, authority: &[u8; ROTATION_AUTHORITY_LEN]) -> bool {
        let Ok(key) = VerifyingKey::from_bytes(authority) else {
            return false;
        };
        if key.is_weak() {
            return false;
        }
        key.verify_strict(
            &self.signing_input(),
            &Signature::from_bytes(&self.signature),
        )
        .is_ok()
    }

    /// The fixed-layout encoding: version, `seq` (u64 big-endian),
    /// `spki_sha256`, `next_authority`, the server id's length (one byte) and
    /// bytes, then the signature.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.body();
        bytes.extend_from_slice(&self.signature);
        bytes
    }

    /// Reads [`RotationStatement::encode`]'s output. Any other length, version
    /// or a server id that is not UTF-8 is refused.
    pub fn decode(bytes: &[u8]) -> Result<Self, RotationError> {
        let mut reader = Reader { bytes };
        if reader.byte()? != ROTATION_STATEMENT_VERSION {
            return Err(RotationError::Malformed("unknown statement version"));
        }
        let seq = u64::from_be_bytes(reader.array()?);
        let spki_sha256 = reader.array()?;
        let next_authority = reader.array()?;
        let id_len = usize::from(reader.byte()?);
        if id_len == 0 {
            return Err(RotationError::Malformed("empty server id"));
        }
        let server_id = std::str::from_utf8(reader.take(id_len)?)
            .map_err(|_| RotationError::Malformed("server id is not UTF-8"))?
            .to_owned();
        let signature = reader.array()?;
        if !reader.bytes.is_empty() {
            return Err(RotationError::Malformed(
                "trailing bytes after the statement",
            ));
        }
        Ok(Self {
            server_id,
            seq,
            spki_sha256,
            next_authority,
            signature,
        })
    }
}

/// Encodes a chain: a count byte, then each statement with its length as two
/// big-endian bytes. The caller keeps it within [`MAX_ROTATION_CHAIN_LEN`].
pub fn encode_chain(chain: &[RotationStatement]) -> Vec<u8> {
    let mut bytes = vec![u8::try_from(chain.len()).unwrap_or(u8::MAX)];
    for statement in chain {
        let encoded = statement.encode();
        bytes.extend_from_slice(
            &u16::try_from(encoded.len())
                .unwrap_or(u16::MAX)
                .to_be_bytes(),
        );
        bytes.extend_from_slice(&encoded);
    }
    bytes
}

/// Reads [`encode_chain`]'s output: at least one statement, at most
/// [`MAX_ROTATION_CHAIN_LEN`].
pub fn decode_chain(bytes: &[u8]) -> Result<Vec<RotationStatement>, RotationError> {
    if bytes.len() > MAX_ROTATION_CHAIN_BYTES {
        return Err(RotationError::Malformed("chain too long"));
    }
    let mut reader = Reader { bytes };
    let count = usize::from(reader.byte()?);
    if count == 0 || count > MAX_ROTATION_CHAIN_LEN {
        return Err(RotationError::Malformed("chain length"));
    }
    let mut chain = Vec::with_capacity(count);
    for _ in 0..count {
        let len = usize::from(u16::from_be_bytes(reader.array()?));
        if len > MAX_ROTATION_STATEMENT_LEN {
            return Err(RotationError::Malformed("statement too long"));
        }
        chain.push(RotationStatement::decode(reader.take(len)?)?);
    }
    if !reader.bytes.is_empty() {
        return Err(RotationError::Malformed("trailing bytes after the chain"));
    }
    Ok(chain)
}

/// The content of the authority extension: the key in a DER OCTET STRING.
pub fn authority_extension_value(authority: &[u8; ROTATION_AUTHORITY_LEN]) -> Vec<u8> {
    der_octet_string(authority)
}

/// The content of the chain extension: [`encode_chain`] in a DER OCTET STRING.
pub fn chain_extension_value(chain: &[RotationStatement]) -> Vec<u8> {
    der_octet_string(&encode_chain(chain))
}

fn der_octet_string(content: &[u8]) -> Vec<u8> {
    let mut out = vec![0x04];
    let len = content.len();
    if len < 0x80 {
        out.push(u8::try_from(len).unwrap_or(0));
    } else {
        let be = len.to_be_bytes();
        let skip = be.iter().take_while(|b| **b == 0).count();
        let digits = be.get(skip..).unwrap_or_default();
        out.push(0x80 | u8::try_from(digits.len()).unwrap_or(0));
        out.extend_from_slice(digits);
    }
    out.extend_from_slice(content);
    out
}

/// What a certificate carries for rotation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RotationExtensions {
    /// The authority's public key, when the certificate carries one.
    pub authority: Option<[u8; ROTATION_AUTHORITY_LEN]>,
    /// The statement chain, when the certificate carries one.
    pub chain: Option<Vec<RotationStatement>>,
}

/// Reads the two rotation extensions out of a DER certificate. It walks
/// Certificate, tbsCertificate and the `[3]` extensions as DER; a certificate
/// without extensions yields neither. A malformed certificate, a repeated
/// rotation extension or a malformed value is an error.
pub fn rotation_extensions(cert_der: &[u8]) -> Result<RotationExtensions, RotationError> {
    let authority_oid = oid_content(ROTATION_AUTHORITY_EXTENSION_OID);
    let chain_oid = oid_content(ROTATION_CHAIN_EXTENSION_OID);
    let mut out = RotationExtensions::default();

    let mut outer = Reader { bytes: cert_der };
    let certificate = outer.tlv(0x30)?;
    let mut certificate = Reader { bytes: certificate };
    let tbs = certificate.tlv(0x30)?;
    let mut tbs = Reader { bytes: tbs };
    let mut extensions = None;
    while !tbs.bytes.is_empty() {
        let (tag, content) = tbs.any_tlv()?;
        if tag == 0xA3 {
            extensions = Some(content);
        }
    }
    let Some(extensions) = extensions else {
        return Ok(out);
    };
    let mut wrapper = Reader { bytes: extensions };
    let list = wrapper.tlv(0x30)?;
    if !wrapper.bytes.is_empty() {
        return Err(RotationError::Malformed("trailing bytes after extensions"));
    }
    let mut list = Reader { bytes: list };
    while !list.bytes.is_empty() {
        let mut extension = Reader {
            bytes: list.tlv(0x30)?,
        };
        let oid = extension.tlv(0x06)?;
        let (mut tag, mut content) = extension.any_tlv()?;
        if tag == 0x01 {
            (tag, content) = extension.any_tlv()?;
        }
        if tag != 0x04 || !extension.bytes.is_empty() {
            return Err(RotationError::Malformed("extension layout"));
        }
        if oid == authority_oid.as_slice() {
            if out.authority.is_some() {
                return Err(RotationError::Malformed("repeated authority extension"));
            }
            let mut value = Reader { bytes: content };
            let key = value.tlv(0x04)?;
            if !value.bytes.is_empty() {
                return Err(RotationError::Malformed("authority extension value"));
            }
            out.authority = Some(
                key.try_into()
                    .map_err(|_| RotationError::Malformed("authority is not 32 bytes"))?,
            );
        } else if oid == chain_oid.as_slice() {
            if out.chain.is_some() {
                return Err(RotationError::Malformed("repeated chain extension"));
            }
            let mut value = Reader { bytes: content };
            let chain = value.tlv(0x04)?;
            if !value.bytes.is_empty() {
                return Err(RotationError::Malformed("chain extension value"));
            }
            out.chain = Some(decode_chain(chain)?);
        }
    }
    Ok(out)
}

/// The DER content bytes of an object identifier.
fn oid_content(arcs: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    let (first, second) = match arcs {
        [first, second, ..] => (*first, *second),
        _ => return out,
    };
    push_base128(&mut out, first.saturating_mul(40).saturating_add(second));
    for arc in arcs.iter().skip(2) {
        push_base128(&mut out, *arc);
    }
    out
}

fn push_base128(out: &mut Vec<u8>, value: u64) {
    let mut groups = [0u8; 10];
    let mut n = value;
    let mut len = 0;
    loop {
        if let Some(slot) = groups.get_mut(len) {
            *slot = u8::try_from(n & 0x7f).unwrap_or(0);
        }
        len += 1;
        n >>= 7;
        if n == 0 {
            break;
        }
    }
    for index in (0..len).rev() {
        let group = groups.get(index).copied().unwrap_or(0);
        out.push(if index == 0 { group } else { group | 0x80 });
    }
}

/// A cursor over untrusted bytes: every read is bounds-checked.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], RotationError> {
        if n > self.bytes.len() {
            return Err(RotationError::Malformed("truncated"));
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, RotationError> {
        Ok(self.array::<1>()?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], RotationError> {
        self.take(N)?
            .try_into()
            .map_err(|_| RotationError::Malformed("truncated"))
    }

    /// One DER element: its tag and content. Only single-byte tags and
    /// definite lengths of up to four bytes.
    fn any_tlv(&mut self) -> Result<(u8, &'a [u8]), RotationError> {
        let tag = self.byte()?;
        if tag & 0x1f == 0x1f {
            return Err(RotationError::Malformed("multi-byte DER tag"));
        }
        let first = self.byte()?;
        let len = if first < 0x80 {
            usize::from(first)
        } else {
            let digits = usize::from(first & 0x7f);
            if digits == 0 || digits > 4 {
                return Err(RotationError::Malformed("DER length"));
            }
            let mut len = 0usize;
            for byte in self.take(digits)? {
                len = (len << 8) | usize::from(*byte);
            }
            len
        };
        Ok((tag, self.take(len)?))
    }

    fn tlv(&mut self, expected: u8) -> Result<&'a [u8], RotationError> {
        let (tag, content) = self.any_tlv()?;
        if tag != expected {
            return Err(RotationError::Malformed("unexpected DER tag"));
        }
        Ok(content)
    }
}

/// What a device (or a federated peer server) trusts about a server: the pin,
/// the rotation authority it holds, the highest sequence it accepted, and the
/// server's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldTrust<'a> {
    /// SHA-256 of the pinned TLS SubjectPublicKeyInfo.
    pub pin: [u8; HASH_LEN],
    /// The rotation authority held, if any.
    pub authority: Option<[u8; ROTATION_AUTHORITY_LEN]>,
    /// The highest statement sequence accepted so far (0 before any).
    pub seq: u64,
    /// The server's id: the one a statement must name.
    pub server_id: &'a str,
}

/// What to do with a presented server key (TLS key rotation; Rotation
/// authority).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinDecision {
    /// The key is the pin: accept. Once the handshake completes, store what is
    /// learned: an authority when none was held (or the one a verified
    /// statement for this very key moved to), and a higher sequence when the
    /// chain's last statement verifies and names this key.
    Pinned {
        /// The authority to store, if it changes.
        learn_authority: Option<[u8; ROTATION_AUTHORITY_LEN]>,
        /// The sequence to store, if higher than the stored one.
        learn_seq: Option<u64>,
    },
    /// The key is not the pin but a verified statement vouches for it: accept,
    /// and once the handshake completes store this as the new pin, sequence and
    /// authority.
    Rotated {
        /// SHA-256 of the presented SubjectPublicKeyInfo.
        spki: [u8; HASH_LEN],
        /// The last statement's sequence.
        seq: u64,
        /// The authority after the chain.
        authority: [u8; ROTATION_AUTHORITY_LEN],
    },
    /// Not the pin and not vouched for: a server identity error.
    Refuse,
}

/// The end of a chain walk from a held authority.
struct Walk<'c> {
    authority: [u8; ROTATION_AUTHORITY_LEN],
    /// The last statement, when it was accepted.
    last: Option<&'c RotationStatement>,
}

/// Walks `chain` from `authority`: sequence numbers must go strictly up (else
/// `None`); statements at or below `stored_seq`, for another server, or not
/// signed by the authority current at that point are skipped; an accepted one
/// moves the authority to its `next_authority`.
fn walk<'c>(
    chain: &'c [RotationStatement],
    authority: [u8; ROTATION_AUTHORITY_LEN],
    stored_seq: u64,
    server_id: &str,
) -> Option<Walk<'c>> {
    let mut current = authority;
    let mut previous: Option<u64> = None;
    let mut last = None;
    for statement in chain {
        if previous.is_some_and(|p| statement.seq <= p) {
            return None;
        }
        previous = Some(statement.seq);
        last = None;
        if statement.seq <= stored_seq || statement.server_id != server_id {
            continue;
        }
        if statement.verify(&current) {
            current = statement.next_authority;
            last = Some(statement);
        }
    }
    Some(Walk {
        authority: current,
        last,
    })
}

/// The pin rule a device core and a federated peer server both apply to the
/// key a server presents (wire-transport: TLS key rotation, Rotation
/// authority; server-federation: A link follows the peer's TLS key rotation).
///
/// - The pinned key is accepted. With no authority held, the certificate's
///   authority is learned (trust on continuity). A chain whose last statement
///   names this key and verifies from the held (or just learned) authority
///   raises the stored sequence, so an older key cannot pull the device back.
/// - Another key is accepted only with an authority held and a chain that
///   walks from it to a last statement naming `held.server_id` and this key,
///   with a sequence above `held.seq`. A different authority in the
///   certificate counts for nothing unless the walk reaches it.
pub fn decide_pin(
    presented_spki: &[u8; HASH_LEN],
    held: &HeldTrust<'_>,
    presented: &RotationExtensions,
) -> PinDecision {
    let chain = presented.chain.as_deref().unwrap_or_default();
    if *presented_spki == held.pin {
        let (learn_authority, start) = match (held.authority, presented.authority) {
            (Some(authority), _) => (None, Some(authority)),
            (None, Some(learned)) => (Some(learned), Some(learned)),
            (None, None) => (None, None),
        };
        let walked = start.and_then(|authority| walk(chain, authority, held.seq, held.server_id));
        let mut learn_seq = None;
        let mut learn_authority = learn_authority;
        if let Some(Walk {
            authority,
            last: Some(last),
        }) = walked
            && last.spki_sha256 == *presented_spki
        {
            learn_seq = Some(last.seq);
            if held.authority.is_some_and(|held| held != authority) {
                learn_authority = Some(authority);
            }
        }
        return PinDecision::Pinned {
            learn_authority,
            learn_seq,
        };
    }
    let Some(authority) = held.authority else {
        return PinDecision::Refuse;
    };
    match walk(chain, authority, held.seq, held.server_id) {
        Some(Walk {
            authority,
            last: Some(last),
        }) if last.spki_sha256 == *presented_spki => PinDecision::Rotated {
            spki: *presented_spki,
            seq: last.seq,
            authority,
        },
        _ => PinDecision::Refuse,
    }
}

/// The server's own check of the chain in its key folder (server-runtime:
/// Rotation statement in the certificate): every statement names `server_id`
/// and is signed by the authority current at its place, starting from `root`;
/// sequence numbers go strictly up; the last names `spki_sha256`, the TLS key in
/// service. Returns the authority after the chain: the one the certificate and
/// invites carry. An empty chain is just `root`.
pub fn verify_chain(
    root: &[u8; ROTATION_AUTHORITY_LEN],
    chain: &[RotationStatement],
    server_id: &str,
    spki_sha256: &[u8; HASH_LEN],
) -> Result<[u8; ROTATION_AUTHORITY_LEN], RotationError> {
    let mut current = *root;
    let mut previous = 0u64;
    for statement in chain {
        if statement.seq <= previous {
            return Err(RotationError::Sequence {
                seq: statement.seq,
                previous,
            });
        }
        previous = statement.seq;
        if statement.server_id != server_id {
            return Err(RotationError::ServerId {
                seq: statement.seq,
                found: statement.server_id.clone(),
                expected: server_id.to_owned(),
            });
        }
        if !statement.verify(&current) {
            return Err(RotationError::BadSignature { seq: statement.seq });
        }
        current = statement.next_authority;
    }
    if let Some(last) = chain.last()
        && last.spki_sha256 != *spki_sha256
    {
        return Err(RotationError::KeyMismatch { seq: last.seq });
    }
    Ok(current)
}

/// The check `rotate-tls commit` makes before it changes anything
/// (server-runtime: Rotation commands): the statement names `server_id`, the
/// prepared key and the next sequence number after `last_seq`, and the current
/// authority signed it.
pub fn check_next_statement(
    statement: &RotationStatement,
    current_authority: &[u8; ROTATION_AUTHORITY_LEN],
    server_id: &str,
    prepared_spki: &[u8; HASH_LEN],
    last_seq: u64,
) -> Result<(), RotationError> {
    let expected = last_seq.saturating_add(1);
    if statement.seq != expected {
        return Err(RotationError::Sequence {
            seq: statement.seq,
            previous: last_seq,
        });
    }
    if statement.server_id != server_id {
        return Err(RotationError::ServerId {
            seq: statement.seq,
            found: statement.server_id.clone(),
            expected: server_id.to_owned(),
        });
    }
    if statement.spki_sha256 != *prepared_spki {
        return Err(RotationError::KeyMismatch { seq: statement.seq });
    }
    if !statement.verify(current_authority) {
        return Err(RotationError::BadSignature { seq: statement.seq });
    }
    Ok(())
}

/// The chain the server keeps after a commit: the earlier statements that
/// changed the authority (a device that missed them needs them to reach the
/// current one), then `latest`. `root` is the authority the chain starts from.
pub fn pruned_chain(
    root: &[u8; ROTATION_AUTHORITY_LEN],
    chain: &[RotationStatement],
    latest: RotationStatement,
) -> Vec<RotationStatement> {
    let mut current = *root;
    let mut kept = Vec::new();
    for statement in chain {
        if statement.next_authority != current {
            kept.push(statement.clone());
        }
        current = statement.next_authority;
    }
    kept.push(latest);
    kept
}
