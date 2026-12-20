//! `push-open`: seals and opens the referee's per-device game pushes (change
//! `referee-game-push`, design D9-D11).
//!
//! - The referee calls [`seal`] with a device's game push key.
//! - A device calls [`open`] (or [`open_encoded`] with the push's base64url `k`
//!   and `e`): the Android path through the bridge, the iOS notification
//!   extension through the one C function in [`ffi`].
//!
//! No MLS, no SQLite, no network: only the AEAD, the padding and the key lookup.
//! [`GamePushKeys`] keeps each device's keys in the OS key store, named by key id,
//! so the extension finds a key from the push alone.

#![deny(unsafe_code)]

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use keyring_core::{CredentialStore, Entry};
use prost::Message as _;
use protocol::game_push::{
    GAME_PUSH_BODY_PADDED_BYTES, GAME_PUSH_KEY_BYTES, GAME_PUSH_NONCE_BYTES, GamePushKind,
    SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES, cut_room_name, pad, push_aad, unpad,
};
use zeroize::Zeroizing;

#[allow(
    unsafe_code,
    reason = "the C ABI for the iOS notification extension (design D11)"
)]
pub mod ffi;
pub mod pb;

/// The key store service of every game push key entry.
pub const KEYCHAIN_SERVICE: &str = "vyajena2-game-push";

/// The keychain access group the app and its notification extension share
/// (design D10, spike S2): `<TeamID>.<bundle id>.gamepush`.
pub const IOS_ACCESS_GROUP: &str = "XMVHK3YASX.com.purplechaamba.vyajena.gamepush";

/// The accessibility of game push keys on iOS, so the extension reads them while
/// the phone is locked (after first unlock). Every other key keeps
/// `WhenUnlockedThisDeviceOnly`.
pub const IOS_ACCESS_POLICY: &str = "AfterFirstUnlockThisDeviceOnly";

/// A secret key's bytes.
pub type Secret = Zeroizing<Vec<u8>>;

/// Why a game push could not be sealed or opened.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The key is not [`GAME_PUSH_KEY_BYTES`] long.
    #[error("the game push key has the wrong length")]
    KeyLength,
    /// The key id is not [`SEALED_PUSH_KID_BYTES`] long.
    #[error("the game push key id has the wrong length")]
    KidLength,
    /// The ciphertext is not [`SEALED_PUSH_CIPHERTEXT_BYTES`] long.
    #[error("the sealed game push has the wrong length")]
    CiphertextLength,
    /// `k` or `e` is not base64url.
    #[error("the game push is not base64url")]
    Encoding,
    /// The body does not fit the padded size.
    #[error("the game push body is too large")]
    TooLarge,
    /// The AEAD failed: wrong key, wrong key id or tampered.
    #[error("the game push does not open")]
    Open,
    /// The plaintext is not a padded `GamePushBody` of a known kind.
    #[error("the game push body is malformed")]
    Malformed,
    /// No key is stored under the push's key id.
    #[error("no game push key for this key id")]
    UnknownKey,
    /// No randomness for a nonce or a key.
    #[error("no randomness: {0}")]
    Random(String),
    /// The OS key store failed.
    #[error("key store error: {0}")]
    KeyStore(String),
}

/// What an opened game push says: never a sender, board, score or move.
#[derive(Clone, PartialEq, Eq)]
pub struct GamePushView {
    /// What happened.
    pub kind: GamePushKind,
    /// The game group's MLS group id, for the tap.
    pub group_id: Vec<u8>,
    /// The game group's name (at most 64 bytes).
    pub room_name: String,
    /// The game's id.
    pub game_id: Vec<u8>,
}

impl fmt::Debug for GamePushView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GamePushView")
            .field("kind", &self.kind)
            .field("group_id_len", &self.group_id.len())
            .finish_non_exhaustive()
    }
}

impl GamePushView {
    /// The notification text: "Your turn in {room}", "New move in {room}" or
    /// "Game over in {room}".
    pub fn text(&self) -> String {
        self.kind.text(&self.room_name)
    }
}

/// A fresh random `(kid, key)` pair for one referee.
pub fn new_key() -> Result<([u8; SEALED_PUSH_KID_BYTES], Secret), Error> {
    let mut kid = [0u8; SEALED_PUSH_KID_BYTES];
    let mut key = Zeroizing::new(vec![0u8; GAME_PUSH_KEY_BYTES]);
    getrandom::fill(&mut kid).map_err(|e| Error::Random(e.to_string()))?;
    getrandom::fill(&mut key).map_err(|e| Error::Random(e.to_string()))?;
    Ok((kid, key))
}

/// game-push: The game push payload is sealed per device. Seals `body` (its room
/// name cut to 64 bytes) for the device holding `key`: `nonce ‖ AEAD(key, nonce,
/// GAME_PUSH_AEAD_LABEL ‖ kid, pad(body, 256))`, exactly
/// [`SEALED_PUSH_CIPHERTEXT_BYTES`].
pub fn seal(key: &[u8], kid: &[u8], body: &pb::GamePushBody) -> Result<Vec<u8>, Error> {
    let cipher = cipher(key)?;
    check_kid(kid)?;
    let mut body = body.clone();
    body.room_name = cut_room_name(&body.room_name).to_owned();
    let plaintext = Zeroizing::new(
        pad(&body.encode_to_vec(), GAME_PUSH_BODY_PADDED_BYTES).ok_or(Error::TooLarge)?,
    );
    let mut nonce = [0u8; GAME_PUSH_NONCE_BYTES];
    getrandom::fill(&mut nonce).map_err(|e| Error::Random(e.to_string()))?;
    let aad = push_aad(kid);
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| Error::Open)?;
    let mut out = Vec::with_capacity(SEALED_PUSH_CIPHERTEXT_BYTES);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    if out.len() != SEALED_PUSH_CIPHERTEXT_BYTES {
        return Err(Error::CiphertextLength);
    }
    Ok(out)
}

/// Opens a sealed game push with the device's `key` for `kid`.
pub fn open(key: &[u8], kid: &[u8], ciphertext: &[u8]) -> Result<GamePushView, Error> {
    let cipher = cipher(key)?;
    check_kid(kid)?;
    if ciphertext.len() != SEALED_PUSH_CIPHERTEXT_BYTES {
        return Err(Error::CiphertextLength);
    }
    let (nonce, sealed) = ciphertext
        .split_at_checked(GAME_PUSH_NONCE_BYTES)
        .ok_or(Error::CiphertextLength)?;
    let aad = push_aad(kid);
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: sealed,
                    aad: &aad,
                },
            )
            .map_err(|_| Error::Open)?,
    );
    let encoded = unpad(&plaintext).ok_or(Error::Malformed)?;
    let body = pb::GamePushBody::decode(encoded).map_err(|_| Error::Malformed)?;
    let kind = match pb::GamePushKind::try_from(body.kind) {
        Ok(pb::GamePushKind::YourTurn) => GamePushKind::YourTurn,
        Ok(pb::GamePushKind::Move) => GamePushKind::Move,
        Ok(pb::GamePushKind::GameOver) => GamePushKind::GameOver,
        _ => return Err(Error::Malformed),
    };
    Ok(GamePushView {
        kind,
        group_id: body.group_id,
        room_name: cut_room_name(&body.room_name).to_owned(),
        game_id: body.game_id,
    })
}

/// Opens a game push from its base64url `k` (key id) and `e` (ciphertext), with
/// the key `keys` holds for that key id.
pub fn open_encoded(keys: &dyn GamePushKeys, k: &str, e: &str) -> Result<GamePushView, Error> {
    let kid = URL_SAFE_NO_PAD.decode(k).map_err(|_| Error::Encoding)?;
    let ciphertext = URL_SAFE_NO_PAD.decode(e).map_err(|_| Error::Encoding)?;
    check_kid(&kid)?;
    let key = keys.get(&kid)?.ok_or(Error::UnknownKey)?;
    open(&key, &kid, &ciphertext)
}

/// Opens a game push the way the iOS notification extension does: the key from
/// the shared keychain group (design D10). Off iOS there is no such store.
pub fn open_for_extension(k: &str, e: &str) -> Result<GamePushView, Error> {
    #[cfg(target_os = "ios")]
    {
        open_encoded(&KeyringGamePushKeys::ios_shared()?, k, e)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (k, e);
        Err(Error::KeyStore(
            "no shared keychain on this platform".into(),
        ))
    }
}

fn cipher(key: &[u8]) -> Result<ChaCha20Poly1305, Error> {
    if key.len() != GAME_PUSH_KEY_BYTES {
        return Err(Error::KeyLength);
    }
    Ok(ChaCha20Poly1305::new(Key::from_slice(key)))
}

fn check_kid(kid: &[u8]) -> Result<(), Error> {
    if kid.len() == SEALED_PUSH_KID_BYTES {
        Ok(())
    } else {
        Err(Error::KidLength)
    }
}

/// game-push: Each device holds its own game push key. Where a device keeps its
/// game push keys, by key id.
pub trait GamePushKeys: Send + Sync + fmt::Debug {
    /// The key stored for `kid`, if any.
    fn get(&self, kid: &[u8]) -> Result<Option<Secret>, Error>;
    /// Stores `key` for `kid`.
    fn set(&self, kid: &[u8], key: &[u8]) -> Result<(), Error>;
    /// Deletes the key for `kid`; a missing key is not an error.
    fn delete(&self, kid: &[u8]) -> Result<(), Error>;
}

/// The entry name of the key for `kid`: `game-push/<hex kid>`.
pub fn entry_user(kid: &[u8]) -> String {
    let mut out = String::from("game-push/");
    for b in kid {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Game push keys in a `keyring-core` store: service [`KEYCHAIN_SERVICE`], user
/// [`entry_user`].
pub struct KeyringGamePushKeys {
    store: Arc<CredentialStore>,
    modifiers: HashMap<&'static str, &'static str>,
}

impl fmt::Debug for KeyringGamePushKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyringGamePushKeys")
            .field("modifiers", &self.modifiers)
            .finish_non_exhaustive()
    }
}

impl KeyringGamePushKeys {
    /// Keys in `store`, each entry built with `modifiers`.
    pub fn with_store(
        store: Arc<CredentialStore>,
        modifiers: &[(&'static str, &'static str)],
    ) -> Self {
        Self {
            store,
            modifiers: modifiers.iter().copied().collect(),
        }
    }

    /// The iOS keychain access group shared with the notification extension,
    /// entries [`IOS_ACCESS_POLICY`] (design D10).
    #[cfg(target_os = "ios")]
    pub fn ios_shared() -> Result<Self, Error> {
        let config = HashMap::from([("access-group", IOS_ACCESS_GROUP)]);
        let store = apple_native_keyring_store::protected::Store::new_with_configuration(&config)
            .map_err(|e| Error::KeyStore(e.to_string()))?;
        Ok(Self::with_store(
            store,
            &[("access-policy", IOS_ACCESS_POLICY)],
        ))
    }

    fn entry(&self, kid: &[u8]) -> Result<Entry, Error> {
        let modifiers = (!self.modifiers.is_empty()).then_some(&self.modifiers);
        self.store
            .build(KEYCHAIN_SERVICE, &entry_user(kid), modifiers)
            .map_err(|e| Error::KeyStore(e.to_string()))
    }
}

impl GamePushKeys for KeyringGamePushKeys {
    fn get(&self, kid: &[u8]) -> Result<Option<Secret>, Error> {
        match self.entry(kid)?.get_secret() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error::KeyStore(e.to_string())),
        }
    }

    fn set(&self, kid: &[u8], key: &[u8]) -> Result<(), Error> {
        self.entry(kid)?
            .set_secret(key)
            .map_err(|e| Error::KeyStore(e.to_string()))
    }

    fn delete(&self, kid: &[u8]) -> Result<(), Error> {
        match self.entry(kid)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(Error::KeyStore(e.to_string())),
        }
    }
}

/// Game push keys in memory (desktop cores, which get no pushes, and tests).
#[derive(Debug, Default)]
pub struct MemoryGamePushKeys {
    keys: std::sync::Mutex<HashMap<Vec<u8>, Secret>>,
}

impl GamePushKeys for MemoryGamePushKeys {
    fn get(&self, kid: &[u8]) -> Result<Option<Secret>, Error> {
        let keys = self
            .keys
            .lock()
            .map_err(|_| Error::KeyStore("poisoned".into()))?;
        Ok(keys.get(kid).cloned())
    }

    fn set(&self, kid: &[u8], key: &[u8]) -> Result<(), Error> {
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| Error::KeyStore("poisoned".into()))?;
        keys.insert(kid.to_vec(), Zeroizing::new(key.to_vec()));
        Ok(())
    }

    fn delete(&self, kid: &[u8]) -> Result<(), Error> {
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| Error::KeyStore("poisoned".into()))?;
        keys.remove(kid);
        Ok(())
    }
}
