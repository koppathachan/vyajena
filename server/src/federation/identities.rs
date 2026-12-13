//! server-federation: the home server's store of vouched @peer identity keys
//! (Cross-server identity vouching with TOFU, D5). A peer vouches for its own
//! users' identity keys over the link; this server pins each on first sight and
//! refuses a later, different key for the same user — so a compromised peer can at
//! most keep lying with the first key it pinned, never silently swap identities.
//!
//! This is the server-side half of TOFU: the home uses a pinned key to verify a
//! @peer member's device certificates, and a server serves the pinned key to its
//! own clients, which pin it independently (the client half, built separately).
//! The core username-keyed `users`/`devices` model is untouched — a @peer user
//! never gets a `users` row; its identity lives only here.

use rusqlite::{Connection, OptionalExtension, params};

use crate::runtime::clock::unix_millis;
use crate::store::StoreError;

/// Whether [`vouch`] pinned a new key, matched the pinned one, or found a
/// conflicting one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vouched {
    /// No key was pinned for this user before; this one is now pinned (TOFU).
    Learned,
    /// The presented key equals the already-pinned one; nothing changed.
    AlreadyPinned,
    /// A different key is already pinned; the vouch is refused and the pinned key
    /// kept (Compromise of a peer stays contained).
    Conflict,
}

/// server-federation: Cross-server identity vouching with TOFU. Records
/// `identity_public_key` as `username@server_id`'s identity, pinning it on first
/// sight. A second, equal vouch is a no-op; a second, different one is refused and
/// the pinned key kept (D5). The caller must already have checked, with
/// [`protocol::server_federation::vouch_accepted`], that the asserting peer owns
/// this user; this function does not re-check that.
pub fn vouch(
    conn: &Connection,
    username: &str,
    server_id: &str,
    identity_public_key: &[u8],
    now: std::time::SystemTime,
) -> Result<Vouched, StoreError> {
    match identity(conn, username, server_id)? {
        Some(pinned) if pinned == identity_public_key => Ok(Vouched::AlreadyPinned),
        Some(_) => Ok(Vouched::Conflict),
        None => {
            conn.execute(
                "INSERT INTO federation_identities
                     (username, server_id, identity_public_key, learned_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![username, server_id, identity_public_key, unix_millis(now)],
            )?;
            Ok(Vouched::Learned)
        }
    }
}

/// The pinned identity key of `username@server_id`, or `None` if this server has
/// learned none.
pub fn identity(
    conn: &Connection,
    username: &str,
    server_id: &str,
) -> Result<Option<Vec<u8>>, StoreError> {
    conn.query_row(
        "SELECT identity_public_key FROM federation_identities
         WHERE username = ?1 AND server_id = ?2",
        params![username, server_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(StoreError::from)
}
