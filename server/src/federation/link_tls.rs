//! server-federation: A link follows the peer's TLS key rotation (change
//! `tls-key-rotation`, design D9). Per link, keyed by the peer's `server_id`:
//! the peer key and statement sequence this server accepted through a rotation
//! statement (they take precedence over the configured pin), and the authority
//! hash the peer last reported in its `LinkHello` for the readiness gate.
//!
//! Both the dialing and the accepting side decide with the same
//! `protocol::wire_transport::decide_pin` a device core uses, and store what it
//! decided only once the TLS handshake has completed.

use protocol::server_federation::FederationLink;
use protocol::wire_transport::{HeldTrust, PinDecision};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::store::StoreError;

/// The key and sequence followed for a link: no pin and sequence 0 before any
/// rotation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Followed {
    /// SHA-256 of the peer's TLS SubjectPublicKeyInfo accepted through a
    /// rotation, if any.
    pub pin: Option<[u8; 32]>,
    /// The highest statement sequence accepted.
    pub seq: u64,
}

fn seq_to_sql(seq: u64) -> i64 {
    i64::try_from(seq).unwrap_or(i64::MAX)
}

/// What this server stored for the link to `peer`.
pub fn followed(conn: &Connection, peer: &str) -> Result<Followed, StoreError> {
    let row: Option<(Option<Vec<u8>>, i64)> = conn
        .query_row(
            "SELECT followed_pin, seq FROM federation_link_tls WHERE peer_server_id = ?1",
            params![peer],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(row.map_or_else(Followed::default, |(pin, seq)| Followed {
        pin: pin.and_then(|p| p.try_into().ok()),
        seq: u64::try_from(seq).unwrap_or(0),
    }))
}

/// What this server trusts about the peer of `link`: the followed pin when
/// there is one, else the configured pin; the followed sequence; the
/// configured authority.
pub fn held(link: &FederationLink, followed: Followed) -> HeldTrust<'_> {
    HeldTrust {
        pin: followed.pin.unwrap_or(link.peer_tls_spki_sha256),
        authority: link.peer_rotation_authority,
        seq: followed.seq,
        server_id: &link.peer_server_id,
    }
}

/// Stores what a completed handshake decided for the link to `peer`: a new pin
/// and sequence after a rotation, or a higher sequence for the pinned key.
/// The authority is the configured one and never learned from a certificate.
/// Sequences only go up.
pub fn record_decision(
    conn: &Connection,
    peer: &str,
    decision: &PinDecision,
) -> Result<(), StoreError> {
    match *decision {
        PinDecision::Rotated { spki, seq, .. } => {
            conn.execute(
                "INSERT INTO federation_link_tls (peer_server_id, followed_pin, seq)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (peer_server_id) DO UPDATE SET followed_pin = ?2, seq = ?3
                 WHERE ?3 > seq",
                params![peer, spki.as_slice(), seq_to_sql(seq)],
            )?;
            tracing::info!(peer_server_id = %peer, seq, "federation link follows the peer's rotated TLS key");
        }
        PinDecision::Pinned {
            learn_seq: Some(seq),
            ..
        } => {
            conn.execute(
                "INSERT INTO federation_link_tls (peer_server_id, seq) VALUES (?1, ?2)
                 ON CONFLICT (peer_server_id) DO UPDATE SET seq = ?2 WHERE ?2 > seq",
                params![peer, seq_to_sql(seq)],
            )?;
        }
        PinDecision::Pinned { .. } | PinDecision::Refuse => {}
    }
    Ok(())
}

/// Records the authority hash `peer` reported holding for this server; an
/// empty or malformed one counts as none.
pub fn record_reported(conn: &Connection, peer: &str, reported: &[u8]) -> Result<(), StoreError> {
    let reported = Some(reported).filter(|hash| hash.len() == 32);
    conn.execute(
        "INSERT INTO federation_link_tls (peer_server_id, reported_authority_sha256)
         VALUES (?1, ?2)
         ON CONFLICT (peer_server_id) DO UPDATE SET reported_authority_sha256 = ?2",
        params![peer, reported],
    )?;
    Ok(())
}

/// What a `LinkHello` reports: SHA-256 of the authority this side holds for
/// the peer, empty when none.
pub fn reported_hash(link_authority: Option<[u8; 32]>) -> Vec<u8> {
    link_authority
        .map(|a| Sha256::digest(a).to_vec())
        .unwrap_or_default()
}
