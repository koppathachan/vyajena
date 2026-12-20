//! game-push: the device's and the referee's side of referee game pushes (change
//! `referee-game-push`): hello acceptance, the registration's HPKE sealing and
//! its binding, the registration state machine's "is a send due" rule, and the
//! referee's key pair. Pure functions over bytes and plain values, so the rules
//! are fast-tested without a server; the I/O lives in [`crate::Client`].

use std::time::SystemTime;

use openmls_rust_crypto::RustCrypto;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::types::{HpkeAeadType, HpkeCiphertext, HpkeConfig, HpkeKdfType, HpkeKemType};
use prost::Message as _;
use protocol::game_push::{
    GAME_PUSH_KEY_BYTES, GAME_PUSH_REG_PADDED_BYTES, GamePushSetting, REFEREE_KEY_ID_BYTES,
    REFEREE_PUBLIC_KEY_BYTES, SEALED_PUSH_KID_BYTES, pad, registration_info, unpad,
};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::events::{PushPlatform, UserId};
use crate::pb;

/// What a sealed game push says, opened on this device, and why one did not open.
pub use protocol::game_push::GamePushKind;
pub use push_open::{Error as PushOpenError, GamePushView};

/// The HPKE suite of a registration (design D6): base mode, DHKEM(X25519,
/// HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305.
const HPKE: HpkeConfig = HpkeConfig(
    HpkeKemType::DhKem25519,
    HpkeKdfType::HkdfSha256,
    HpkeAeadType::ChaCha20Poly1305,
);

/// Why game push bytes were refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GamePushError {
    /// A hello whose sender is not the group's referee, in a group that is not
    /// a game group, while the gate is closed, or with malformed key bytes.
    #[error("the referee hello is not acceptable: {0}")]
    Hello(HelloRefusal),
    /// A registration that does not open: the wrong key, another group, sender
    /// or device, or tampered.
    #[error("the registration does not open")]
    Open,
    /// The registration is not a padded `GamePushRegistration`.
    #[error("the registration is malformed")]
    Malformed,
    /// The crypto library failed.
    #[error("crypto failure: {0}")]
    Crypto(String),
    /// No randomness.
    #[error("no randomness: {0}")]
    Random(String),
}

/// Why a hello is dropped (The referee announces its push key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloRefusal {
    /// The group is not a game group (`0xF0A4`).
    NotGameGroup,
    /// The group names no referee.
    NoReferee,
    /// The MLS sender's user is not the group's `referee_user_id`.
    NotReferee,
    /// Not every leaf lists `0xF0A7`.
    GateClosed,
    /// The public key or key id has the wrong length.
    Malformed,
}

impl std::fmt::Display for HelloRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            HelloRefusal::NotGameGroup => "not a game group",
            HelloRefusal::NoReferee => "the group names no referee",
            HelloRefusal::NotReferee => "the sender is not the group's referee",
            HelloRefusal::GateClosed => "not every member's app lists 0xF0A7",
            HelloRefusal::Malformed => "malformed key bytes",
        })
    }
}

/// A referee's accepted push key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefereeKey {
    /// The X25519 public key.
    pub public_key: Vec<u8>,
    /// Its id.
    pub key_id: Vec<u8>,
}

/// What a device knows about a group when a hello arrives.
#[derive(Debug, Clone, Copy)]
pub struct HelloContext<'a> {
    /// The group carries `0xF0A4`.
    pub is_game_group: bool,
    /// The group's `GroupSettings.referee_user_id`, if any.
    pub referee: Option<&'a str>,
    /// The MLS sender's user.
    pub sender: &'a str,
    /// Every leaf lists `0xF0A7` ([`protocol::game_push::gate_open`]).
    pub gate_open: bool,
}

/// game-push: The referee announces its push key. Accepts a hello only from the
/// group's referee, in a game group, while the gate holds, with well-formed key
/// bytes.
pub fn accept_hello(
    context: &HelloContext<'_>,
    public_key: &[u8],
    key_id: &[u8],
) -> Result<RefereeKey, HelloRefusal> {
    if !context.is_game_group {
        return Err(HelloRefusal::NotGameGroup);
    }
    let Some(referee) = context.referee.filter(|r| !r.is_empty()) else {
        return Err(HelloRefusal::NoReferee);
    };
    if referee != context.sender {
        return Err(HelloRefusal::NotReferee);
    }
    if !context.gate_open {
        return Err(HelloRefusal::GateClosed);
    }
    if public_key.len() != REFEREE_PUBLIC_KEY_BYTES || key_id.len() != REFEREE_KEY_ID_BYTES {
        return Err(HelloRefusal::Malformed);
    }
    Ok(RefereeKey {
        public_key: public_key.to_vec(),
        key_id: key_id.to_vec(),
    })
}

/// One device's registration: what the referee learns from it.
#[derive(Clone, PartialEq, Eq)]
pub struct Registration {
    /// The push platform.
    pub platform: PushPlatform,
    /// The push token.
    pub token: String,
    /// The APNs topic or the Android package.
    pub app_id: String,
    /// The device's game push key id.
    pub kid: Vec<u8>,
    /// The device's game push key.
    pub key: Zeroizing<Vec<u8>>,
    /// The user's setting.
    pub setting: GamePushSetting,
    /// When the user chose it.
    pub setting_set_at: SystemTime,
    /// Whether the user muted this group or the app.
    pub muted: bool,
    /// The device opts out or logs out.
    pub unregister: bool,
}

impl std::fmt::Debug for Registration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registration")
            .field("platform", &self.platform)
            .field("setting", &self.setting)
            .field("muted", &self.muted)
            .field("unregister", &self.unregister)
            .finish_non_exhaustive()
    }
}

impl Registration {
    fn to_pb(&self) -> pb::GamePushRegistration {
        pb::GamePushRegistration {
            token: Some(pb::PushToken {
                platform: match self.platform {
                    PushPlatform::Fcm => pb::PushPlatform::Fcm,
                    PushPlatform::Apns => pb::PushPlatform::Apns,
                } as i32,
                token: self.token.clone(),
            }),
            app_id: self.app_id.clone(),
            push_kid: self.kid.clone(),
            push_key: self.key.to_vec(),
            setting: setting_to_pb(self.setting) as i32,
            setting_set_at: Some(crate::identity::certificate::timestamp(self.setting_set_at)),
            muted: self.muted,
            unregister: self.unregister,
        }
    }

    fn from_pb(reg: pb::GamePushRegistration) -> Option<Self> {
        let token = reg.token?;
        let platform = match pb::PushPlatform::try_from(token.platform).ok()? {
            pb::PushPlatform::Fcm => PushPlatform::Fcm,
            pb::PushPlatform::Apns => PushPlatform::Apns,
            pb::PushPlatform::Unspecified => return None,
        };
        if !reg.unregister
            && (reg.push_kid.len() != SEALED_PUSH_KID_BYTES
                || reg.push_key.len() != GAME_PUSH_KEY_BYTES
                || token.token.is_empty())
        {
            return None;
        }
        Some(Self {
            platform,
            token: token.token,
            app_id: reg.app_id,
            kid: reg.push_kid,
            key: Zeroizing::new(reg.push_key),
            setting: setting_from_pb(reg.setting),
            setting_set_at: reg.setting_set_at.as_ref().map_or(
                SystemTime::UNIX_EPOCH,
                crate::identity::certificate::from_timestamp,
            ),
            muted: reg.muted,
            unregister: reg.unregister,
        })
    }

    /// A digest of everything this registration says plus the referee key it
    /// goes to: a device sends again only when this changes (Devices register
    /// sealed to the referee: "and not otherwise").
    pub fn fingerprint(&self, referee_key_id: &[u8]) -> Vec<u8> {
        let mut hash = Sha256::new();
        hash.update(referee_key_id);
        hash.update(self.to_pb().encode_to_vec());
        hash.finalize().to_vec()
    }
}

fn setting_to_pb(setting: GamePushSetting) -> pb::GamePushSetting {
    match setting {
        GamePushSetting::MyTurn => pb::GamePushSetting::MyTurn,
        GamePushSetting::EveryMove => pb::GamePushSetting::EveryMove,
    }
}

fn setting_from_pb(value: i32) -> GamePushSetting {
    match pb::GamePushSetting::try_from(value) {
        Ok(pb::GamePushSetting::EveryMove) => GamePushSetting::EveryMove,
        _ => GamePushSetting::MyTurn,
    }
}

/// Who sent a registration, as the MLS sender says.
#[derive(Debug, Clone, Copy)]
pub struct RegistrationSender<'a> {
    /// The game group's MLS group id.
    pub group_id: &'a [u8],
    /// The sending user.
    pub user: &'a UserId,
    /// The sending device.
    pub device: &'a [u8],
}

/// A sealed registration (`SealedToReferee`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedRegistration {
    /// The referee key it is sealed to.
    pub key_id: Vec<u8>,
    /// The HPKE encapsulated key.
    pub enc: Vec<u8>,
    /// The HPKE ciphertext.
    pub ciphertext: Vec<u8>,
}

/// game-push: Devices register sealed to the referee. Seals `registration`,
/// padded to [`GAME_PUSH_REG_PADDED_BYTES`], to the referee's `key`, with the
/// HPKE `info` binding the group, the sender and its device and the key id.
pub fn seal_registration(
    key: &RefereeKey,
    sender: &RegistrationSender<'_>,
    registration: &Registration,
) -> Result<SealedRegistration, GamePushError> {
    let plaintext = Zeroizing::new(
        pad(
            &registration.to_pb().encode_to_vec(),
            GAME_PUSH_REG_PADDED_BYTES,
        )
        .ok_or(GamePushError::Malformed)?,
    );
    let info = registration_info(
        sender.group_id,
        &sender.user.to_string(),
        sender.device,
        &key.key_id,
    );
    let sealed = RustCrypto::default()
        .hpke_seal(HPKE, &key.public_key, &info, &[], &plaintext)
        .map_err(|e| GamePushError::Crypto(format!("{e:?}")))?;
    Ok(SealedRegistration {
        key_id: key.key_id.clone(),
        enc: sealed.kem_output.as_slice().to_vec(),
        ciphertext: sealed.ciphertext.as_slice().to_vec(),
    })
}

/// game-push: Only the referee can read a registration. Opens `sealed` with the
/// referee's `private_key`, bound to the group and the MLS sender it arrived
/// with; a copy sent by another member or into another group does not open.
pub fn open_registration(
    private_key: &[u8],
    sender: &RegistrationSender<'_>,
    sealed: &SealedRegistration,
) -> Result<Registration, GamePushError> {
    let info = registration_info(
        sender.group_id,
        &sender.user.to_string(),
        sender.device,
        &sealed.key_id,
    );
    let ciphertext = HpkeCiphertext {
        kem_output: sealed.enc.clone().into(),
        ciphertext: sealed.ciphertext.clone().into(),
    };
    let plaintext = Zeroizing::new(
        RustCrypto::default()
            .hpke_open(HPKE, &ciphertext, private_key, &info, &[])
            .map_err(|_| GamePushError::Open)?,
    );
    let body = unpad(&plaintext).ok_or(GamePushError::Malformed)?;
    let decoded = pb::GamePushRegistration::decode(body).map_err(|_| GamePushError::Malformed)?;
    Registration::from_pb(decoded).ok_or(GamePushError::Malformed)
}

/// A referee's HPKE key pair (design D4).
pub struct RefereeKeyPair {
    /// The X25519 private key.
    pub private_key: Zeroizing<Vec<u8>>,
    /// The X25519 public key.
    pub public_key: Vec<u8>,
    /// Its random id.
    pub key_id: Vec<u8>,
}

impl std::fmt::Debug for RefereeKeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefereeKeyPair").finish_non_exhaustive()
    }
}

/// A fresh referee key pair with a random key id.
pub fn new_referee_key() -> Result<RefereeKeyPair, GamePushError> {
    let mut ikm = Zeroizing::new([0u8; 32]);
    let mut key_id = vec![0u8; REFEREE_KEY_ID_BYTES];
    getrandom::fill(ikm.as_mut_slice()).map_err(|e| GamePushError::Random(e.to_string()))?;
    getrandom::fill(&mut key_id).map_err(|e| GamePushError::Random(e.to_string()))?;
    let pair = RustCrypto::default()
        .derive_hpke_keypair(HPKE, ikm.as_slice())
        .map_err(|e| GamePushError::Crypto(format!("{e:?}")))?;
    Ok(RefereeKeyPair {
        private_key: Zeroizing::new(pair.private.to_vec()),
        public_key: pair.public,
        key_id,
    })
}

/// What a device holds for one game group when it decides whether to register.
#[derive(Debug, Clone)]
pub struct GroupRegistrationState<'a> {
    /// The group's accepted referee key, if a hello was accepted.
    pub referee_key: Option<&'a RefereeKey>,
    /// Every leaf lists `0xF0A7`.
    pub gate_open: bool,
    /// The fingerprint of the last registration sent to this group, if any.
    pub last_sent: Option<&'a [u8]>,
}

/// game-push: Devices register sealed to the referee. Whether this device should
/// send `registration` to the group now: only to a group with an accepted
/// referee key and an open gate, and only when it differs from what was last
/// sent (a hello accepted, a token or key change, a setting or mute change, an
/// unregister). Returns the new fingerprint to store once it is queued.
pub fn registration_due(
    state: &GroupRegistrationState<'_>,
    registration: &Registration,
) -> Option<Vec<u8>> {
    let key = state.referee_key?;
    if !state.gate_open {
        return None;
    }
    if registration.unregister && state.last_sent.is_none() {
        return None;
    }
    let fingerprint = registration.fingerprint(&key.key_id);
    (state.last_sent != Some(fingerprint.as_slice())).then_some(fingerprint)
}

pub(crate) mod sync;

/// The app id a phone build registers with (the APNs topic and the Android
/// package are the same id); empty on desktop, which gets no pushes.
pub const PHONE_APP_ID: &str = "com.purplechaamba.vyajena";

/// The default app id for this platform ([`PHONE_APP_ID`] on a phone).
pub fn default_app_id() -> String {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        PHONE_APP_ID.to_owned()
    } else {
        String::new()
    }
}

/// game-push: Each device holds its own game push key. Where this platform keeps
/// game push keys (design D10): on iOS the keychain access group shared with the
/// notification extension, readable after first unlock; on Android the Keystore
/// store; elsewhere memory (a desktop core registers no push token).
pub fn platform_keys() -> std::sync::Arc<dyn push_open::GamePushKeys> {
    #[cfg(target_os = "ios")]
    {
        match push_open::KeyringGamePushKeys::ios_shared() {
            Ok(keys) => return std::sync::Arc::new(keys),
            Err(error) => tracing::warn!(%error, "no shared keychain for game push keys"),
        }
    }
    #[cfg(target_os = "android")]
    {
        let open = || {
            let config =
                std::collections::HashMap::from([("name", crate::keystore::ANDROID_STORE_NAME)]);
            android_native_keyring_store::Store::new_with_configuration(&config)
        };
        match std::panic::catch_unwind(open) {
            Ok(Ok(store)) => {
                return std::sync::Arc::new(push_open::KeyringGamePushKeys::with_store(store, &[]));
            }
            _ => tracing::warn!("no Android keystore for game push keys"),
        }
    }
    std::sync::Arc::new(push_open::MemoryGamePushKeys::default())
}

/// game-push: Android opens a game push without catching up. Opens the push's
/// base64url key id `k` and ciphertext `e` with this device's game push key
/// from the platform key store; no client, no connection.
pub fn open_push(k: &str, e: &str) -> Result<GamePushView, PushOpenError> {
    push_open::open_encoded(platform_keys().as_ref(), k, e)
}
