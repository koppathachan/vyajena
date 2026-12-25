//! vyrds-games: Moves go sealed to the referee; A rack reaches only its
//! player's devices. The HPKE sealing of a `VyrdsRequest` to the referee and of
//! a `VyrdsReply` to one device, with the binding of each. Pure functions over
//! bytes and plain values, so the rules are fast-tested without a server.

use openmls_rust_crypto::RustCrypto;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::types::{HpkeAeadType, HpkeCiphertext, HpkeConfig, HpkeKdfType, HpkeKemType};
use prost::Message as _;
use protocol::games::GAME_ID_LEN;
use protocol::vyrds_games::{
    VYRDS_DEVICE_KEY_BYTES, VYRDS_REQUEST_ID_BYTES, from_referee_info, pad_request, pad_view,
    to_referee_info, unpad_request, unpad_view,
};
use zeroize::Zeroizing;

use crate::events::UserId;
use crate::game_push::RefereeKey;
use crate::pb;

/// The HPKE suite of the Vyrds bodies, the one a `SealedToReferee` uses: base
/// mode, DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305.
const HPKE: HpkeConfig = HpkeConfig(
    HpkeKemType::DhKem25519,
    HpkeKdfType::HkdfSha256,
    HpkeAeadType::ChaCha20Poly1305,
);

/// Why sealed Vyrds bytes were refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum VyrdsSealError {
    /// It does not open: the wrong key, another group, game, user or device, or
    /// tampered.
    #[error("the sealed Vyrds body does not open")]
    Open,
    /// The part names another device.
    #[error("the part is for another device")]
    NotAddressed,
    /// What opened is not a padded body of the expected kind, or its ids are
    /// malformed.
    #[error("the Vyrds body is malformed")]
    Malformed,
    /// The body does not fit its padded size.
    #[error("the Vyrds body is too large")]
    TooLarge,
    /// The crypto library failed.
    #[error("crypto failure: {0}")]
    Crypto(String),
    /// No randomness.
    #[error("no randomness: {0}")]
    Random(String),
}

/// A device in a game group: the sender of a request, as MLS names it, or the
/// device a part is for.
#[derive(Debug, Clone, Copy)]
pub struct Party<'a> {
    /// The game group.
    pub group_id: &'a [u8],
    /// The device's user.
    pub user: &'a UserId,
    /// The device.
    pub device: &'a [u8],
}

/// What a request asks of the referee.
#[derive(Clone, PartialEq, Eq)]
pub enum Ask {
    /// The sender's current view (vyrds-games: A late device gets its view by
    /// asking).
    Sync,
    /// A placement, an exchange, a pass or a resignation: a `vyrds.v1` move.
    Move(Vec<u8>),
}

/// The plaintext of a `VyrdsToReferee`.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// 16 random bytes.
    pub request_id: Vec<u8>,
    /// The game.
    pub game_id: Vec<u8>,
    /// The number of accepted moves the sender had seen.
    pub move_number: u32,
    /// What is asked.
    pub ask: Ask,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("move_number", &self.move_number)
            .field("sync", &matches!(self.ask, Ask::Sync))
            .finish_non_exhaustive()
    }
}

impl Request {
    /// A request with a fresh random id.
    pub fn new(game_id: &[u8], move_number: u32, ask: Ask) -> Result<Self, VyrdsSealError> {
        let mut request_id = vec![0u8; VYRDS_REQUEST_ID_BYTES];
        getrandom::fill(&mut request_id).map_err(|e| VyrdsSealError::Random(e.to_string()))?;
        Ok(Self {
            request_id,
            game_id: game_id.to_vec(),
            move_number,
            ask,
        })
    }

    fn to_pb(&self) -> pb::VyrdsRequest {
        pb::VyrdsRequest {
            request_id: self.request_id.clone(),
            game_id: self.game_id.clone(),
            move_number: self.move_number,
            request: Some(match &self.ask {
                Ask::Sync => pb::vyrds_request::Request::Sync(pb::VyrdsSyncRequest {}),
                Ask::Move(bytes) => pb::vyrds_request::Request::Move(bytes.clone()),
            }),
        }
    }

    fn from_pb(request: pb::VyrdsRequest) -> Option<Self> {
        if request.request_id.len() != VYRDS_REQUEST_ID_BYTES
            || request.game_id.len() != GAME_ID_LEN
        {
            return None;
        }
        let ask = match request.request? {
            pb::vyrds_request::Request::Sync(_) => Ask::Sync,
            pb::vyrds_request::Request::Move(bytes) => Ask::Move(bytes),
        };
        Some(Self {
            request_id: request.request_id,
            game_id: request.game_id,
            move_number: request.move_number,
            ask,
        })
    }
}

/// A `VyrdsToReferee`, as plain bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedRequest {
    /// The referee key it is sealed to.
    pub key_id: Vec<u8>,
    /// The game it is for, readable by the group and bound by the `info`.
    pub game_id: Vec<u8>,
    /// The HPKE encapsulated key.
    pub enc: Vec<u8>,
    /// The HPKE ciphertext.
    pub ciphertext: Vec<u8>,
}

/// The plaintext of a `VyrdsSealedPart`: what one device of a player gets.
#[derive(Clone, PartialEq, Eq)]
pub struct Reply {
    /// The request this answers; empty when the referee sends it unasked.
    pub request_id: Vec<u8>,
    /// The seat's view, with its rack: a `vyrds.v1` view.
    pub view: Zeroizing<Vec<u8>>,
    /// A `vyrds.v1` refusal; empty unless a move was refused.
    pub refusal: Vec<u8>,
    /// A `vyrds.v1` ruleset; empty when not sent.
    pub ruleset: Vec<u8>,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reply")
            .field("view_bytes", &self.view.len())
            .field("refused", &!self.refusal.is_empty())
            .finish_non_exhaustive()
    }
}

/// A `VyrdsSealedPart`, as plain bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedPart {
    /// The device the part is for.
    pub device_id: Vec<u8>,
    /// The HPKE encapsulated key.
    pub enc: Vec<u8>,
    /// The HPKE ciphertext.
    pub ciphertext: Vec<u8>,
}

/// A `VyrdsFromReferee`, as plain bytes: the referee's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromReferee {
    /// The game.
    pub game_id: Vec<u8>,
    /// The number of accepted moves the game has after this answer.
    pub move_number: u32,
    /// The table with no rack: a `vyrds.v1` view. Empty when the answer changes
    /// nothing for the table.
    pub public_view: Vec<u8>,
    /// One part per device of each player the answer is for.
    pub sealed: Vec<SealedPart>,
    /// The game's ruleset, a `vyrds.v1` ruleset, for a device that gets no
    /// part: sent with the deal and with the answer to a sync request of a
    /// device whose user holds no seat. Empty otherwise.
    pub ruleset: Vec<u8>,
}

/// A device's HPKE key pair for sealed Vyrds replies (vyrds-games: A device
/// announces its Vyrds key).
pub struct DeviceKeyPair {
    /// The X25519 private key.
    pub private_key: Zeroizing<Vec<u8>>,
    /// The X25519 public key, sent as `VyrdsDeviceKey.hpke_public_key`.
    pub public_key: Vec<u8>,
}

impl std::fmt::Debug for DeviceKeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceKeyPair").finish_non_exhaustive()
    }
}

/// A fresh device key pair.
pub fn new_device_key() -> Result<DeviceKeyPair, VyrdsSealError> {
    let mut secret = Zeroizing::new([0u8; 32]);
    getrandom::fill(secret.as_mut_slice()).map_err(|e| VyrdsSealError::Random(e.to_string()))?;
    device_key_from_secret(secret.as_slice())
}

/// The device key pair derived from `secret`, the bytes the key store keeps:
/// the same secret always gives the same pair.
pub fn device_key_from_secret(secret: &[u8]) -> Result<DeviceKeyPair, VyrdsSealError> {
    let pair = RustCrypto::default()
        .derive_hpke_keypair(HPKE, secret)
        .map_err(|e| VyrdsSealError::Crypto(format!("{e:?}")))?;
    Ok(DeviceKeyPair {
        private_key: Zeroizing::new(pair.private.to_vec()),
        public_key: pair.public,
    })
}

/// vyrds-games: Moves go sealed to the referee. Seals `request`, padded to
/// `VYRDS_REQUEST_PADDED_BYTES`, to the referee's `key`, with the HPKE `info`
/// binding the group, the game, the sender and its device and the key id.
pub fn seal_request(
    key: &RefereeKey,
    sender: &Party<'_>,
    request: &Request,
) -> Result<SealedRequest, VyrdsSealError> {
    let plaintext = Zeroizing::new(
        pad_request(&request.to_pb().encode_to_vec()).ok_or(VyrdsSealError::TooLarge)?,
    );
    let info = to_referee_info(
        sender.group_id,
        &request.game_id,
        &sender.user.to_string(),
        sender.device,
        &key.key_id,
    );
    let sealed = RustCrypto::default()
        .hpke_seal(HPKE, &key.public_key, &info, &[], &plaintext)
        .map_err(|e| VyrdsSealError::Crypto(format!("{e:?}")))?;
    Ok(SealedRequest {
        key_id: key.key_id.clone(),
        game_id: request.game_id.clone(),
        enc: sealed.kem_output.as_slice().to_vec(),
        ciphertext: sealed.ciphertext.as_slice().to_vec(),
    })
}

/// vyrds-games: Moves go sealed to the referee. Opens `sealed` with the
/// referee's `private_key`, bound to the group and the MLS sender it arrived
/// with and to the game it names; a copy sent by another member, into another
/// group or under another game does not open, and a request whose inner game
/// differs from the outer one is refused.
pub fn open_request(
    private_key: &[u8],
    sender: &Party<'_>,
    sealed: &SealedRequest,
) -> Result<Request, VyrdsSealError> {
    let info = to_referee_info(
        sender.group_id,
        &sealed.game_id,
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
            .map_err(|_| VyrdsSealError::Open)?,
    );
    let body = unpad_request(&plaintext).ok_or(VyrdsSealError::Malformed)?;
    let decoded = pb::VyrdsRequest::decode(body).map_err(|_| VyrdsSealError::Malformed)?;
    let request = Request::from_pb(decoded).ok_or(VyrdsSealError::Malformed)?;
    if request.game_id != sealed.game_id {
        return Err(VyrdsSealError::Malformed);
    }
    Ok(request)
}

/// vyrds-games: A rack reaches only its player's devices. Seals `reply`, padded
/// to whole buckets, to the `VyrdsDeviceKey` of the device `to` names, with the
/// HPKE `info` binding the group, the game and that user and device.
pub fn seal_reply(
    device_public_key: &[u8],
    to: &Party<'_>,
    game_id: &[u8],
    reply: &Reply,
) -> Result<SealedPart, VyrdsSealError> {
    if device_public_key.len() != VYRDS_DEVICE_KEY_BYTES {
        return Err(VyrdsSealError::Malformed);
    }
    let encoded = Zeroizing::new(
        pb::VyrdsReply {
            request_id: reply.request_id.clone(),
            view: reply.view.to_vec(),
            refusal: reply.refusal.clone(),
            ruleset: reply.ruleset.clone(),
        }
        .encode_to_vec(),
    );
    let plaintext = Zeroizing::new(pad_view(&encoded).ok_or(VyrdsSealError::TooLarge)?);
    let info = from_referee_info(to.group_id, game_id, &to.user.to_string(), to.device);
    let sealed = RustCrypto::default()
        .hpke_seal(HPKE, device_public_key, &info, &[], &plaintext)
        .map_err(|e| VyrdsSealError::Crypto(format!("{e:?}")))?;
    Ok(SealedPart {
        device_id: to.device.to_vec(),
        enc: sealed.kem_output.as_slice().to_vec(),
        ciphertext: sealed.ciphertext.as_slice().to_vec(),
    })
}

/// vyrds-games: A rack reaches only its player's devices. Opens `part` with
/// this device's `private_key`. A part that names another device is not tried;
/// a part made for another device, user, group or game does not open.
pub fn open_reply(
    private_key: &[u8],
    to: &Party<'_>,
    game_id: &[u8],
    part: &SealedPart,
) -> Result<Reply, VyrdsSealError> {
    if part.device_id != to.device {
        return Err(VyrdsSealError::NotAddressed);
    }
    let info = from_referee_info(to.group_id, game_id, &to.user.to_string(), to.device);
    let ciphertext = HpkeCiphertext {
        kem_output: part.enc.clone().into(),
        ciphertext: part.ciphertext.clone().into(),
    };
    let plaintext = Zeroizing::new(
        RustCrypto::default()
            .hpke_open(HPKE, &ciphertext, private_key, &info, &[])
            .map_err(|_| VyrdsSealError::Open)?,
    );
    let body = unpad_view(&plaintext).ok_or(VyrdsSealError::Malformed)?;
    let mut decoded = pb::VyrdsReply::decode(body).map_err(|_| VyrdsSealError::Malformed)?;
    if !decoded.request_id.is_empty() && decoded.request_id.len() != VYRDS_REQUEST_ID_BYTES {
        return Err(VyrdsSealError::Malformed);
    }
    Ok(Reply {
        request_id: std::mem::take(&mut decoded.request_id),
        view: Zeroizing::new(std::mem::take(&mut decoded.view)),
        refusal: std::mem::take(&mut decoded.refusal),
        ruleset: std::mem::take(&mut decoded.ruleset),
    })
}
