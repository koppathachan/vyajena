//! server-federation: the forwarder's in-order delivery cursor (D4/D8, change
//! `server-federation`). For each home server and shared group, the highest
//! `server_seq` the forwarder has durably queued for its own users. The forwarder
//! admits an incoming `ForwardFromHome` only if its `server_seq` is above this
//! mark, so a resend is deduplicated;
//! [`protocol::server_federation::HomeSequenceCursor`] holds the pure rule and
//! this module persists the mark.

use rusqlite::{Connection, OptionalExtension, params};

use crate::store::StoreError;

/// The highest `server_seq` the forwarder has queued for its own users from
/// `home_server_id` in `group_id`, or `None` if it has queued nothing yet.
pub fn delivered_through(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
) -> Result<Option<u64>, StoreError> {
    let mark = conn
        .query_row(
            "SELECT delivered_through FROM federation_cursors
             WHERE home_server_id = ?1 AND group_id = ?2",
            params![home_server_id, group_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    Ok(mark.map(|m| m as u64))
}

/// Records `delivered_through` as the forwarder's high-water mark for
/// `(home_server_id, group_id)`, replacing any earlier mark.
pub fn record(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    delivered_through: u64,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_cursors (home_server_id, group_id, delivered_through)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (home_server_id, group_id)
         DO UPDATE SET delivered_through = excluded.delivered_through",
        params![home_server_id, group_id, delivered_through as i64],
    )?;
    Ok(())
}
