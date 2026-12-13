//! server-federation: the home server's record of remote (@peer) members of a
//! shared group (D10, change `server-federation`). The core `mls_members` table
//! keeps only local devices — its `device_id` references `devices`, and a @peer
//! device has no `devices` row — so a @peer member's leaf is recorded here
//! instead, with the full user id read from its leaf certificate. Rebuilt from
//! the MLS tree after every accepted commit, exactly as `mls_members` is.
//!
//! This is the additive representation that lets the home deliver to each side's
//! own users: local members (from `mls_members`) get a local delivery queue
//! entry, while remote members (from here) are forwarded to their own server
//! (D12). The forwarder never learns the home-side roster (D9).

use protocol::device_identity::DeviceId;
use rusqlite::{Connection, params};

use crate::store::StoreError;
use crate::store::records::device_id_from;

/// A remote (@peer) member of a shared group on the home server: its leaf in the
/// home's tree and the user id from its leaf certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMember {
    /// The member device's leaf index in the home's MLS tree.
    pub leaf_index: u32,
    /// The @peer device id (no local `devices` row; it belongs to the peer).
    pub device_id: DeviceId,
    /// The member's username (the local part of its user id).
    pub username: String,
    /// The member's home-away `server_id` (the peer that owns the user). Always
    /// a peer's id, never this server's own.
    pub server_id: String,
}

/// Replaces the recorded remote members of `group_id` with `members`, rebuilding
/// the set exactly as [`crate::membership::group::GroupState::save`] rebuilds
/// `mls_members` from the tree. Call it in the same transaction as `save`.
pub fn replace(
    conn: &Connection,
    group_id: &[u8],
    members: &[RemoteMember],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_members WHERE group_id = ?1",
        params![group_id],
    )?;
    let mut insert = conn.prepare(
        "INSERT INTO federation_members (group_id, leaf_index, device_id, username, server_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for member in members {
        insert.execute(params![
            group_id,
            member.leaf_index,
            member.device_id.as_slice(),
            member.username,
            member.server_id,
        ])?;
    }
    Ok(())
}

/// The recorded remote members of `group_id`, ordered by leaf index.
pub fn of_group(conn: &Connection, group_id: &[u8]) -> Result<Vec<RemoteMember>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT leaf_index, device_id, username, server_id FROM federation_members
         WHERE group_id = ?1 ORDER BY leaf_index",
    )?;
    let rows = stmt.query_map(params![group_id], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, Vec<u8>>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut members = Vec::new();
    for row in rows {
        let (leaf_index, device_id, username, server_id) = row?;
        members.push(RemoteMember {
            leaf_index,
            device_id: device_id_from(&device_id)
                .ok_or_else(|| StoreError::Inconsistent("bad remote member device id".into()))?,
            username,
            server_id,
        });
    }
    Ok(members)
}
