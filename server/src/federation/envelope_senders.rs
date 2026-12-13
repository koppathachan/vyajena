//! server-federation: the authentic sender of a cross-server envelope (D3/D5,
//! change `server-federation`). A sender on another server has no local `devices`
//! row, so its envelope's `sender_device_id` is NULL and its identity is recorded
//! here, keyed by the envelope's local `server_seq`. The delivery read
//! (`messaging::log::pending`) resolves a recipient's `sender` from this when the
//! envelope has no local sender, so the client sees `username@server_id` and its
//! MLS-leaf cross-check holds.

use protocol::device_identity::DeviceId;
use rusqlite::{Connection, params};

use crate::store::StoreError;

/// Records the cross-server sender of the envelope at `server_seq`.
pub fn record(
    conn: &Connection,
    server_seq: u64,
    device_id: &DeviceId,
    username: &str,
    server_id: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_envelope_senders (server_seq, device_id, username, server_id)
         VALUES (?1, ?2, ?3, ?4)",
        params![server_seq as i64, device_id.as_slice(), username, server_id],
    )?;
    Ok(())
}
