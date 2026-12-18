//! admin-roles: Server-admin status is server state, never a group roster. The
//! server-admins the owner-admin promoted (change `co-admins`); the owner-admin
//! is implicitly one and never stored here.

use std::time::SystemTime;

use rusqlite::{Connection, Transaction, params};

use super::StoreError;
use crate::runtime::clock::unix_millis;

/// Records `username` as a server-admin; promoting one again is a no-op.
pub fn promote(tx: &Transaction<'_>, username: &str, now: SystemTime) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO server_admins (username, promoted_at) VALUES (?1, ?2)
         ON CONFLICT DO NOTHING",
        params![username, unix_millis(now)],
    )?;
    Ok(())
}

/// Removes `username` from the server-admins; a non-admin is a no-op.
pub fn demote(tx: &Transaction<'_>, username: &str) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM server_admins WHERE username = ?1",
        params![username],
    )?;
    Ok(())
}

/// The promoted server-admins that are still users, sorted by username.
pub fn list(conn: &Connection) -> Result<Vec<String>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT a.username FROM server_admins a
         JOIN users u ON u.username = a.username
         WHERE u.removed_at IS NULL ORDER BY a.username",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
