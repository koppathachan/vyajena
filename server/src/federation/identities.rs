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
//! never gets a `users` row; its identity lives only here. The in-flight identity
//! requests reuse the generic [`super::pending`] correlation.

use protocol::service_accounts::{AccountClass, class_conflict};
use rusqlite::{Connection, OptionalExtension, params};
use tonic::Status;

use super::pending::{self, Pending};
use crate::pb;
use crate::runtime::State;
use crate::runtime::clock::unix_millis;
use crate::store::StoreError;
use crate::store::records;

/// The in-flight identity pulls this server has sent, awaiting the owning peer's
/// `IdentityResponse` over the link (D5). `server-federation-hardening` S1 made
/// this an alias of the generic correlation type.
pub type PendingIdentities = Pending<pb::IdentityResponse>;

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
/// `identity_public_key` and its account `class` as `username@server_id`'s
/// identity, pinning both on first sight. A second, equal vouch is a no-op; a
/// second one with a different key or class is refused and the pin kept (D5;
/// service-accounts: Account class travels over federation). The caller must
/// already have checked, with [`protocol::server_federation::vouch_accepted`],
/// that the asserting peer owns this user; this function does not re-check that.
pub fn vouch(
    conn: &Connection,
    username: &str,
    server_id: &str,
    identity_public_key: &[u8],
    class: AccountClass,
    now: std::time::SystemTime,
) -> Result<Vouched, StoreError> {
    match identity_with_class(conn, username, server_id)? {
        Some((pinned, pinned_class))
            if pinned == identity_public_key && !class_conflict(pinned_class, class) =>
        {
            Ok(Vouched::AlreadyPinned)
        }
        Some(_) => Ok(Vouched::Conflict),
        None => {
            conn.execute(
                "INSERT INTO federation_identities
                     (username, server_id, identity_public_key, learned_at, account_class)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    username,
                    server_id,
                    identity_public_key,
                    unix_millis(now),
                    class.as_str()
                ],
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
    Ok(identity_with_class(conn, username, server_id)?.map(|(key, _)| key))
}

/// The pinned identity key of `username@server_id` and the account class pinned
/// with it (service-accounts: Account class travels over federation).
pub fn identity_with_class(
    conn: &Connection,
    username: &str,
    server_id: &str,
) -> Result<Option<(Vec<u8>, AccountClass)>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT identity_public_key, account_class FROM federation_identities
             WHERE username = ?1 AND server_id = ?2",
            params![username, server_id],
            |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?
        .map(|(key, class)| (key, AccountClass::parse(&class))))
}

/// server-federation: Cross-server identity vouching with TOFU (D5). Pulls
/// `user_id` (a `@peer` user)'s identity key from the peer that owns it and waits
/// for the reply, mirroring [`super::join::fetch_from_peer`] but identity-only
/// (consuming no KeyPackage). No link or an unknown user is `NOT_FOUND`; a link
/// that drops or never answers in time is unavailable/timeout.
pub async fn fetch_from_peer(
    state: &State,
    user_id: pb::UserId,
) -> Result<(Vec<u8>, AccountClass), Status> {
    let target = user_id.server_id.clone();
    let response = pending::fetch_from_peer(
        state,
        &state.federation_identities,
        &target,
        move |request_id| pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::IdentityRequest(
                pb::IdentityRequest {
                    request_id,
                    user_id: Some(user_id),
                },
            )),
        },
    )
    .await?;
    Ok((
        response.identity_public_key,
        AccountClass::from_wire(response.account_class),
    ))
}

/// Handles an inbound `IdentityRequest` on the owning peer: looks up one of this
/// server's own users' identity key and sends an `IdentityResponse` back over the
/// link. A request for a user this server does not own, or one with a missing user
/// field, is answered `not_found` (D5; L5 answers rather than hanging the waiter).
/// Unlike a KeyPackage request this consumes nothing.
pub async fn on_identity_request(
    state: &State,
    requester_server_id: String,
    request: pb::IdentityRequest,
) {
    let request_id = request.request_id;
    let not_found = pb::IdentityResponse {
        request_id,
        not_found: true,
        ..Default::default()
    };
    let response = match request.user_id {
        Some(user_id) if user_id.server_id == state.config.server_id => {
            let username = user_id.username;
            let requester = requester_server_id.clone();
            let looked_up = state
                .store
                .call(move |conn| {
                    // service-accounts: The referee lives on its own game server.
                    // Its service account serves game groups on other servers, so
                    // its identity goes to any linked peer.
                    if let Some(account) = crate::service_accounts::active(conn)?
                        && account.username == username
                    {
                        return Ok(Some((
                            account.identity_public_key.to_vec(),
                            AccountClass::Referee,
                        )));
                    }
                    // Minimize cross-server exposure (D5/D9): serve the identity
                    // only when the requester already shares a group this server
                    // hosts with the user, never as a general directory. An
                    // unshared user is answered exactly like an unknown one (no
                    // existence leak).
                    if !crate::federation::members::shares_hosted_group_with_server(
                        conn, &username, &requester,
                    )? {
                        return Ok(None);
                    }
                    Ok(records::user(conn, &username)?
                        .map(|user| (user.identity_public_key, AccountClass::User)))
                })
                .await;
            match looked_up {
                Ok(Some((identity_public_key, class))) => pb::IdentityResponse {
                    request_id,
                    not_found: false,
                    identity_public_key,
                    account_class: class.to_wire(),
                },
                Ok(None) => not_found,
                Err(error) => {
                    tracing::warn!(%error, "identity request: lookup for a peer failed");
                    return;
                }
            }
        }
        // No user id, or a user this server does not own: not_found (D5, L5).
        _ => not_found,
    };
    if let Some(sender) = state.federation_links.sender(&requester_server_id) {
        let frame = pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::IdentityResponse(response)),
        };
        if sender.try_send(frame).is_err() {
            tracing::debug!(requester_server_id = %requester_server_id, "federation link busy or down; identity response dropped");
        }
    }
}
