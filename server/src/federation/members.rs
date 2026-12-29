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

use crate::membership::paused::PAUSED_MEMBERS;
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
///
/// server-federation (L3): a peer whose last `@peer` member this commit removed
/// from the group has its stale home→peer outbox rows for the group dropped, so
/// the home never forwards to a peer that no longer participates and no rows
/// linger. (The forwarder-side `federation_homes`/`federation_cursors` cleanup has
/// no server-side membership to trigger on in the blind substrate and is deferred
/// to cross-server-DM activation — see the change's design.)
pub fn replace(
    conn: &Connection,
    group_id: &[u8],
    members: &[RemoteMember],
) -> Result<(), StoreError> {
    let before = peers_of(conn, group_id)?;
    conn.execute(
        "DELETE FROM federation_members WHERE group_id = ?1",
        params![group_id],
    )?;
    {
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
    }
    let after: std::collections::HashSet<&str> =
        members.iter().map(|m| m.server_id.as_str()).collect();
    for peer in &before {
        if !after.contains(peer.as_str()) {
            super::outbox::drop_group(conn, peer, group_id)?;
        }
    }
    super::revocations::clear_departed(conn, group_id)?;
    Ok(())
}

/// The remote member at `leaf_index` in `group_id`, as last saved.
pub fn at_leaf(
    conn: &Connection,
    group_id: &[u8],
    leaf_index: u32,
) -> Result<Option<RemoteMember>, StoreError> {
    Ok(of_group(conn, group_id)?
        .into_iter()
        .find(|member| member.leaf_index == leaf_index))
}

/// The distinct peer `server_id`s that have at least one `@peer` member recorded
/// in `group_id`.
fn peers_of(conn: &Connection, group_id: &[u8]) -> Result<Vec<String>, StoreError> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT server_id FROM federation_members WHERE group_id = ?1")?;
    let rows = stmt.query_map(params![group_id], |row| row.get::<_, String>(0))?;
    let mut peers = Vec::new();
    for row in rows {
        peers.push(row?);
    }
    Ok(peers)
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

/// server-federation: Minimize cross-server exposure (D5/D9). Whether a local user
/// `username` co-participates, in some group this server HOSTS, with a member whose
/// server is `requester_server_id`. The home holds the full roster of its own
/// groups (`mls_members` and the paused devices for local members, `federation_members` for `@peer`
/// members), so it can answer this for groups it hosts. It gates serving the local
/// user's identity over the link: a server reveals a user's identity to a peer only
/// when they already share one of its groups, never as a general directory. A group
/// hosted elsewhere (this server is only a forwarder for it, D9) is not covered —
/// its roster is not held here — so such a request is treated as unknown.
pub fn shares_hosted_group_with_server(
    conn: &Connection,
    username: &str,
    requester_server_id: &str,
) -> Result<bool, StoreError> {
    conn.query_row(
        &format!(
            "SELECT EXISTS (
                 SELECT 1 FROM mls_members m
                 JOIN devices d ON d.device_id = m.device_id
                 JOIN federation_members fm ON fm.group_id = m.group_id
                 WHERE d.username = ?1 AND fm.server_id = ?2
                 UNION ALL
                 SELECT 1 FROM ({PAUSED_MEMBERS}) p
                 JOIN federation_members fm ON fm.group_id = p.group_id
                 WHERE p.username = ?1 AND fm.server_id = ?2
             )"
        ),
        params![username, requester_server_id],
        |row| row.get::<_, bool>(0),
    )
    .map_err(StoreError::from)
}
