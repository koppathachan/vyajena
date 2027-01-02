//! Keys service: the KeyPackage directory and identity keys (key-directory:
//! KeyPackage upload; KeyPackage fetch; Identity key lookup; server-core
//! task 5.1, client-core task 5.5).

use std::time::SystemTime;

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{ExtensionType, KeyPackageIn, ProtocolVersion};
use openmls_rust_crypto::RustCrypto;
use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, DM_EXTENSION_TYPE,
    MAX_READD_REASON_BYTES, NAMED_EXTENSION_TYPE, PAUSE_EXTENSION_TYPE,
};
use protocol::invite_verified_identity::CHALLENGE_PROOF_LEN;
use protocol::key_directory::KEY_PACKAGES_LOW_WATER_MARK;
use protocol::service_accounts::AccountClass;
use rusqlite::{OptionalExtension, Transaction, params};
use tonic::{Request, Response, Status};

use crate::auth::caller;
use crate::membership::group::RejoinStateError;
use crate::membership::proof;
use crate::membership::{
    CIPHERSUITE, CommitContext, certificate, group, inactivity, joins, paused, readd, roster,
};
use crate::messaging;
use crate::pb;
use crate::pb::keys_server::{Keys, KeysServer};
use crate::runtime::clock::unix_millis;
use crate::runtime::{KeyPackagesLow, State};
use crate::store::StoreError;
use crate::store::records::{self, DeviceRow};

/// The gRPC service.
pub fn service(state: &State) -> KeysServer<KeysService> {
    KeysServer::new(KeysService {
        state: state.clone(),
    })
}

/// Implements `vyajena.v1.Keys`.
pub struct KeysService {
    state: State,
}

/// Checks one uploaded KeyPackage against the uploading device
/// (key-directory: KeyPackage upload): it parses and verifies, uses the one
/// ciphersuite, its credential carries exactly the device's registered
/// certificate, its leaf signature key is the certificate's MLS key, and its
/// capabilities list [`ADMIN_EXTENSION_TYPE`]. Returns whether they also list
/// [`DM_EXTENSION_TYPE`] (direct-messages: Old apps never join a DM) and
/// [`NAMED_EXTENSION_TYPE`] (multi-group: Named groups reach only v3 apps).
fn check_key_package(
    crypto: &RustCrypto,
    bytes: &[u8],
    device: &DeviceRow,
) -> Result<Caps, Status> {
    let key_package = KeyPackageIn::tls_deserialize_exact(bytes)
        .map_err(|_| Status::invalid_argument("a KeyPackage does not parse"))?
        .validate(crypto, ProtocolVersion::Mls10)
        .map_err(|e| Status::invalid_argument(format!("a KeyPackage is invalid: {e}")))?;
    if key_package.ciphersuite() != CIPHERSUITE {
        return Err(Status::invalid_argument(
            "KeyPackages must use MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519",
        ));
    }
    let leaf = key_package.leaf_node();
    // Without the admin group-context extension in its capabilities the
    // device could never be added (server-core design D10).
    if !leaf
        .capabilities()
        .extensions()
        .contains(&ExtensionType::Unknown(ADMIN_EXTENSION_TYPE))
    {
        return Err(Status::invalid_argument(
            "a KeyPackage's capabilities do not list the admin group-context extension 0xF0A1",
        ));
    }
    let carries_own_certificate =
        certificate::from_credential(leaf.credential()).is_some_and(|signed| {
            signed.certificate == device.certificate
                && signed.signature == device.certificate_signature
        });
    if !carries_own_certificate {
        return Err(Status::permission_denied(
            "a KeyPackage's credential is not the uploading device's certificate",
        ));
    }
    if leaf.signature_key().as_slice() != device.mls_signature_public_key.as_slice() {
        return Err(Status::permission_denied(
            "a KeyPackage's signature key is not the certificate's MLS key",
        ));
    }
    let extensions = leaf.capabilities().extensions();
    Ok(Caps {
        dm: extensions.contains(&ExtensionType::Unknown(DM_EXTENSION_TYPE)),
        named: extensions.contains(&ExtensionType::Unknown(NAMED_EXTENSION_TYPE)),
        channels: extensions.contains(&ExtensionType::Unknown(CHANNELS_EXTENSION_TYPE)),
        admin_set: extensions.contains(&ExtensionType::Unknown(ADMIN_SET_EXTENSION_TYPE)),
        pause: extensions.contains(&ExtensionType::Unknown(PAUSE_EXTENSION_TYPE)),
        extensions: extensions.to_vec(),
    })
}

/// The extension types a stored KeyPackage's leaf capabilities list, or `None`
/// if it no longer validates (an expired lifetime, say).
fn listed_extensions(crypto: &RustCrypto, bytes: &[u8]) -> Option<Vec<ExtensionType>> {
    let key_package = KeyPackageIn::tls_deserialize_exact(bytes)
        .ok()?
        .validate(crypto, ProtocolVersion::Mls10)
        .ok()?;
    Some(key_package.leaf_node().capabilities().extensions().to_vec())
}

/// The extension types the device's stored last-resort KeyPackage lists: what
/// its current app supports.
fn last_resort_extensions(
    tx: &Transaction<'_>,
    crypto: &RustCrypto,
    device_id: &DeviceId,
) -> Result<Option<Vec<ExtensionType>>, StoreError> {
    let bytes: Option<Vec<u8>> = tx
        .query_row(
            "SELECT key_package FROM key_packages WHERE device_id = ?1 AND last_resort = 1",
            params![device_id.as_slice()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(bytes.and_then(|bytes| listed_extensions(crypto, &bytes)))
}

/// key-directory: KeyPackage upload. Deletes the device's one-time KeyPackages
/// that do not list every extension in `current` (its last-resort KeyPackage's): an older app made them, and handing one out would add the
/// device without a capability its app now has. Returns how many it deleted.
fn drop_stale_one_time(
    tx: &Transaction<'_>,
    crypto: &RustCrypto,
    device_id: &DeviceId,
    current: &[ExtensionType],
) -> Result<usize, StoreError> {
    let stored: Vec<(i64, Vec<u8>)> = tx
        .prepare(
            "SELECT id, key_package FROM key_packages WHERE device_id = ?1 AND last_resort = 0",
        )?
        .query_map(params![device_id.as_slice()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut delete = tx.prepare("DELETE FROM key_packages WHERE id = ?1")?;
    let mut deleted = 0;
    for (id, bytes) in stored {
        let stale = listed_extensions(crypto, &bytes)
            .is_none_or(|listed| current.iter().any(|wanted| !listed.contains(wanted)));
        if stale {
            deleted += delete.execute(params![id])?;
        }
    }
    Ok(deleted)
}

/// The optional group-context extensions a KeyPackage lists.
#[derive(Debug, Clone)]
struct Caps {
    dm: bool,
    named: bool,
    channels: bool,
    admin_set: bool,
    pause: bool,
    /// Every extension type the leaf capabilities list.
    extensions: Vec<ExtensionType>,
}

/// Which capability a fetch for a group needs (key-directory: KeyPackage fetch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub(crate) enum Needs {
    Nothing = 0,
    Dm = 1,
    Named = 2,
    Channels = 3,
}

/// Checks every KeyPackage of an upload; one bad one fails it all. Returns
/// the capabilities of each one-time KeyPackage and of the last-resort one.
fn check_upload(
    crypto: &RustCrypto,
    one_time: &[Vec<u8>],
    last_resort: &[u8],
    device: &DeviceRow,
) -> Result<(Vec<Caps>, Caps), Status> {
    let mut flags = Vec::with_capacity(one_time.len());
    for bytes in one_time {
        flags.push(check_key_package(crypto, bytes, device)?);
    }
    Ok((flags, check_key_package(crypto, last_resort, device)?))
}

fn store_key_packages(
    tx: &Transaction<'_>,
    device_id: &DeviceId,
    one_time: &[Vec<u8>],
    last_resort: &[u8],
    flags: &(Vec<Caps>, Caps),
    now: SystemTime,
) -> Result<(), StoreError> {
    let mut insert = tx.prepare(
        "INSERT INTO key_packages (device_id, key_package, last_resort, uploaded_at, dm_capable,
                                   named_group_capable, channels_capable, admin_set_capable,
                                   pause_capable)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for (key_package, caps) in one_time.iter().zip(&flags.0) {
        insert.execute(params![
            device_id.as_slice(),
            key_package,
            false,
            unix_millis(now),
            caps.dm,
            caps.named,
            caps.channels,
            caps.admin_set,
            caps.pause
        ])?;
    }
    // The new last-resort KeyPackage replaces the old one.
    tx.execute(
        "DELETE FROM key_packages WHERE device_id = ?1 AND last_resort = 1",
        params![device_id.as_slice()],
    )?;
    insert.execute(params![
        device_id.as_slice(),
        last_resort,
        true,
        unix_millis(now),
        flags.1.dm,
        flags.1.named,
        flags.1.channels,
        flags.1.admin_set,
        flags.1.pause
    ])?;
    Ok(())
}

/// Takes one KeyPackage of `device_id`: the oldest one-time one, which is
/// deleted, or else the last-resort one, which stays. With `needs`, only one
/// that lists the extension of a DM or named group (key-directory: KeyPackage
/// fetch).
/// What a KeyPackage claim yields.
pub(crate) struct ClaimedKeyPackages {
    /// The account's identity key.
    pub identity_public_key: Vec<u8>,
    /// Its class (service-accounts: Clients learn the account class with the
    /// identity key).
    pub class: AccountClass,
    /// A `DeviceKeyPackage` per device with usable key material.
    pub devices: Vec<pb::DeviceKeyPackage>,
    /// The low-water replenishment signals.
    pub low: Vec<KeyPackagesLow>,
}

/// key-directory + server-federation (D13): claims and consumes one KeyPackage
/// per non-revoked device of `username`, exactly as `FetchKeyPackages` does, and
/// returns the user's identity key, a `DeviceKeyPackage` for each device that has
/// usable key material, and the low-water signals. `wanted` empty means every
/// non-revoked device; non-empty restricts to those (16-byte ids). Returns `None`
/// when the user is unknown or a listed device is not a non-revoked device of the
/// user (the caller maps that to `NOT_FOUND`). Runs in the caller's transaction.
pub(crate) fn claim_key_packages(
    tx: &Transaction<'_>,
    username: &str,
    wanted: &[DeviceId],
    needs: Needs,
) -> Result<Option<ClaimedKeyPackages>, StoreError> {
    let Some(account) = records::account(tx, username)? else {
        return Ok(None);
    };
    let mut devices = records::active_devices(tx, &account.username)?;
    if !wanted.is_empty() {
        if wanted
            .iter()
            .any(|id| !devices.iter().any(|d| d.device_id == *id))
        {
            return Ok(None);
        }
        devices.retain(|d| wanted.contains(&d.device_id));
    }
    let mut entries = Vec::with_capacity(devices.len());
    let mut low = Vec::new();
    let crypto = RustCrypto::default();
    for device in devices {
        // key-directory: KeyPackage upload. Never hand out a one-time
        // KeyPackage an older app of this device made.
        if let Some(current) = last_resort_extensions(tx, &crypto, &device.device_id)? {
            drop_stale_one_time(tx, &crypto, &device.device_id, &current)?;
        }
        let before = records::one_time_key_packages(tx, &device.device_id)?;
        // A device that never uploaded KeyPackages cannot be added yet and is
        // left out.
        if let Some(key_package) = take_key_package(tx, &device.device_id, needs)? {
            let remaining = before.saturating_sub(1);
            if before > 0 && (remaining as usize) < KEY_PACKAGES_LOW_WATER_MARK {
                low.push(KeyPackagesLow {
                    device_id: device.device_id,
                    remaining,
                });
            }
            entries.push(pb::DeviceKeyPackage {
                certificate: Some(pb::SignedDeviceCertificate {
                    certificate: device.certificate,
                    signature: device.certificate_signature,
                }),
                key_package,
            });
        }
    }
    Ok(Some(ClaimedKeyPackages {
        identity_public_key: account.identity_public_key,
        class: account.class,
        devices: entries,
        low,
    }))
}

fn take_key_package(
    tx: &Transaction<'_>,
    device_id: &DeviceId,
    needs: Needs,
) -> Result<Option<Vec<u8>>, StoreError> {
    let one_time: Option<Vec<u8>> = tx
        .query_row(
            "DELETE FROM key_packages WHERE id = (
                 SELECT id FROM key_packages WHERE device_id = ?1 AND last_resort = 0
                   AND (?2 = 0 OR (?2 = 1 AND dm_capable = 1) OR (?2 = 2 AND named_group_capable = 1)
                        OR (?2 = 3 AND channels_capable = 1))
                 ORDER BY id LIMIT 1)
             RETURNING key_package",
            params![device_id.as_slice(), needs as i64],
            |row| row.get(0),
        )
        .optional()?;
    if one_time.is_some() {
        return Ok(one_time);
    }
    Ok(tx
        .query_row(
            "SELECT key_package FROM key_packages WHERE device_id = ?1 AND last_resort = 1
               AND (?2 = 0 OR (?2 = 1 AND dm_capable = 1) OR (?2 = 2 AND named_group_capable = 1)
                    OR (?2 = 3 AND channels_capable = 1))",
            params![device_id.as_slice(), needs as i64],
            |row| row.get(0),
        )
        .optional()?)
}

#[tonic::async_trait]
impl Keys for KeysService {
    async fn upload_key_packages(
        &self,
        request: Request<pb::UploadKeyPackagesRequest>,
    ) -> Result<Response<pb::UploadKeyPackagesResponse>, Status> {
        let caller = caller(&request)?.clone();
        let request = request.into_inner();
        if request.last_resort_key_package.is_empty() {
            return Err(Status::invalid_argument(
                "exactly one last-resort KeyPackage is required",
            ));
        }
        let now = self.state.clock.now();
        let count = request.key_packages.len();
        let server_id = self.state.config.server_id.clone();
        let device_id = caller.device_id;
        let (announce, offerable) = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let device = records::device(&tx, &caller.device_id)?
                    .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
                let crypto = RustCrypto::default();
                // One bad KeyPackage fails the whole upload.
                let flags = match check_upload(
                    &crypto,
                    &request.key_packages,
                    &request.last_resort_key_package,
                    &device,
                ) {
                    Ok(flags) => flags,
                    Err(status) => return Ok(Err(status)),
                };
                let stale =
                    drop_stale_one_time(&tx, &crypto, &caller.device_id, &flags.1.extensions)?;
                if stale > 0 {
                    tracing::info!(stale, "an upgraded app's upload replaced stale KeyPackages");
                }
                store_key_packages(
                    &tx,
                    &caller.device_id,
                    &request.key_packages,
                    &request.last_resort_key_package,
                    &flags,
                    now,
                )?;
                // group-membership: Automatic add of new users;
                // direct-messages: DM members kept complete.
                let mut announce = joins::after_upload(&tx, &caller.device_id, &server_id)?;
                // channels: Everyone is in the channels group.
                announce.extend(crate::channels::notices_about(
                    &tx,
                    &caller.device_id,
                    &server_id,
                )?);
                let offerable = proof::is_offerable(&tx, &caller.device_id)?;
                tx.commit()?;
                Ok(Ok((announce, offerable)))
            })
            .await??;
        tracing::debug!(one_time = count, "stored KeyPackages");
        if !announce.is_empty() {
            tracing::info!("a new device waits to be added; telling the admin's devices");
        }
        for (helper, notice) in announce {
            self.state.hub.send_frame(&helper, notice);
        }
        if offerable {
            proof::start_offer(&self.state, device_id, None);
        }
        Ok(Response::new(pb::UploadKeyPackagesResponse {}))
    }

    // group-membership: Re-add after an unusable Welcome (welcome-recovery
    // design D2-D4).
    async fn request_readd(
        &self,
        request: Request<pb::RequestReaddRequest>,
    ) -> Result<Response<pb::RequestReaddResponse>, Status> {
        let caller = caller(&request)?.clone();
        let request = request.into_inner();
        if request.last_resort_key_package.is_empty() {
            return Err(Status::invalid_argument(
                "exactly one last-resort KeyPackage is required",
            ));
        }
        if request.reason.len() > MAX_READD_REASON_BYTES {
            return Err(Status::invalid_argument(format!(
                "the reason is over {MAX_READD_REASON_BYTES} bytes"
            )));
        }
        let now = self.state.clock.now();
        let device = crate::runtime::redact(&caller.device_id);
        // group-membership: Re-add request limit per group (the lobby is the
        // empty group id).
        let limit_group = request.group_id.clone();
        let limited = !self
            .state
            .readd_asks
            .allowed(&caller.device_id, &limit_group, now);
        let server_id = self.state.config.server_id.clone();
        let keys = self.state.keys.clone();
        let limits = self.state.config.limits;
        let referee = self.state.config.game.referee.clone();
        let hub = self.state.hub.clone();
        let refused_seq = request.refused_welcome_seq;
        let reason = request.reason.clone();
        let device_id = caller.device_id;
        let decided = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let device = records::device(&tx, &caller.device_id)?
                    .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
                let crypto = RustCrypto::default();
                let flags = match check_upload(
                    &crypto,
                    &request.key_packages,
                    &request.last_resort_key_package,
                    &device,
                ) {
                    Ok(flags) => flags,
                    Err(status) => return Ok(Err(status)),
                };
                // The group the device says it is stuck out of: a DM or named group
                // it names, or the lobby when the `group_id` is empty or the lobby's
                // own (group-membership: A re-add request costs no lobby leaf).
                let lobby_id = messaging::group_row(&tx)?.map(|(gid, _)| gid);
                let lobby =
                    request.group_id.is_empty() || lobby_id.as_ref() == Some(&request.group_id);
                let target: Option<(Vec<u8>, bool)> = if lobby {
                    lobby_id.map(|gid| (gid, false))
                } else {
                    group::GroupState::load(&tx, &request.group_id)?
                        .map(|state| (request.group_id.clone(), state.kind().is_dm()))
                };
                // server-federation: A stuck peer member is added again. The
                // group's home knows its members; this server passes the ask on.
                let home = if lobby {
                    None
                } else {
                    crate::federation::homes::home_of(&tx, &request.group_id)?
                };
                let member = match &target {
                    _ if let Some(home) = &home => {
                        crate::federation::revocations::has_user_home(&tx, &caller.username, home)?
                    }
                    // self-rejoin: Return setting. A paused device is a member that
                    // may ask.
                    Some((gid, _)) => {
                        readd::is_member(&tx, &caller.device_id, gid)?
                            || paused::is_paused(&tx, gid, &caller.device_id)?
                    }
                    None => false,
                };
                // group-membership: Approved devices return without a person. A stuck
                // device may ask; nothing is added until an admin or the DM peer
                // confirms. The only guards are a re-add's own Welcome already
                // being queued (process that first) and the per-group daily limit.
                // Inactivity no longer latches an "already waiting" state — a
                // merely undeliverable device keeps its leaf (change
                // `membership-liveness-split`).
                let outcome = if !member {
                    pb::ReaddOutcome::NotAMember
                } else if match &home {
                    Some(_) => readd::welcome_queued_in(
                        &tx,
                        &caller.device_id,
                        &request.group_id,
                        refused_seq,
                    )?,
                    None => readd::welcome_queued(&tx, &caller.device_id, refused_seq)?,
                } {
                    pb::ReaddOutcome::WelcomeQueued
                } else if limited {
                    pb::ReaddOutcome::LimitReached
                } else {
                    pb::ReaddOutcome::Asked
                };
                if let Some(home) = home {
                    if outcome == pb::ReaddOutcome::Asked {
                        tx.execute(
                            "DELETE FROM key_packages WHERE device_id = ?1",
                            params![caller.device_id.as_slice()],
                        )?;
                        store_key_packages(
                            &tx,
                            &caller.device_id,
                            &request.key_packages,
                            &request.last_resort_key_package,
                            &flags,
                            now,
                        )?;
                        crate::federation::readd::enqueue(
                            &tx,
                            &home,
                            &request.group_id,
                            pb::UserId {
                                username: caller.username.clone(),
                                server_id: server_id.clone(),
                            },
                            &caller.device_id,
                        )?;
                        tx.commit()?;
                    }
                    return Ok(Ok((outcome, Vec::new(), Vec::new())));
                }
                let Some((group_id, is_dm)) = target.filter(|_| outcome == pb::ReaddOutcome::Asked)
                else {
                    return Ok(Ok((outcome, Vec::new(), Vec::new())));
                };
                // group-membership: Advisory prompts are not repeated. A fresh ask
                // makes each device that may re-add it due the prompt once more.
                crate::membership::prompts::clear_target(&tx, &group_id, &caller.device_id)?;
                tx.execute(
                    "DELETE FROM key_packages WHERE device_id = ?1",
                    params![caller.device_id.as_slice()],
                )?;
                store_key_packages(
                    &tx,
                    &caller.device_id,
                    &request.key_packages,
                    &request.last_resort_key_package,
                    &flags,
                    now,
                )?;
                let ctx = messaging::Context {
                    server_id: &server_id,
                    keys: &keys,
                    now,
                    limits,
                    referee: referee.as_deref(),
                    hub: &hub,
                };
                // self-rejoin: Return setting, Return limit. A paused device has no
                // leaf to remove and is not stuck elsewhere: the ask is recorded and
                // the helpers hear of it once they may add it back.
                if paused::is_paused(&tx, &group_id, &caller.device_id)? {
                    paused::mark_asked(&tx, &group_id, &caller.device_id, now)?;
                    let row = group::row(&tx, &group_id)?.ok_or_else(|| {
                        StoreError::Inconsistent("a paused device without a group".into())
                    })?;
                    let notices = messaging::asking_notices(&tx, &ctx, &row, &[caller.device_id])?;
                    tx.commit()?;
                    return Ok(Ok((outcome, Vec::new(), notices)));
                }
                // The server never commits a membership change itself. In the
                // lobby the admin re-adds by its own authority and removes the
                // stale leaf by value, so the server proposes no Remove; it marks
                // the wedged device undeliverable and records that it asked, so an
                // admin that is offline now is prompted on its next connect. In a
                // DM or named group the re-adding peer cannot remove the other
                // user's stale leaf, so the server proposes its external Remove of
                // it there, to be committed with the Add (group-membership: Approved
                // devices return without a person; Re-add into a DM or named group).
                let notify = if lobby {
                    messaging::mark_undeliverable(&tx, &ctx, &caller.device_id)?;
                    inactivity::mark_returned(&tx, &caller.device_id, now)?;
                    Vec::new()
                } else {
                    messaging::propose_remove_in(&tx, &ctx, &group_id, &caller.device_id)?
                };
                let me = messaging::device_ref(&caller.device_id, &caller.username, &server_id);
                let admins = crate::membership::group::admin_usernames(&tx, &group_id, &server_id)?;
                let rejoin = inactivity::active_members(&tx, &group_id)?
                    .into_iter()
                    .filter(|(helper, helper_user)| {
                        messaging::can_readd(
                            helper,
                            helper_user,
                            &caller.device_id,
                            &caller.username,
                            &admins,
                            is_dm,
                        )
                    })
                    .map(|(helper, _)| (helper, messaging::rejoin_notice(&group_id, me.clone())))
                    .collect::<Vec<_>>();
                tx.commit()?;
                Ok(Ok((outcome, notify, rejoin)))
            })
            .await??;
        let (outcome, notify, rejoin) = decided;
        if outcome == pb::ReaddOutcome::Asked {
            self.state.readd_asks.record(&device_id, &limit_group, now);
        }
        // The core's error text (never content), so the owner can read the
        // cause in the server's journal.
        tracing::info!(
            device = %device,
            refused_welcome_seq = refused_seq,
            outcome = outcome.as_str_name(),
            reason = %reason,
            "a device asked to be added again"
        );
        messaging::notify(&self.state, notify, crate::push::PingClass::Nudge);
        self.state.federation_links.wake_all();
        for (helper, notice) in rejoin {
            self.state.hub.send_frame(&helper, notice);
        }
        Ok(Response::new(pb::RequestReaddResponse {
            outcome: outcome.into(),
        }))
    }

    async fn fetch_key_packages(
        &self,
        request: Request<pb::FetchKeyPackagesRequest>,
    ) -> Result<Response<pb::FetchKeyPackagesResponse>, Status> {
        let fetcher = caller(&request)?.device_id;
        let request = request.into_inner();
        let dm_group_id = request.group_id.clone();
        let user_id = request
            .user_id
            .ok_or_else(|| Status::invalid_argument("user_id is required"))?;
        if user_id.server_id != self.state.config.server_id {
            // server-federation (D13): a `@peer` user. The device only ever talks
            // to its own server (D4), so the home relays the fetch to the owning
            // peer over the link, pins the peer's vouched identity key (D5) so the
            // later Add's leaf verifies against it, and returns what comes back.
            let response = crate::federation::join::fetch_from_peer(
                &self.state,
                user_id.clone(),
                request.device_ids.clone(),
            )
            .await?;
            let username = user_id.username.clone();
            let server_id = user_id.server_id.clone();
            let identity_public_key = response.identity_public_key.clone();
            let class = AccountClass::from_wire(response.account_class);
            let vouched = self
                .state
                .store
                .call(move |conn| {
                    // The reply came over the link from the server that owns the
                    // user, so the vouch is accepted (D5).
                    crate::federation::identities::vouch(
                        conn,
                        &username,
                        &server_id,
                        &identity_public_key,
                        class,
                        SystemTime::now(),
                    )
                })
                .await?;
            if vouched == crate::federation::identities::Vouched::Conflict {
                return Err(Status::failed_precondition(
                    "the peer presented a different identity key or class for this user",
                ));
            }
            return Ok(Response::new(pb::FetchKeyPackagesResponse {
                identity_public_key: response.identity_public_key,
                devices: response.devices,
                account_class: class.to_wire(),
            }));
        }
        let mut wanted = Vec::with_capacity(request.device_ids.len());
        for id in &request.device_ids {
            let id = records::device_id_from(id)
                .ok_or_else(|| Status::invalid_argument("device ids are 16 bytes"))?;
            if !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        let response = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let Some(user) = records::account(&tx, &user_id.username)? else {
                    return Ok(Err(Status::not_found("unknown user")));
                };
                // key-directory: KeyPackage fetch, for a DM (change `dms`).
                let mut needs = Needs::Nothing;
                if !dm_group_id.is_empty() {
                    match group::row(&tx, &dm_group_id)? {
                        Some(group::GroupRow {
                            group_id,
                            kind:
                                group::GroupKind::Named { closed_at: None }
                                | group::GroupKind::Game {
                                    closed_at: None, ..
                                },
                            ..
                        }) => {
                            needs = Needs::Named;
                            let member: bool = tx.query_row(
                                "SELECT EXISTS (SELECT 1 FROM mls_members
                                                WHERE group_id = ?1 AND device_id = ?2)",
                                params![group_id, fetcher.as_slice()],
                                |row| row.get(0),
                            )?;
                            if !member {
                                return Ok(Err(Status::permission_denied(
                                    "only a member of this group fetches for it",
                                )));
                            }
                        }
                        Some(group::GroupRow {
                            group_id,
                            kind:
                                group::GroupKind::Dm {
                                    users,
                                    closed_at: None,
                                },
                            ..
                        }) => {
                            let member: bool = tx.query_row(
                                "SELECT EXISTS (SELECT 1 FROM mls_members
                                                WHERE group_id = ?1 AND device_id = ?2)",
                                params![group_id, fetcher.as_slice()],
                                |row| row.get(0),
                            )?;
                            needs = Needs::Dm;
                            if !member || (users.0 != user.username && users.1 != user.username) {
                                return Ok(Err(Status::permission_denied(
                                    "only a member of this DM fetches for its two users",
                                )));
                            }
                        }
                        // channels: Channels reach only version 5 apps.
                        Some(group::GroupRow {
                            group_id,
                            kind: group::GroupKind::Channels,
                            ..
                        }) => {
                            needs = Needs::Channels;
                            let member: bool = tx.query_row(
                                "SELECT EXISTS (SELECT 1 FROM mls_members
                                                WHERE group_id = ?1 AND device_id = ?2)",
                                params![group_id, fetcher.as_slice()],
                                |row| row.get(0),
                            )?;
                            if !member {
                                return Ok(Err(Status::permission_denied(
                                    "only a member of the channels group fetches for it",
                                )));
                            }
                        }
                        Some(_) => {
                            return Ok(Err(Status::permission_denied(
                                "group_id does not name an open DM or named group",
                            )));
                        }
                        None => return Ok(Err(Status::not_found("unknown group"))),
                    }
                }
                let Some(claimed) = claim_key_packages(&tx, &user.username, &wanted, needs)? else {
                    return Ok(Err(Status::not_found(
                        "a listed device is not a non-revoked device of this user",
                    )));
                };
                tx.commit()?;
                Ok(Ok((
                    pb::FetchKeyPackagesResponse {
                        identity_public_key: claimed.identity_public_key,
                        devices: claimed.devices,
                        account_class: claimed.class.to_wire(),
                    },
                    claimed.low,
                )))
            })
            .await??;
        let (response, low) = response;
        // key-directory: Replenishment signal; the messaging service tells
        // the device if it is connected.
        for count in low {
            let _ = self.state.key_packages_low.send(count);
        }
        Ok(Response::new(response))
    }

    /// key-directory: Identity key lookup. All or nothing: one unknown user,
    /// or one without a non-revoked device, fails the call with `NOT_FOUND`.
    async fn get_identity_keys(
        &self,
        request: Request<pb::GetIdentityKeysRequest>,
    ) -> Result<Response<pb::GetIdentityKeysResponse>, Status> {
        caller(&request)?;
        let mut wanted: Vec<pb::UserId> = Vec::new();
        for user_id in request.into_inner().user_ids {
            if !wanted.contains(&user_id) {
                wanted.push(user_id);
            }
        }
        let server_id = self.state.config.server_id.clone();
        // Pass 1 (sync, in the store): serve every own user and every @peer user
        // whose identity is already pinned. Collect the @peer users this server has
        // not pinned yet; those are fetched over the link in pass 2.
        let (mut keys, to_relay) = self
            .state
            .store
            .call(move |conn| {
                let mut keys = Vec::with_capacity(wanted.len());
                let mut to_relay: Vec<pb::UserId> = Vec::new();
                for user_id in wanted {
                    if user_id.server_id == server_id {
                        // key-directory: Identity key lookup serves the service
                        // account like a user, with its class.
                        let Some(account) = records::account(conn, &user_id.username)? else {
                            return Ok(Err(Status::not_found("unknown user")));
                        };
                        if records::active_devices(conn, &account.username)?.is_empty() {
                            return Ok(Err(Status::not_found(
                                "a listed user has no non-revoked device",
                            )));
                        }
                        keys.push(pb::UserIdentityKey {
                            user_id: Some(user_id),
                            identity_public_key: account.identity_public_key,
                            account_class: account.class.to_wire(),
                        });
                    } else {
                        // server-federation: Cross-server identity vouching with TOFU —
                        // a server serves its own clients the pinned identity of a @peer
                        // user (D5). A pinned one is served straight away; an unpinned
                        // one is fetched from the owning peer below.
                        match crate::federation::identities::identity_with_class(
                            conn,
                            &user_id.username,
                            &user_id.server_id,
                        )? {
                            Some((identity_public_key, class)) => keys.push(pb::UserIdentityKey {
                                user_id: Some(user_id),
                                identity_public_key,
                                account_class: class.to_wire(),
                            }),
                            None => to_relay.push(user_id),
                        }
                    }
                }
                Ok(Ok((keys, to_relay)))
            })
            .await??;
        // Pass 2 (async): pull each unpinned @peer identity from the owning peer
        // over the link, TOFU-vouch it, and serve it — symmetric to how the home
        // learns a @peer user it Adds, so a joining @peer member can resolve the
        // home-side members just as the home resolves the member (A). No link or an
        // unknown user maps to NOT_FOUND, exactly like a local miss.
        for user_id in to_relay {
            let (identity_public_key, class) =
                crate::federation::identities::fetch_from_peer(&self.state, user_id.clone())
                    .await?;
            let username = user_id.username.clone();
            let peer_server_id = user_id.server_id.clone();
            let pinned = identity_public_key.clone();
            let vouched = self
                .state
                .store
                .call(move |conn| {
                    crate::federation::identities::vouch(
                        conn,
                        &username,
                        &peer_server_id,
                        &pinned,
                        class,
                        SystemTime::now(),
                    )
                })
                .await?;
            if vouched == crate::federation::identities::Vouched::Conflict {
                return Err(Status::failed_precondition(
                    "the peer presented a different identity key or class for this user",
                ));
            }
            keys.push(pb::UserIdentityKey {
                user_id: Some(user_id),
                identity_public_key,
                account_class: class.to_wire(),
            });
        }
        Ok(Response::new(pb::GetIdentityKeysResponse { keys }))
    }

    // invite-verified-identity: Attestations are stored and served
    // self-verifying. Returns the stored attestation per listed user that has
    // one; users without one are left out. The server does not verify or vouch
    // for them — each client checks the admin signature itself.
    async fn get_attestations(
        &self,
        request: Request<pb::GetAttestationsRequest>,
    ) -> Result<Response<pb::GetAttestationsResponse>, Status> {
        caller(&request)?;
        let server_id = self.state.config.server_id.clone();
        let mut usernames: Vec<String> = Vec::new();
        for user_id in request.into_inner().user_ids {
            // Users of another server never have an attestation here; skip them
            // rather than failing a batch for one foreign id.
            if user_id.server_id == server_id && !usernames.contains(&user_id.username) {
                usernames.push(user_id.username);
            }
        }
        let rows = self
            .state
            .store
            .call(move |conn| crate::store::verified_identity::attestations_for(conn, &usernames))
            .await?;
        let attestations = rows
            .iter()
            .map(|row| crate::verified_identity::to_pb(row, &server_id))
            .collect();
        Ok(Response::new(pb::GetAttestationsResponse { attestations }))
    }

    // invite-verified-identity: Challenge invite binds a shared-secret answer to
    // the joiner's key. A non-admin caller reads only its own agreed question;
    // the admin reads any user's question and the uploaded proof (to verify it
    // against the answer it holds). The server never stores the answer.
    async fn get_invite_challenge(
        &self,
        request: Request<pb::GetInviteChallengeRequest>,
    ) -> Result<Response<pb::GetInviteChallengeResponse>, Status> {
        let caller = caller(&request)?.clone();
        let server_id = self.state.config.server_id.clone();
        let user_id = request
            .into_inner()
            .user_id
            .ok_or_else(|| Status::invalid_argument("user_id is required"))?;
        if user_id.server_id != server_id {
            return Err(Status::not_found("unknown user"));
        }
        let is_admin = caller.is_admin;
        if !is_admin && caller.username != user_id.username {
            return Err(Status::permission_denied(
                "only the admin may read another user's challenge",
            ));
        }
        let username = user_id.username;
        let (question, proof) = self
            .state
            .store
            .call(move |conn| {
                let question =
                    crate::store::verified_identity::challenge_question(conn, &username)?;
                let proof = if is_admin {
                    crate::store::verified_identity::challenge_proof(conn, &username)?
                } else {
                    None
                };
                Ok((question, proof))
            })
            .await?;
        Ok(Response::new(pb::GetInviteChallengeResponse {
            has_question: question.is_some(),
            question: question.unwrap_or_default(),
            proof: proof.unwrap_or_default(),
        }))
    }

    // invite-verified-identity: Challenge invite binds a shared-secret answer to
    // the joiner's key. The caller uploads the key-bound proof for its own user;
    // the server stores only the proof, never the answer.
    async fn put_challenge_proof(
        &self,
        request: Request<pb::PutChallengeProofRequest>,
    ) -> Result<Response<pb::PutChallengeProofResponse>, Status> {
        let caller = caller(&request)?.clone();
        let proof = request.into_inner().proof;
        if proof.len() != CHALLENGE_PROOF_LEN {
            return Err(Status::invalid_argument(format!(
                "the proof must be {CHALLENGE_PROOF_LEN} bytes"
            )));
        }
        let username = caller.username.clone();
        let stored = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let stored =
                    crate::store::verified_identity::set_challenge_proof(&tx, &username, &proof)?;
                tx.commit()?;
                Ok(stored)
            })
            .await?;
        if !stored {
            return Err(Status::failed_precondition(
                "this user has no challenge to answer",
            ));
        }
        Ok(Response::new(pb::PutChallengeProofResponse {}))
    }

    // self-rejoin: Fresh group state for a returning device. Refused for the same
    // reasons as the external commit it is for.
    async fn get_rejoin_info(
        &self,
        request: Request<pb::GetRejoinInfoRequest>,
    ) -> Result<Response<pb::GetRejoinInfoResponse>, Status> {
        let caller = caller(&request)?.clone();
        let group_id = request.into_inner().group_id;
        let now = self.state.clock.now();
        let server_id = self.state.config.server_id.clone();
        let limits = self.state.config.limits;
        let referee = self.state.config.game.referee.clone();
        let hub = self.state.hub.clone();
        let state = self
            .state
            .store
            .call(move |conn| {
                let ctx = CommitContext {
                    server_id: &server_id,
                    referee: referee.as_deref(),
                    now,
                    limits,
                    hub: &hub,
                };
                match group::GroupState::load(conn, &group_id)? {
                    Some(group) => group.rejoin_state(conn, &ctx, &caller),
                    // An unknown group reads as one the caller may not return to.
                    None => Ok(Err(RejoinStateError::NotAllowed)),
                }
            })
            .await?
            .map_err(|refused| match refused {
                RejoinStateError::NotAllowed => Status::permission_denied(refused.to_string()),
                RejoinStateError::NoState => Status::failed_precondition(refused.to_string()),
            })?;
        Ok(Response::new(pb::GetRejoinInfoResponse {
            group_info: state.group_info,
            ratchet_tree: state.ratchet_tree,
            epoch: state.epoch,
        }))
    }

    async fn present_member_ref(
        &self,
        request: Request<pb::PresentMemberRefRequest>,
    ) -> Result<Response<pb::PresentMemberRefResponse>, Status> {
        let caller = caller(&request)?.clone();
        let proof = request
            .into_inner()
            .proof
            .ok_or_else(|| Status::invalid_argument("a member_ref proof is required"))?;
        if proof.group_id.is_empty() {
            return Err(Status::invalid_argument("the group id is required"));
        }
        let now = self.state.clock.now();
        let admin = self.state.config.admin_username.clone();
        self.state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let device = records::device(&tx, &caller.device_id)?
                    .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
                // group-roster: Roster of record. A device presents its ref only
                // after it has been added to the group's tree (the add precedes
                // the presentation; design D8).
                if !readd::is_member(&tx, &caller.device_id, &proof.group_id)? {
                    return Ok(Err(Status::failed_precondition(
                        "the device is not a member of this group",
                    )));
                }
                // group-roster: Pseudonymous member reference. The ref is bound to
                // the device's own auth key, checked against its pinned certificate
                // (design D2a, Option A).
                if protocol::group_roster::verify_member_ref_proof(
                    &device.auth_public_key,
                    &proof.member_ref,
                    &proof.group_id,
                    &proof.signature,
                )
                .is_err()
                {
                    return Ok(Err(Status::invalid_argument(
                        "the member_ref proof does not verify",
                    )));
                }
                let role = if device.username == admin {
                    roster::ROLE_ADMIN
                } else {
                    roster::ROLE_MEMBER
                };
                roster::present(
                    &tx,
                    &proof.group_id,
                    &caller.device_id,
                    &proof.member_ref,
                    role,
                    now,
                )?;
                tx.commit()?;
                Ok(Ok(()))
            })
            .await??;
        Ok(Response::new(pb::PresentMemberRefResponse {}))
    }
}
