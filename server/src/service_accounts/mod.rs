//! service-accounts: the server's one service account, the game referee
//! (change `service-class-referee`). The startup reconcile of the host config's
//! `[referee_account]` section, the audit trail, and the store reads the
//! services use. The rules themselves live in `protocol::service_accounts`.

use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use protocol::service_accounts::{
    IDENTITY_KEY_LEN, Reconcile, ReconcileError, ServiceAccountConfig, StoredServiceAccount,
    fingerprint,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::auth;
use crate::messaging::Context;
use crate::runtime::State;
use crate::runtime::clock::unix_millis;
use crate::store::{StoreError, records};

/// An audited service-account event (service-accounts: Service account changes
/// are audited).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditEvent {
    /// The config provisioned the account.
    Provisioned,
    /// The config changed the account's key.
    KeyRotated,
    /// The config's section was removed.
    Revoked,
    /// The account's first device registered.
    DeviceRegistered,
    /// A new device replaced the account's previous one.
    DeviceReplaced,
}

impl AuditEvent {
    /// The text stored in `service_account_audit.event`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Provisioned => "provisioned",
            Self::KeyRotated => "key_rotated",
            Self::Revoked => "revoked",
            Self::DeviceRegistered => "device_registered",
            Self::DeviceReplaced => "device_replaced",
        }
    }
}

/// Appends one audit row and logs the same event, with fingerprints only.
pub(crate) fn audit(
    tx: &Transaction<'_>,
    event: AuditEvent,
    username: &str,
    old_key: Option<&[u8]>,
    new_key: Option<&[u8]>,
    now: SystemTime,
) -> Result<(), StoreError> {
    let old_fingerprint = old_key.map(fingerprint);
    let new_fingerprint = new_key.map(fingerprint);
    tx.execute(
        "INSERT INTO service_account_audit (at, event, username, old_fingerprint, new_fingerprint)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            unix_millis(now),
            event.as_str(),
            username,
            old_fingerprint,
            new_fingerprint
        ],
    )?;
    tracing::info!(
        event = event.as_str(),
        %username,
        old_fingerprint = old_fingerprint.as_deref().unwrap_or("-"),
        new_fingerprint = new_fingerprint.as_deref().unwrap_or("-"),
        "service account audit"
    );
    Ok(())
}

fn key_array(bytes: Vec<u8>) -> Result<[u8; IDENTITY_KEY_LEN], StoreError> {
    bytes
        .try_into()
        .map_err(|_| StoreError::Inconsistent("a service account key is not 32 bytes".into()))
}

fn stored_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(String, Vec<u8>, bool)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

fn to_stored(
    (username, key, revoked): (String, Vec<u8>, bool),
) -> Result<StoredServiceAccount, StoreError> {
    Ok(StoredServiceAccount {
        username,
        identity_public_key: key_array(key)?,
        revoked,
    })
}

/// The server's non-revoked service account, if any.
pub fn active(conn: &Connection) -> Result<Option<StoredServiceAccount>, StoreError> {
    conn.query_row(
        "SELECT username, identity_public_key, revoked_at IS NOT NULL
         FROM service_accounts WHERE revoked_at IS NULL",
        [],
        stored_row,
    )
    .optional()?
    .map(to_stored)
    .transpose()
}

/// Whether `username` is a service account's, revoked or not: the same test
/// the auth layer applies to a session's caller.
pub fn is_service_user(conn: &Connection, username: &str) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM service_accounts WHERE username = ?1)",
        params![username],
        |row| row.get(0),
    )?)
}

/// The row the reconcile compares `configured` against: the row with the
/// configured username, else the non-revoked row.
fn compared(
    conn: &Connection,
    configured: Option<&str>,
) -> Result<Option<StoredServiceAccount>, StoreError> {
    conn.query_row(
        "SELECT username, identity_public_key, revoked_at IS NOT NULL
         FROM service_accounts WHERE username = ?1 OR revoked_at IS NULL
         ORDER BY coalesce(username = ?1, 0) DESC LIMIT 1",
        params![configured],
        stored_row,
    )
    .optional()?
    .map(to_stored)
    .transpose()
}

/// Revokes every active device of the service account `username` through the
/// existing revoked-device path (group-membership: Revoked devices leave every
/// group). Returns the revoked devices and the members owed a Remove proposal.
pub(crate) fn revoke_devices(
    tx: &Transaction<'_>,
    ctx: &Context<'_>,
    username: &str,
) -> Result<(Vec<DeviceId>, Vec<DeviceId>), StoreError> {
    let mut revoked = Vec::new();
    let mut notify = Vec::new();
    for device in records::active_devices(tx, username)? {
        if auth::revoke_device(tx, &device.device_id, ctx.now)? {
            notify.extend(crate::messaging::evict_revoked(tx, ctx, &device.device_id)?);
            revoked.push(device.device_id);
        }
    }
    Ok((revoked, notify))
}

/// What the startup reconcile did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciled {
    /// The decision `protocol::service_accounts::reconcile` made.
    pub action: Reconcile,
    /// The service devices it revoked.
    pub revoked: Vec<DeviceId>,
    /// The members owed the server's Remove of those devices.
    pub notify: Vec<DeviceId>,
}

/// Reconciles `service_accounts` with `config` in `tx` (service-accounts:
/// Service account is provisioned from host config; Rotating or revoking the
/// service key). An `Err` inner result means the server must refuse to start;
/// nothing was written.
pub(crate) fn reconcile(
    tx: &Transaction<'_>,
    ctx: &Context<'_>,
    config: Option<&ServiceAccountConfig>,
) -> Result<Result<Reconciled, ReconcileError>, StoreError> {
    let configured = config.map(|config| config.username.as_str());
    let stored = compared(tx, configured)?;
    let username_is_user = match configured {
        Some(username) => records::user(tx, username)?.is_some(),
        None => false,
    };
    let action =
        match protocol::service_accounts::reconcile(config, stored.as_ref(), username_is_user) {
            Ok(action) => action,
            Err(error) => return Ok(Err(error)),
        };
    let now = ctx.now;
    let (revoked, notify) = match (&action, config, &stored) {
        (Reconcile::Provision, Some(config), _) => {
            tx.execute(
                "INSERT INTO service_accounts (username, class, identity_public_key, created_at)
                 VALUES (?1, 'referee', ?2, ?3)",
                params![
                    config.username,
                    config.identity_public_key.as_slice(),
                    unix_millis(now)
                ],
            )?;
            audit(
                tx,
                AuditEvent::Provisioned,
                &config.username,
                None,
                Some(&config.identity_public_key),
                now,
            )?;
            (Vec::new(), Vec::new())
        }
        (Reconcile::Rotate { old, new }, Some(config), _) => {
            tx.execute(
                "UPDATE service_accounts SET identity_public_key = ?2 WHERE username = ?1",
                params![config.username, new.as_slice()],
            )?;
            let revoked = revoke_devices(tx, ctx, &config.username)?;
            audit(
                tx,
                AuditEvent::KeyRotated,
                &config.username,
                Some(old),
                Some(new),
                now,
            )?;
            revoked
        }
        (Reconcile::Revoke, _, Some(stored)) => {
            tx.execute(
                "UPDATE service_accounts SET revoked_at = ?2 WHERE username = ?1",
                params![stored.username, unix_millis(now)],
            )?;
            let revoked = revoke_devices(tx, ctx, &stored.username)?;
            audit(
                tx,
                AuditEvent::Revoked,
                &stored.username,
                Some(&stored.identity_public_key),
                None,
                now,
            )?;
            revoked
        }
        _ => (Vec::new(), Vec::new()),
    };
    if !revoked.is_empty() {
        tracing::info!(
            devices = revoked.len(),
            "revoked the service account's devices"
        );
    }
    Ok(Ok(Reconciled {
        action,
        revoked,
        notify,
    }))
}

/// Runs [`reconcile`] in one transaction against `state`'s config, at start.
/// Wakes the members owed a Remove.
pub(crate) async fn reconcile_at_start(state: &State) -> Result<Reconciled, StartupError> {
    let config = state.config.clone();
    let keys = state.keys.clone();
    let now = state.clock.now();
    let hub = state.hub.clone();
    let reconciled = state
        .store
        .call(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let ctx = Context {
                server_id: &config.server_id,
                keys: &keys,
                now,
                limits: config.limits,
                referee: config.game.referee.as_deref(),
                hub: &hub,
            };
            let reconciled = reconcile(&tx, &ctx, config.referee_account.as_ref())?;
            if reconciled.is_ok() {
                tx.commit()?;
            }
            Ok(reconciled)
        })
        .await??;
    for device_id in &reconciled.revoked {
        let _ = state.revocations.send(*device_id);
    }
    crate::messaging::notify(
        state,
        reconciled.notify.clone(),
        crate::push::PingClass::Nudge,
    );
    Ok(reconciled)
}

/// Why the startup reconcile failed.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    /// The config cannot be applied (service-accounts: A server holds at most
    /// one service account).
    #[error("[referee_account]: {0}")]
    Refused(#[from] ReconcileError),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}
