//! server-federation: the rules two federated servers share (change
//! `server-federation`). The FederationLink token and TLS-key pinning, the
//! one-home-server authority rule (F1), link protocol-version negotiation with the
//! `server_id` uniqueness check, the fixed interop ceilings, and the cross-server
//! trust-on-first-use identity rule.
//!
//! Pure logic on plain types: each server decodes protobuf and drives its TLS and
//! transport layers itself, then calls these functions (server-core design D3).

use crate::device_identity::{DEVICE_ID_LEN, DeviceId};
use crate::wire_transport::{
    MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES, negotiate_protocol_version,
};

/// Length of a TLS SPKI SHA-256 pin: the 32-byte SHA-256 of a server's TLS
/// SubjectPublicKeyInfo, the same value a client pins from
/// `InvitePayload.tls_spki_sha256` (wire-transport). A FederationLink pins the
/// peer's TLS key with this (server-federation: Admin-to-admin federation link).
pub const TLS_SPKI_SHA256_LEN: usize = 32;

/// server-federation: Admin-to-admin federation link. The token two owner-admins
/// exchange out of band, mirroring the client `InvitePayload`: the peer's relay
/// address, the peer's TLS-key pin, and a scope (D1). Each side pins the other's
/// TLS key, with no CA and no discovery. Only an owner-admin creates or revokes
/// one; that authorisation is enforced by the server, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederationLink {
    /// The peer's `server_id`, bound to the pinned key (H1). A pinned TLS key
    /// authenticates the transport but not which server is behind it; without this
    /// binding a peer could present a pinned key and then claim any `server_id` in
    /// its `LinkHello`, so the link rejects a hello whose `server_id` is not this.
    pub peer_server_id: String,
    /// Where to reach the peer through its existing relay, as `host:port`; a
    /// server dials this, opening no new relay or inbound port (D2).
    pub peer_relay_address: String,
    /// The 32-byte SHA-256 of the peer's TLS SubjectPublicKeyInfo. The link
    /// accepts exactly the peer key whose SPKI hashes to this, and refuses any
    /// unpinned peer (D1).
    pub peer_tls_spki_sha256: [u8; TLS_SPKI_SHA256_LEN],
    /// The peer's TLS rotation authority public key, when the peer's owner
    /// shared one (server-federation: A link follows the peer's TLS key
    /// rotation). With it, a peer key other than the pin is accepted under
    /// `wire_transport::decide_pin`; without it, only the pin.
    pub peer_rotation_authority: Option<[u8; crate::wire_transport::ROTATION_AUTHORITY_LEN]>,
    /// An operator-chosen scope label carried with the link; empty means
    /// unrestricted. Reserved for narrowing which of a peer's users or groups a
    /// link serves — this change defines no scope enforcement, only that the token
    /// carries it.
    pub scope: String,
}

/// Why a [`FederationLink`] token is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FederationLinkProblem {
    /// The relay address is not `host:port`.
    #[error("peer relay address is not host:port")]
    RelayAddress,
}

impl FederationLink {
    /// What is wrong with the token, if anything. The pin's length is fixed by its
    /// type; only the relay address is validated here (its shape matches the
    /// `public_address` config field).
    pub fn problem(&self) -> Option<FederationLinkProblem> {
        if host_port_problem(&self.peer_relay_address).is_some() {
            return Some(FederationLinkProblem::RelayAddress);
        }
        None
    }

    /// server-federation: Unpinned peer refused. Whether a presented TLS SPKI
    /// SHA-256 is the key this link pins. A peer whose key does not match is
    /// refused (D1).
    pub fn pins(&self, presented_spki_sha256: &[u8]) -> bool {
        presented_spki_sha256 == self.peer_tls_spki_sha256
    }
}

/// What the forwarder does with a forwarded envelope at a given `server_seq`
/// (see [`HomeSequenceCursor::admit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardAdmit {
    /// Newer than everything delivered: queue it for the forwarder's own
    /// devices and advance the cursor.
    Deliver,
    /// Already delivered (a replay after the link reconnects); drop it silently.
    Duplicate,
}

/// server-federation: A user talks only to their own server. The forwarder's
/// in-order delivery high-water for one home server's forwarded stream. The home
/// server owns `server_seq` (F1) and the forwarded frame carries it (D8); the
/// home server forwards a shared group's envelopes in strictly increasing
/// `server_seq`, and the forwarder releases each to its own devices once, in that
/// order, dropping any it has already released (a replay after the link
/// reconnects).
///
/// `server_seq` is not contiguous here: the home server's counter is global
/// across all of its groups, so a forwarded group sees gaps that belong to the
/// home server's other traffic. The forwarder therefore tracks only a high-water,
/// never waits for a gap to fill, and reports [`HomeSequenceCursor::delivered_through`]
/// back to the home server so it resumes forwarding from the right point after a
/// reconnect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HomeSequenceCursor {
    delivered_through: Option<u64>,
}

impl HomeSequenceCursor {
    /// A cursor that has delivered nothing yet.
    pub fn new() -> Self {
        Self {
            delivered_through: None,
        }
    }

    /// A cursor restored from durable state that has already delivered through
    /// `last_delivered`, so the forwarder never re-delivers across a restart.
    pub fn resuming_from(last_delivered: u64) -> Self {
        Self {
            delivered_through: Some(last_delivered),
        }
    }

    /// The highest `server_seq` released for delivery so far, or `None` before
    /// the first. This is the value the forwarder acknowledges to the home server.
    pub fn delivered_through(&self) -> Option<u64> {
        self.delivered_through
    }

    /// Classifies a forwarded envelope at `server_seq` and, on
    /// [`ForwardAdmit::Deliver`], advances the cursor to it.
    pub fn admit(&mut self, server_seq: u64) -> ForwardAdmit {
        if self
            .delivered_through
            .is_some_and(|through| server_seq <= through)
        {
            ForwardAdmit::Duplicate
        } else {
            self.delivered_through = Some(server_seq);
            ForwardAdmit::Deliver
        }
    }
}

/// server-federation: A forwarder sees only its own users' leaves. Whether a
/// forwarder may learn about a group member, given the member's user `server_id`
/// and the forwarder's own `server_id`. The home server holds the full roster and
/// forwards an envelope naming only the forwarder's own devices as recipients; the
/// home side's members stay invisible to the forwarder (D9).
pub fn forwarder_sees_member(member_server_id: &str, forwarder_server_id: &str) -> bool {
    member_server_id == forwarder_server_id
}

/// Why a federation link cannot be established, reported on the link's opening
/// handshake.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// server-federation: No common version. The two servers share no protocol
    /// version; the link is refused and each reports its supported versions (D6).
    #[error("the two servers share no protocol version")]
    NoCommonVersion,
    /// server-federation: `server_id` global uniqueness. The peer reports this
    /// server's own `server_id`; `user@server_id` would not resolve globally, so
    /// the link is refused (D5).
    #[error("peer reports this server's own server_id {0:?}; server_id must be globally unique")]
    ServerIdClash(String),
    /// server-federation: a pinned peer reported a `server_id` other than the one
    /// its link pins (H1). The pinned key authenticates the transport, not the
    /// claimed identity, so a mismatch is an impersonation attempt and is refused.
    #[error("pinned peer reported server_id {got:?}, expected {expected:?}")]
    PeerIdMismatch { expected: String, got: String },
}

/// server-federation: Link protocol-version negotiation; `server_id` global
/// uniqueness; peer-id binding (H1). Validates a peer's opening `LinkHello`
/// against this server and returns the version the link runs at — the highest
/// both support, reusing [`negotiate_protocol_version`] over the peer's advertised
/// versions. Refuses a link whose peer reports this server's own `server_id`
/// (D5, D6), or whose reported `server_id` is not the one the link pins
/// (`expected_peer_server_id`): the pin authenticates the key, this binds it to
/// the identity, closing the impersonation hole (H1).
pub fn negotiate_link(
    local_server_id: &str,
    expected_peer_server_id: &str,
    peer_server_id: &str,
    peer_supported_versions: &[u32],
) -> Result<u32, LinkError> {
    if peer_server_id == local_server_id {
        return Err(LinkError::ServerIdClash(peer_server_id.to_owned()));
    }
    if peer_server_id != expected_peer_server_id {
        return Err(LinkError::PeerIdMismatch {
            expected: expected_peer_server_id.to_owned(),
            got: peer_server_id.to_owned(),
        });
    }
    negotiate_protocol_version(peer_supported_versions).ok_or(LinkError::NoCommonVersion)
}

/// server-federation: Cross-server identity vouching with TOFU; Compromise of a
/// peer stays contained. Whether to accept an identity assertion the peer made:
/// only for a user the asserting peer owns, i.e. a user whose `server_id` is the
/// asserting peer's. A server asserting an identity for a user of another
/// `server_id` is ignored, so a compromised peer can only lie about its own users
/// (D5).
pub fn vouch_accepted(asserting_peer_server_id: &str, user_server_id: &str) -> bool {
    asserting_peer_server_id == user_server_id
}

/// Why a home server ignores a `PeerDeviceRevoked` frame.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PeerRevocationRefused {
    /// The frame names no user.
    #[error("the revocation names no user")]
    NoUser,
    /// The frame names a user of a server other than the link's peer: a peer can
    /// only revoke its own users' devices.
    #[error("the revocation names a user the link's peer does not own")]
    NotThePeersUser,
    /// The frame names a user of the receiving server itself, which no peer
    /// owns.
    #[error("the revocation names a user of this server")]
    OwnUser,
    /// The device id is not 16 bytes.
    #[error("the revocation's device id is not {DEVICE_ID_LEN} bytes")]
    BadDeviceId,
}

/// server-federation: A peer's device revocation reaches the groups it homes.
/// Checks a `PeerDeviceRevoked` frame that arrived over the link authenticated as
/// `link_peer_server_id`, on the server `local_server_id`, naming the user
/// `user_server_id` (`None` when the frame names no user) and `device_id`. The
/// home accepts it only for a user the link's peer owns, as for an identity
/// vouch, so a peer can revoke only its own users' devices. Returns the device to
/// treat as revoked.
pub fn peer_device_revocation(
    link_peer_server_id: &str,
    local_server_id: &str,
    user_server_id: Option<&str>,
    device_id: &[u8],
) -> Result<DeviceId, PeerRevocationRefused> {
    let user_server_id = user_server_id.ok_or(PeerRevocationRefused::NoUser)?;
    if user_server_id == local_server_id {
        return Err(PeerRevocationRefused::OwnUser);
    }
    if !vouch_accepted(link_peer_server_id, user_server_id) {
        return Err(PeerRevocationRefused::NotThePeersUser);
    }
    DeviceId::try_from(device_id).map_err(|_| PeerRevocationRefused::BadDeviceId)
}

/// server-federation: Fixed interop ceilings across the link. Whether an
/// `APPLICATION` envelope's ciphertext fits the ceiling the link enforces. The
/// ceiling is the fixed `protocol/` constant [`MAX_APPLICATION_CIPHERTEXT_BYTES`],
/// identical in every build, so a message that fits one server fits the peer; it
/// is never raised per operator (D6).
pub fn application_ciphertext_fits_link(ciphertext_len: usize) -> bool {
    ciphertext_len <= MAX_APPLICATION_CIPHERTEXT_BYTES
}

/// server-federation: Fixed interop ceilings across the link. Whether an encoded
/// `COMMIT` (with its Welcome) or `PROPOSAL` envelope fits the ceiling the link
/// enforces, the fixed `protocol/` constant [`MAX_HANDSHAKE_ENVELOPE_BYTES`],
/// identical in every build (D6).
pub fn handshake_envelope_fits_link(encoded_len: usize) -> bool {
    encoded_len <= MAX_HANDSHAKE_ENVELOPE_BYTES
}

/// What is wrong with a `host:port` string, if anything: the same shape the server
/// config requires of `public_address`, reused for a link's relay address.
fn host_port_problem(value: &str) -> Option<&'static str> {
    let Some((host, port)) = value.rsplit_once(':') else {
        return Some("must be host:port");
    };
    if host.is_empty() || host.chars().any(char::is_whitespace) || port.parse::<u16>().is_err() {
        return Some("must be host:port");
    }
    None
}
