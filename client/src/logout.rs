//! client-runtime: Logout clears local state and returns to first-run. What is
//! left when a device logged out without reaching the server: one record in the
//! key store, used for nothing but revoking that device once there is a
//! connection (change `quiet-devices-self-rejoin`, design D13).

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ed25519_dalek::SigningKey;
use parking_lot::Mutex;
use zeroize::{Zeroize, Zeroizing};

use crate::clock::{from_unix_millis, unix_millis};
use crate::engine::Shared;
use crate::events::DeviceId;
use crate::keystore::{KeyName, KeyStore, KeyStoreError};
use crate::net::{Backoff, Conn, NetError, ServerTrust};
use crate::pb;

/// How long a logout waits for the server before it wipes the device anyway.
pub const LOGOUT_WAIT: Duration = Duration::from_secs(3);

/// How long the record is kept.
pub const RECORD_KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The most devices remembered, the newest: each logout without a connection on
/// this installation leaves one.
pub const MAX_RECORDS: usize = 4;

/// How long one attempt to revoke may take.
const ATTEMPT: Duration = Duration::from_secs(30);

/// First byte of the saved form.
const VERSION: u8 = 1;

/// A device that logged out before the server heard of it.
pub struct LogoutRecord {
    /// Where its server is reached.
    pub address: String,
    /// SHA-256 of the server's TLS SubjectPublicKeyInfo.
    pub pin: [u8; 32],
    /// The device.
    pub device: DeviceId,
    /// Its auth key.
    pub auth_key: Zeroizing<[u8; 32]>,
    /// When it logged out.
    pub at: SystemTime,
}

impl std::fmt::Debug for LogoutRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogoutRecord").finish_non_exhaustive()
    }
}

impl LogoutRecord {
    /// Whether it is too old to use at `now`.
    pub fn expired(&self, now: SystemTime) -> bool {
        now.duration_since(self.at)
            .is_ok_and(|age| age >= RECORD_KEPT)
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&unix_millis(self.at).to_be_bytes());
        out.extend_from_slice(&self.pin);
        out.extend_from_slice(&self.device);
        out.extend_from_slice(self.auth_key.as_slice());
        let address = self.address.as_bytes();
        let length = u16::try_from(address.len()).unwrap_or(0);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(address.get(..usize::from(length)).unwrap_or_default());
    }

    fn decode(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let (at, rest) = bytes.split_first_chunk::<8>()?;
        let (pin, rest) = rest.split_first_chunk::<32>()?;
        let (device, rest) = rest.split_first_chunk::<16>()?;
        let (auth_key, rest) = rest.split_first_chunk::<32>()?;
        let (length, rest) = rest.split_first_chunk::<2>()?;
        let (address, rest) = rest.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
        let record = Self {
            address: std::str::from_utf8(address).ok()?.to_owned(),
            pin: *pin,
            device: *device,
            auth_key: Zeroizing::new(*auth_key),
            at: from_unix_millis(i64::from_be_bytes(*at)),
        };
        Some((record, rest))
    }
}

/// The records in `store`; whatever this version did not write counts as none.
pub fn load(store: &dyn KeyStore) -> Result<Vec<LogoutRecord>, KeyStoreError> {
    let Some(saved) = store.get(KeyName::LogoutRecord)? else {
        return Ok(Vec::new());
    };
    let mut records = Vec::new();
    let Some((&VERSION, mut rest)) = saved.split_first() else {
        return Ok(records);
    };
    while let Some((record, more)) = LogoutRecord::decode(rest) {
        records.push(record);
        rest = more;
    }
    Ok(records)
}

fn save(store: &dyn KeyStore, records: &[LogoutRecord]) -> Result<(), KeyStoreError> {
    if records.is_empty() {
        return store.delete(KeyName::LogoutRecord);
    }
    let mut bytes = vec![VERSION];
    for record in records {
        record.encode(&mut bytes);
    }
    let saved = store.set(KeyName::LogoutRecord, &bytes);
    bytes.zeroize();
    saved
}

/// Held while the saved records are read and written again.
static RECORDS: Mutex<()> = Mutex::new(());

/// Adds `record` to those in `store`, dropping the oldest above [`MAX_RECORDS`].
pub fn remember(store: &dyn KeyStore, record: LogoutRecord) -> Result<(), KeyStoreError> {
    let _held = RECORDS.lock();
    let mut records = load(store)?;
    records.retain(|old| old.device != record.device);
    records.push(record);
    let surplus = records.len().saturating_sub(MAX_RECORDS);
    records.drain(..surplus);
    save(store, &records)
}

/// Deletes the record of `device` from `store`.
pub fn forget(store: &dyn KeyStore, device: &DeviceId) -> Result<(), KeyStoreError> {
    let _held = RECORDS.lock();
    let mut records = load(store)?;
    records.retain(|record| record.device != *device);
    save(store, &records)
}

/// Whether the server's answer `error` says that the device is revoked already or
/// that it does not know it, so there is nothing left to revoke.
pub fn is_settled(error: &NetError) -> bool {
    matches!(error, NetError::Rpc(status) if matches!(
        status.code(),
        tonic::Code::PermissionDenied | tonic::Code::Unauthenticated | tonic::Code::NotFound
    ))
}

/// Calls `Devices.RevokeDevice` on the record's own device id, and nothing else.
async fn revoke(
    record: &LogoutRecord,
    app_version: Option<&str>,
    now: SystemTime,
) -> Result<(), NetError> {
    let trust = ServerTrust {
        pin: record.pin,
        authority: None,
        seq: 0,
        server_id: String::new(),
    };
    let conn = Conn::open(&record.address, &trust, app_version).await?;
    let device = pb::DeviceRef {
        user_id: None,
        device_id: record.device.to_vec(),
    };
    let key = SigningKey::from_bytes(&record.auth_key);
    let session = conn.authenticate(&key, device, now).await?;
    conn.devices()
        .revoke_device(session.request(pb::RevokeDeviceRequest {
            device_id: record.device.to_vec(),
        })?)
        .await?;
    Ok(())
}

/// Revokes every device that logged out without a connection, retrying until each
/// record is settled or expired.
pub(crate) async fn revoke_logged_out(shared: Arc<Shared>) {
    let mut backoff = Backoff::new();
    loop {
        match attempt_all(&shared).await {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "cannot read the logout record"),
        }
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

/// One round over the records; whether none is left.
async fn attempt_all(shared: &Shared) -> Result<bool, crate::ClientError> {
    let keys = Arc::clone(&shared.key_store);
    let records = crate::client::blocking(move || Ok(load(keys.as_ref())?)).await?;
    // A logout cut short before the wipe: the device is still in use.
    let in_use = shared.store.account()?.map(|account| account.device_id);
    let mut left = false;
    for record in records {
        let now = shared.clock.now();
        let done = if in_use == Some(record.device) || record.expired(now) {
            true
        } else {
            let attempt = revoke(&record, shared.app_version.as_deref(), now);
            match tokio::time::timeout(ATTEMPT, attempt).await {
                Ok(Ok(())) => {
                    tracing::info!("revoked a device that had logged out offline");
                    true
                }
                Ok(Err(error)) => {
                    tracing::debug!(%error, "could not revoke a logged-out device");
                    is_settled(&error)
                }
                Err(_) => false,
            }
        };
        if done {
            let keys = Arc::clone(&shared.key_store);
            let device = record.device;
            crate::client::blocking(move || Ok(forget(keys.as_ref(), &device)?)).await?;
        } else {
            left = true;
        }
    }
    Ok(!left)
}
