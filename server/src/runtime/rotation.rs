//! server-runtime: Rotation commands (change `tls-key-rotation`, design D6, D7).
//! The host-only `rotate-tls` subcommands work on the key folder and the
//! database with no network path:
//!
//! - [`status`]: every non-revoked device as ready, not ready or inactive, and
//!   every federation link as ready or not ready (the readiness gate);
//! - [`prepare`]: makes `tls_key.next.pem` and says its pin and the next
//!   sequence number;
//! - [`commit`]: checks a signed statement and swaps the key and the chain in;
//! - [`AuthorityKey`]: the owner's authority key on the Mac (`sign`, `public`).
//!
//! The authority's private key never reaches the host: [`AuthorityKey`] is only
//! used by `rotate-tls sign` and `rotate-tls public` on the owner's machine.

use std::path::Path;
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::SigningKey;
use protocol::wire_transport::{
    ROTATION_AUTHORITY_LEN, RotationError, RotationStatement, check_next_statement, encode_chain,
    pruned_chain,
};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

use super::Config;
use super::clock::from_unix_millis;
use super::server_keys::{
    self, KEY_FILE_MODE, KeyError, NEXT_TLS_KEY_FILE, ROTATION_CHAIN_FILE, ServerKeys, SpkiPin,
    TLS_KEY_FILE, hex,
};
use crate::store::{Store, StoreError};

/// The prefix of the one-line text form of an authority key.
pub const AUTHORITY_KEY_LINE_PREFIX: &str = "vyajena-rotation-key-v1:";

/// Why a rotation command refused. In every case the key folder is as before.
#[derive(Debug, thiserror::Error)]
pub enum RotateError {
    /// The key folder or one of its files.
    #[error(transparent)]
    Keys(#[from] KeyError),
    /// The server has never started here.
    #[error("no {TLS_KEY_FILE} in {0} (start the server once first)")]
    NoKeys(String),
    /// No authority is installed, so there is nothing to rotate with.
    #[error(
        "no rotation authority in the key folder (deploy installs it once the owner's copy is verified)"
    )]
    NoAuthority,
    /// `commit` without a prepared key.
    #[error("no {NEXT_TLS_KEY_FILE}: run `rotate-tls prepare` first")]
    NotPrepared,
    /// The statement is not hex or does not decode.
    #[error("the statement does not decode: {0}")]
    Undecodable(String),
    /// The statement does not check out.
    #[error("the statement is refused: {0}")]
    Statement(#[from] RotationError),
    /// The key folder's chain is for another server id than the config's.
    #[error("the rotation chain names server {chain:?}, the config {config:?}")]
    ServerId {
        /// From the chain.
        chain: String,
        /// From the config.
        config: String,
    },
    /// The authority key line is not `vyajena-rotation-key-v1:<43 characters>`.
    #[error("the rotation authority key is not in the vyajena-rotation-key-v1 form")]
    KeyLine,
    /// Making the next key failed.
    #[error("generating the next TLS key failed: {0}")]
    Generate(String),
    /// The database could not be opened.
    #[error("cannot open the server database: {0}")]
    OpenDatabase(#[source] StoreError),
    /// A later database error.
    #[error("database error: {0}")]
    Store(#[from] StoreError),
}

/// The owner's rotation authority key: an Ed25519 seed, kept as one line of
/// text, `vyajena-rotation-key-v1:<base64url of the 32-byte seed>`.
pub struct AuthorityKey(SigningKey);

impl std::fmt::Debug for AuthorityKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthorityKey")
            .field("public", &hex(&self.public()))
            .finish_non_exhaustive()
    }
}

impl AuthorityKey {
    /// The key for a 32-byte seed.
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&seed))
    }

    /// Reads the one-line form (surrounding whitespace ignored).
    pub fn from_line(line: &str) -> Result<Self, RotateError> {
        let encoded = line
            .trim()
            .strip_prefix(AUTHORITY_KEY_LINE_PREFIX)
            .ok_or(RotateError::KeyLine)?;
        let seed: [u8; 32] = URL_SAFE_NO_PAD
            .decode(encoded)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(RotateError::KeyLine)?;
        Ok(Self::from_seed(seed))
    }

    /// The one-line form.
    pub fn to_line(&self) -> String {
        format!(
            "{AUTHORITY_KEY_LINE_PREFIX}{}",
            URL_SAFE_NO_PAD.encode(self.0.to_bytes())
        )
    }

    /// The public key, as installed in `tls_rotation_authority.pub`.
    pub fn public(&self) -> [u8; ROTATION_AUTHORITY_LEN] {
        self.0.verifying_key().to_bytes()
    }

    /// Signs a statement; `next_authority` defaults to this key.
    pub fn sign(
        &self,
        server_id: &str,
        seq: u64,
        spki_sha256: SpkiPin,
        next_authority: Option<[u8; ROTATION_AUTHORITY_LEN]>,
    ) -> Result<RotationStatement, RotateError> {
        Ok(RotationStatement::sign(
            &self.0,
            server_id,
            seq,
            spki_sha256,
            next_authority.unwrap_or_else(|| self.public()),
        )?)
    }
}

/// What `prepare` made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prepared {
    /// SHA-256 of the next key's SubjectPublicKeyInfo.
    pub spki_sha256: SpkiPin,
    /// The sequence number the statement must carry.
    pub seq: u64,
}

/// What `commit` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Committed {
    /// The new pin.
    pub spki_sha256: SpkiPin,
    /// The statement's sequence number.
    pub seq: u64,
}

fn loaded(key_dir: &Path) -> Result<ServerKeys, RotateError> {
    if !key_dir.join(TLS_KEY_FILE).exists() {
        return Err(RotateError::NoKeys(key_dir.display().to_string()));
    }
    Ok(ServerKeys::load_or_create(key_dir)?)
}

fn check_server_id(keys: &ServerKeys, server_id: &str) -> Result<(), RotateError> {
    match keys.rotation().and_then(|r| r.server_id()) {
        Some(chain) if chain != server_id => Err(RotateError::ServerId {
            chain: chain.to_owned(),
            config: server_id.to_owned(),
        }),
        _ => Ok(()),
    }
}

/// `rotate-tls prepare`: makes the next TLS key, mode 0600, beside the current
/// one (replacing an earlier prepared one). The current key stays in service.
pub fn prepare(key_dir: &Path, server_id: &str) -> Result<Prepared, RotateError> {
    let keys = loaded(key_dir)?;
    check_server_id(&keys, server_id)?;
    let rotation = keys.rotation().ok_or(RotateError::NoAuthority)?;
    let next = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .map_err(|e| RotateError::Generate(e.to_string()))?;
    server_keys::replace_file(
        &key_dir.join(NEXT_TLS_KEY_FILE),
        next.serialize_pem().as_bytes(),
        KEY_FILE_MODE,
    )?;
    server_keys::sync_dir(key_dir)?;
    let prepared = Prepared {
        spki_sha256: server_keys::spki_sha256(&next),
        seq: rotation.last_seq().saturating_add(1),
    };
    tracing::info!(seq = prepared.seq, "prepared the next TLS key");
    Ok(prepared)
}

/// `rotate-tls commit`: checks `statement` against the current authority, the
/// prepared key, the next sequence number and `server_id`, then writes the new
/// chain and renames the prepared key over `tls_key.pem` (the old private key
/// is gone). The database is not opened. A refused statement changes nothing.
pub fn commit(key_dir: &Path, server_id: &str, statement: &[u8]) -> Result<Committed, RotateError> {
    let keys = loaded(key_dir)?;
    check_server_id(&keys, server_id)?;
    let rotation = keys.rotation().ok_or(RotateError::NoAuthority)?;
    let next = server_keys::read_next_key(key_dir)?.ok_or(RotateError::NotPrepared)?;
    let next_spki = server_keys::spki_sha256(&next);
    let statement = RotationStatement::decode(statement)
        .map_err(|e| RotateError::Undecodable(e.to_string()))?;
    check_next_statement(
        &statement,
        &rotation.current,
        server_id,
        &next_spki,
        rotation.last_seq(),
    )?;
    let seq = statement.seq;
    let chain = pruned_chain(&rotation.root, &rotation.chain, statement);
    server_keys::replace_file(
        &key_dir.join(ROTATION_CHAIN_FILE),
        &encode_chain(&chain),
        KEY_FILE_MODE,
    )?;
    server_keys::rename_into_place(
        &key_dir.join(NEXT_TLS_KEY_FILE),
        &key_dir.join(TLS_KEY_FILE),
    )?;
    server_keys::sync_dir(key_dir)?;
    tracing::info!(seq, "committed a TLS key rotation");
    Ok(Committed {
        spki_sha256: next_spki,
        seq,
    })
}

/// Whether a device or link can follow a rotation (design D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// It reported the server's current authority.
    Ready,
    /// Active within the inactivity period, without reporting it.
    NotReady,
    /// A device not seen within the inactivity period: it does not block.
    Inactive,
}

/// The readiness rule for one device: `reported` is the authority hash it
/// sent at its last authentication, `last_seen` when it was last connected.
pub fn device_readiness(
    reported: Option<&[u8]>,
    current_sha256: &[u8; 32],
    last_seen: SystemTime,
    now: SystemTime,
    inactivity: Duration,
) -> Readiness {
    if reported == Some(current_sha256.as_slice()) {
        return Readiness::Ready;
    }
    let cutoff = now
        .checked_sub(inactivity)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    if last_seen >= cutoff {
        Readiness::NotReady
    } else {
        Readiness::Inactive
    }
}

/// A link is ready once its peer reported this server's authority.
pub fn link_readiness(reported: Option<&[u8]>, current_sha256: &[u8; 32]) -> Readiness {
    if reported == Some(current_sha256.as_slice()) {
        Readiness::Ready
    } else {
        Readiness::NotReady
    }
}

/// What one line of the status is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A device: its user id and device id (hex).
    Device {
        /// `<username>@<server_id>`.
        user: String,
        /// The device id in hex.
        device: String,
    },
    /// A federation link: the peer's server id.
    Link {
        /// The peer's `server_id`.
        peer: String,
    },
}

/// One line of the status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    /// The device or link.
    pub subject: Subject,
    /// Its state.
    pub readiness: Readiness,
    /// Not ready, but its user or peer was named to be stranded.
    pub stranded: bool,
}

/// The readiness report of `rotate-tls status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    /// Every device and link.
    pub entries: Vec<StatusEntry>,
}

impl StatusReport {
    /// Whether a rotation may go ahead: every not-ready device or link was
    /// named to be stranded.
    pub fn passes(&self) -> bool {
        self.entries
            .iter()
            .all(|e| e.readiness != Readiness::NotReady || e.stranded)
    }

    /// The report as printed, one line per device or link.
    pub fn lines(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| {
                let state = match (entry.readiness, entry.stranded) {
                    (Readiness::Ready, _) => "ready",
                    (Readiness::Inactive, _) => "inactive",
                    (Readiness::NotReady, true) => "stranded (needs a new invite)",
                    (Readiness::NotReady, false) => "not ready",
                };
                match &entry.subject {
                    Subject::Device { user, device } => {
                        format!("{state}: device {device} of {user}")
                    }
                    Subject::Link { peer } => format!("{state}: federation link to {peer}"),
                }
            })
            .collect()
    }
}

/// `rotate-tls status`: every non-revoked device and every configured
/// federation link with its readiness. `strand` names users
/// (`<username>@<server_id>`) and peer server ids whose not-ready devices or
/// links the owner accepts to strand.
pub async fn status(
    config: &Config,
    now: SystemTime,
    strand: &[String],
) -> Result<StatusReport, RotateError> {
    let keys = loaded(&config.key_dir)?;
    check_server_id(&keys, &config.server_id)?;
    let current = keys.rotation_authority().ok_or(RotateError::NoAuthority)?;
    let current_sha256: [u8; 32] = Sha256::digest(current).into();
    let store = Store::open_existing(&config.database_path).map_err(RotateError::OpenDatabase)?;
    let server_id = config.server_id.clone();
    let rows = store
        .call(move |conn| Ok(readiness_rows(conn, &server_id)?))
        .await;
    let _ = store.close().await;
    let (devices, reported_links) = rows?;
    let inactivity = config.limits.inactivity_timeout;
    let mut entries = Vec::new();
    for row in devices {
        let readiness = device_readiness(
            row.reported.as_deref(),
            &current_sha256,
            from_unix_millis(row.last_seen),
            now,
            inactivity,
        );
        entries.push(StatusEntry {
            stranded: readiness == Readiness::NotReady && strand.contains(&row.user),
            subject: Subject::Device {
                user: row.user,
                device: hex(&row.device_id),
            },
            readiness,
        });
    }
    for configured in &config.federation_links {
        let peer = configured.link.peer_server_id.clone();
        let reported = reported_links
            .iter()
            .find(|(id, _)| *id == peer)
            .and_then(|(_, hash)| hash.as_deref());
        let readiness = link_readiness(reported, &current_sha256);
        entries.push(StatusEntry {
            stranded: readiness == Readiness::NotReady && strand.contains(&peer),
            subject: Subject::Link { peer },
            readiness,
        });
    }
    Ok(StatusReport { entries })
}

struct DeviceRow {
    user: String,
    device_id: Vec<u8>,
    last_seen: i64,
    reported: Option<Vec<u8>>,
}

type LinkRow = (String, Option<Vec<u8>>);

fn readiness_rows(
    conn: &Connection,
    server_id: &str,
) -> rusqlite::Result<(Vec<DeviceRow>, Vec<LinkRow>)> {
    let mut stmt = conn.prepare(
        "SELECT d.username, d.device_id, coalesce(p.last_seen_at, d.created_at),
                d.tls_rotation_authority_sha256
         FROM devices d LEFT JOIN presence p ON p.device_id = d.device_id
         WHERE d.revoked_at IS NULL
         ORDER BY d.username, d.created_at, d.device_id",
    )?;
    let devices = stmt
        .query_map([], |row| {
            Ok(DeviceRow {
                user: format!("{}@{server_id}", row.get::<_, String>(0)?),
                device_id: row.get(1)?,
                last_seen: row.get(2)?,
                reported: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stmt =
        conn.prepare("SELECT peer_server_id, reported_authority_sha256 FROM federation_link_tls")?;
    let links = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((devices, links))
}
