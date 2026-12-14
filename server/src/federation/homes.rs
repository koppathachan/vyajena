//! server-federation: which server homes a shared group, seen from a forwarder
//! (D4, change `server-federation`). A group with a row here is homed by another
//! server; a local device's envelope for it is relayed to that home with
//! `ForwardToHome` rather than ordered here. A group with no row is homed by this
//! server (the single-server default), and its envelopes are ordered locally.

use rusqlite::{Connection, OptionalExtension, params};

use crate::store::StoreError;

/// The `server_id` of the server that homes `group_id`, or `None` when this
/// server is the home (the group is not federated, or this server owns it).
pub fn home_of(conn: &Connection, group_id: &[u8]) -> Result<Option<String>, StoreError> {
    let home = conn
        .query_row(
            "SELECT home_server_id FROM federation_homes WHERE group_id = ?1",
            params![group_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(home)
}

/// Records that `home_server_id` homes `group_id`, replacing any earlier home.
pub fn record_home(
    conn: &Connection,
    group_id: &[u8],
    home_server_id: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_homes (group_id, home_server_id)
         VALUES (?1, ?2)
         ON CONFLICT (group_id)
         DO UPDATE SET home_server_id = excluded.home_server_id",
        params![group_id, home_server_id],
    )?;
    Ok(())
}
