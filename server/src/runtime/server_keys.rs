//! server-runtime: First start. The server's two private keys, created on first start
//! and reused afterwards (server-core design D6):
//!
//! - `tls_key.pem`: the TLS key (ECDSA P-256, PKCS#8 PEM). The certificate is
//!   self-signed and rebuilt from it on every start; clients pin only the
//!   SHA-256 of its SubjectPublicKeyInfo, so the pin changes only through a TLS
//!   key rotation.
//! - `mls_external_sender_key.pem`: the Ed25519 key (PKCS#8 PEM) the server signs
//!   its MLS external Remove proposals with.
//!
//! Both are written with mode 0600 into a key folder created with mode 0700.
//!
//! TLS key rotation (change `tls-key-rotation`, design D2-D4, D7) adds, all
//! optional:
//!
//! - `tls_rotation_authority.pub`: the rotation authority's public key as 64
//!   lowercase hex digits, installed by deploy. It is the root the statement
//!   chain is verified from; the server never holds the private half.
//! - `tls_rotation_chain.bin`: the encoded statement chain
//!   (`protocol::wire_transport::encode_chain`), written by `rotate-tls commit`.
//! - `tls_key.next.pem`: the key `rotate-tls prepare` made, until a commit
//!   renames it over `tls_key.pem`.
//!
//! At every load the chain is verified strictly from the root and its last
//! statement must name `tls_key.pem`; a load that finds a commit interrupted
//! between writing the chain and renaming the key finishes the rename.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::SigningKey;
use ed25519_dalek::pkcs8::{DecodePrivateKey, EncodePrivateKey, spki::der::pem::LineEnding};
use protocol::wire_transport::{
    ROTATION_AUTHORITY_LEN, RotationStatement, decode_chain, verify_chain,
};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256, PublicKeyData};
use sha2::{Digest, Sha256};

/// File name of the TLS private key in the key folder.
pub const TLS_KEY_FILE: &str = "tls_key.pem";
/// File name of the MLS external sender private key in the key folder.
pub const EXTERNAL_SENDER_KEY_FILE: &str = "mls_external_sender_key.pem";

/// File name of the rotation authority's public key in the key folder.
pub const ROTATION_AUTHORITY_FILE: &str = "tls_rotation_authority.pub";
/// File name of the rotation statement chain in the key folder.
pub const ROTATION_CHAIN_FILE: &str = "tls_rotation_chain.bin";
/// File name of the prepared next TLS key in the key folder.
pub const NEXT_TLS_KEY_FILE: &str = "tls_key.next.pem";

/// Mode of every private key file.
pub const KEY_FILE_MODE: u32 = 0o600;
/// Mode of a key folder the server creates.
pub const KEY_DIR_MODE: u32 = 0o700;

/// SHA-256 of the TLS SubjectPublicKeyInfo: what clients pin.
pub type SpkiPin = [u8; 32];

/// Why the keys could not be loaded or created.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    /// Reading or writing a key file or the key folder failed.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// Only one of the two key files exists. Generating the missing one could
    /// silently replace a key clients or the group already trust, so the
    /// Server stops instead.
    #[error("{missing} is missing but {present} exists; restore it or empty the key folder")]
    Incomplete {
        /// The file that exists.
        present: PathBuf,
        /// The file that does not.
        missing: PathBuf,
    },
    /// A key file is readable or writable by other users.
    #[error("{path} has mode {mode:o}; private keys must have mode 600")]
    Permissions {
        /// The key file.
        path: PathBuf,
        /// Its permission bits.
        mode: u32,
    },
    /// A key file does not hold a key of the expected type.
    #[error("{path} is not a valid {kind} private key: {reason}")]
    Invalid {
        /// The key file.
        path: PathBuf,
        /// What it should hold.
        kind: &'static str,
        /// The parser's complaint.
        reason: String,
    },
    /// The rotation authority or the statement chain in the key folder does
    /// not check out (server-runtime: Rotation statement in the certificate).
    #[error("{path}: the TLS rotation statement is not valid: {reason}")]
    Rotation {
        /// The authority or chain file.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },
    /// Key generation failed.
    #[error("generating the {kind} key failed: {reason}")]
    Generate {
        /// Which key.
        kind: &'static str,
        /// The cause.
        reason: String,
    },
}

/// The rotation authority and statements of the key folder, verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rotation {
    /// The authority the chain is verified from (`tls_rotation_authority.pub`).
    pub root: [u8; ROTATION_AUTHORITY_LEN],
    /// The statements (`tls_rotation_chain.bin`), oldest first; empty before
    /// the first rotation.
    pub chain: Vec<RotationStatement>,
    /// The authority after the chain: what the certificate and invites carry.
    pub current: [u8; ROTATION_AUTHORITY_LEN],
}

impl Rotation {
    /// The sequence of the last statement, 0 before the first rotation.
    pub fn last_seq(&self) -> u64 {
        self.chain.last().map_or(0, |s| s.seq)
    }

    /// The server id the chain names, if it has a statement.
    pub fn server_id(&self) -> Option<&str> {
        self.chain.first().map(|s| s.server_id.as_str())
    }
}

/// The server's private keys, loaded into memory.
pub struct ServerKeys {
    tls_key: KeyPair,
    tls_spki_sha256: SpkiPin,
    external_sender: SigningKey,
    created: bool,
    rotation: Option<Rotation>,
}

impl fmt::Debug for ServerKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerKeys")
            .field("tls_spki_sha256", &hex(&self.tls_spki_sha256))
            .field("created", &self.created)
            .finish_non_exhaustive()
    }
}

impl ServerKeys {
    /// Loads both keys from `dir`, or creates both when neither exists.
    /// Also loads and verifies the rotation files, finishing an interrupted
    /// `rotate-tls commit` first.
    pub fn load_or_create(dir: &Path) -> Result<Self, KeyError> {
        ensure_dir(dir)?;
        let tls_path = dir.join(TLS_KEY_FILE);
        let sender_path = dir.join(EXTERNAL_SENDER_KEY_FILE);
        let root = read_authority(dir)?;
        let chain = read_chain(dir)?;
        if root.is_none() && !chain.is_empty() {
            return Err(KeyError::Rotation {
                path: dir.join(ROTATION_CHAIN_FILE),
                reason: format!("there is a chain but no {ROTATION_AUTHORITY_FILE}"),
            });
        }
        if let Some(root) = &root {
            finish_interrupted_commit(dir, root, &chain)?;
        }

        let mut keys = match (exists(&tls_path)?, exists(&sender_path)?) {
            (false, false) => Self::create(dir, &tls_path, &sender_path),
            (true, true) => Self::load(&tls_path, &sender_path),
            (true, false) => Err(KeyError::Incomplete {
                present: tls_path,
                missing: sender_path,
            }),
            (false, true) => Err(KeyError::Incomplete {
                present: sender_path,
                missing: tls_path,
            }),
        }?;
        if let Some(root) = root {
            let server_id = chain.first().map_or("", |s| s.server_id.as_str());
            let current =
                verify_chain(&root, &chain, server_id, &keys.tls_spki_sha256).map_err(|e| {
                    KeyError::Rotation {
                        path: dir.join(ROTATION_CHAIN_FILE),
                        reason: e.to_string(),
                    }
                })?;
            keys.rotation = Some(Rotation {
                root,
                chain,
                current,
            });
        }
        Ok(keys)
    }

    fn create(dir: &Path, tls_path: &Path, sender_path: &Path) -> Result<Self, KeyError> {
        let tls_key =
            KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|e| KeyError::Generate {
                kind: "TLS",
                reason: e.to_string(),
            })?;

        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| KeyError::Generate {
            kind: "MLS external sender",
            reason: e.to_string(),
        })?;
        let external_sender = SigningKey::from_bytes(&seed);
        seed.fill(0);
        let sender_pem =
            external_sender
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| KeyError::Generate {
                    kind: "MLS external sender",
                    reason: e.to_string(),
                })?;

        write_private(tls_path, tls_key.serialize_pem().as_bytes())?;
        write_private(sender_path, sender_pem.as_bytes())?;
        sync_dir(dir)?;

        Ok(Self::assemble(tls_key, external_sender, true))
    }

    fn load(tls_path: &Path, sender_path: &Path) -> Result<Self, KeyError> {
        let tls_pem = read_private(tls_path)?;
        let tls_key = KeyPair::from_pem(&tls_pem).map_err(|e| KeyError::Invalid {
            path: tls_path.to_path_buf(),
            kind: "TLS",
            reason: e.to_string(),
        })?;
        let sender_pem = read_private(sender_path)?;
        let external_sender =
            SigningKey::from_pkcs8_pem(&sender_pem).map_err(|e| KeyError::Invalid {
                path: sender_path.to_path_buf(),
                kind: "Ed25519",
                reason: e.to_string(),
            })?;
        Ok(Self::assemble(tls_key, external_sender, false))
    }

    fn assemble(tls_key: KeyPair, external_sender: SigningKey, created: bool) -> Self {
        let tls_spki_sha256 = Sha256::digest(tls_key.subject_public_key_info()).into();
        Self {
            tls_key,
            tls_spki_sha256,
            external_sender,
            created,
            rotation: None,
        }
    }

    /// The verified rotation authority and chain, when the key folder holds an
    /// authority.
    pub fn rotation(&self) -> Option<&Rotation> {
        self.rotation.as_ref()
    }

    /// The rotation authority the certificate and invites carry: the root
    /// moved along the chain.
    pub fn rotation_authority(&self) -> Option<[u8; ROTATION_AUTHORITY_LEN]> {
        self.rotation.as_ref().map(|r| r.current)
    }

    /// Whether this call created the keys (first start).
    pub fn created(&self) -> bool {
        self.created
    }

    /// The TLS pin: SHA-256 of the TLS SubjectPublicKeyInfo.
    pub fn tls_spki_sha256(&self) -> SpkiPin {
        self.tls_spki_sha256
    }

    /// The TLS pin as lowercase hex, as logged.
    pub fn tls_spki_sha256_hex(&self) -> String {
        hex(&self.tls_spki_sha256)
    }

    /// The TLS key pair, for building the self-signed certificate.
    pub fn tls_key(&self) -> &KeyPair {
        &self.tls_key
    }

    /// The MLS external sender signing key.
    pub fn external_sender_key(&self) -> &SigningKey {
        &self.external_sender
    }

    /// The MLS external sender public key (32 bytes), as published in
    /// `ServerInfo.external_sender.signature_public_key`.
    pub fn external_sender_public_key(&self) -> [u8; 32] {
        self.external_sender.verifying_key().to_bytes()
    }
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// 64 hex digits as 32 bytes.
pub fn parse_hex32(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (slot, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

/// SHA-256 of a TLS key's SubjectPublicKeyInfo.
pub fn spki_sha256(key: &KeyPair) -> SpkiPin {
    Sha256::digest(key.subject_public_key_info()).into()
}

fn read_authority(dir: &Path) -> Result<Option<[u8; ROTATION_AUTHORITY_LEN]>, KeyError> {
    let path = dir.join(ROTATION_AUTHORITY_FILE);
    if !exists(&path)? {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(io_err(&path))?;
    parse_hex32(&text).map(Some).ok_or(KeyError::Rotation {
        path,
        reason: "the authority is not 64 hex digits".into(),
    })
}

/// The chain in the key folder; empty when there is none.
pub(crate) fn read_chain(dir: &Path) -> Result<Vec<RotationStatement>, KeyError> {
    let path = dir.join(ROTATION_CHAIN_FILE);
    if !exists(&path)? {
        return Ok(Vec::new());
    }
    let bytes = fs::read(&path).map_err(io_err(&path))?;
    decode_chain(&bytes).map_err(|e| KeyError::Rotation {
        path,
        reason: e.to_string(),
    })
}

/// The prepared next key, if there is one.
pub(crate) fn read_next_key(dir: &Path) -> Result<Option<KeyPair>, KeyError> {
    let path = dir.join(NEXT_TLS_KEY_FILE);
    if !exists(&path)? {
        return Ok(None);
    }
    let pem = read_private(&path)?;
    KeyPair::from_pem(&pem)
        .map(Some)
        .map_err(|e| KeyError::Invalid {
            path,
            kind: "TLS",
            reason: e.to_string(),
        })
}

/// A commit writes the chain, then renames the prepared key over
/// `tls_key.pem`. Stopped in between, the chain names the prepared key: verify
/// it and do the rename.
fn finish_interrupted_commit(
    dir: &Path,
    root: &[u8; ROTATION_AUTHORITY_LEN],
    chain: &[RotationStatement],
) -> Result<(), KeyError> {
    let Some(last) = chain.last() else {
        return Ok(());
    };
    let Some(next) = read_next_key(dir)? else {
        return Ok(());
    };
    let next_spki = spki_sha256(&next);
    if last.spki_sha256 != next_spki {
        return Ok(());
    }
    verify_chain(root, chain, &last.server_id, &next_spki).map_err(|e| KeyError::Rotation {
        path: dir.join(ROTATION_CHAIN_FILE),
        reason: e.to_string(),
    })?;
    let next_path = dir.join(NEXT_TLS_KEY_FILE);
    fs::rename(&next_path, dir.join(TLS_KEY_FILE)).map_err(io_err(&next_path))?;
    sync_dir(dir)?;
    tracing::info!(seq = last.seq, "finished an interrupted TLS key rotation");
    Ok(())
}

/// Writes `contents` to `path` through a temporary file and a rename, so the
/// file is either the old or the new one.
pub(crate) fn replace_file(path: &Path, contents: &[u8], mode: u32) -> Result<(), KeyError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    match fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(KeyError::Io {
                path: tmp,
                source: e,
            });
        }
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)
        .map_err(io_err(&tmp))?;
    file.set_permissions(fs::Permissions::from_mode(mode))
        .map_err(io_err(&tmp))?;
    file.write_all(contents).map_err(io_err(&tmp))?;
    file.sync_all().map_err(io_err(&tmp))?;
    fs::rename(&tmp, path).map_err(io_err(&tmp))
}

pub(crate) fn rename_into_place(from: &Path, to: &Path) -> Result<(), KeyError> {
    fs::rename(from, to).map_err(io_err(from))
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> KeyError + '_ {
    move |source| KeyError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn ensure_dir(dir: &Path) -> Result<(), KeyError> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(KEY_DIR_MODE)
        .create(dir)
        .map_err(io_err(dir))
}

fn exists(path: &Path) -> Result<bool, KeyError> {
    path.try_exists().map_err(io_err(path))
}

fn write_private(path: &Path, contents: &[u8]) -> Result<(), KeyError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(KEY_FILE_MODE)
        .open(path)
        .map_err(io_err(path))?;
    // The umask can only remove bits from 0600, but set it exactly anyway.
    file.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE))
        .map_err(io_err(path))?;
    file.write_all(contents).map_err(io_err(path))?;
    file.sync_all().map_err(io_err(path))
}

fn read_private(path: &Path) -> Result<String, KeyError> {
    let mode = fs::metadata(path)
        .map_err(io_err(path))?
        .permissions()
        .mode()
        & 0o777;
    if mode & 0o077 != 0 {
        return Err(KeyError::Permissions {
            path: path.to_path_buf(),
            mode,
        });
    }
    fs::read_to_string(path).map_err(io_err(path))
}

pub(crate) fn sync_dir(dir: &Path) -> Result<(), KeyError> {
    fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(io_err(dir))
}
