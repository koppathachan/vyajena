//! invite-proof on the server (change `invite-proof`): keeps the claim a user
//! registered with, checks the proof a commit carries, and offers a newcomer to
//! one connected lobby device at a time.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use protocol::device_identity::{DeviceCredential, DeviceId};
use protocol::invite_proof::{
    INVITER_LIST_EXTENSION_TYPE, InviteProof, InvitedDevice, InviterList, LobbyState, check_proof,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::group::{GroupKind, GroupState};
use super::joins;
use crate::pb;
use crate::runtime::State;
use crate::store::StoreError;

/// The two records a user registered with, as the wire carries them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Records {
    /// The signed authorization of the invite.
    pub authorization: Vec<u8>,
    /// The signed claim of the joining device.
    pub claim: Vec<u8>,
}

/// Stores the claim `username` registered with and its invite's authorization
/// in place of any earlier ones (invite-proof: The joining device proves it
/// holds the invite). Without both there is no proof, and none is kept.
pub fn keep(
    tx: &Transaction<'_>,
    username: &str,
    invite_code: &str,
    claim: &[u8],
) -> Result<(), StoreError> {
    let authorization: Option<Vec<u8>> = tx
        .query_row(
            "SELECT authorization FROM invites WHERE code = ?1",
            params![invite_code],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let records = authorization.filter(|_| !claim.is_empty());
    let claim = records.is_some().then_some(claim);
    tx.execute(
        "UPDATE users SET invite_authorization = ?2, invite_claim = ?3 WHERE username = ?1",
        params![username, records, claim],
    )?;
    Ok(())
}

/// The records `username` registered with, if it brought a claim.
pub fn records_of(conn: &Connection, username: &str) -> Result<Option<Records>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT invite_authorization, invite_claim FROM users
             WHERE username = ?1 AND invite_authorization IS NOT NULL
               AND invite_claim IS NOT NULL",
            params![username],
            |row| {
                Ok(Records {
                    authorization: row.get(0)?,
                    claim: row.get(1)?,
                })
            },
        )
        .optional()?)
}

impl GroupState {
    /// The group's inviter list, or `None` if it carries none.
    pub fn inviters(&self) -> Result<Option<InviterList>, StoreError> {
        self.public_group()
            .group_context()
            .extensions()
            .unknown(INVITER_LIST_EXTENSION_TYPE)
            .map(|list| {
                InviterList::parse(&list.0)
                    .map_err(|e| StoreError::Inconsistent(format!("the stored inviter list: {e}")))
            })
            .transpose()
    }

    /// The newcomer whom the proof in a lobby commit's `authenticated_data` lets
    /// in (invite-proof: Every device checks the proof itself), checked against
    /// the epoch the commit builds on. `None` without a valid proof: the commit
    /// then stands or falls by the rest of the authority rule.
    pub(super) fn invited(
        &self,
        server_id: &str,
        authenticated_data: &[u8],
        newcomer: Option<&DeviceCredential>,
    ) -> Result<Option<InvitedDevice>, StoreError> {
        let (GroupKind::System, Some(newcomer)) = (self.kind(), newcomer) else {
            return Ok(None);
        };
        let Ok(proof) = InviteProof::parse(authenticated_data) else {
            return Ok(None);
        };
        let admins = self
            .admin_set()
            .and_then(|set| protocol::group_membership::parse_admin_set(&set).ok())
            .unwrap_or_default();
        let inviters = self.inviters()?;
        let members: Vec<DeviceCredential> = self
            .public_group()
            .members()
            .filter_map(|member| self.public_group().leaf(member.index))
            .filter_map(super::group::leaf_credential)
            .collect();
        let paused: Vec<DeviceCredential> = self
            .paused_set()?
            .devices()
            .map(|entry| entry.credential.clone())
            .collect();
        let lobby = LobbyState {
            server_id,
            group_id: self.group_id(),
            admins: &admins,
            inviters: inviters.as_ref(),
            members: &members,
            paused: &paused,
        };
        Ok(check_proof(&lobby, &proof, newcomer)
            .inspect_err(|error| tracing::debug!(%error, "a commit carries no valid invite proof"))
            .ok())
    }
}

/// The devices whose user brought a claim and whom any lobby device may add:
/// waiting for their first add in a lobby that carries an inviter list.
pub fn offerable(conn: &Connection) -> Result<Vec<DeviceId>, StoreError> {
    let waiting = joins::waiting(conn)?;
    if waiting.is_empty() || !any_member_may_add(conn)? {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (device, username) in waiting {
        if records_of(conn, &username)?.is_some() {
            out.push(device);
        }
    }
    Ok(out)
}

/// Whether `device` is one of [`offerable`].
pub fn is_offerable(conn: &Connection, device: &DeviceId) -> Result<bool, StoreError> {
    let Some(username) = joins::is_waiting(conn, device)? else {
        return Ok(false);
    };
    Ok(records_of(conn, &username)?.is_some() && any_member_may_add(conn)?)
}

fn any_member_may_add(conn: &Connection) -> Result<bool, StoreError> {
    match GroupState::load_main(conn)? {
        Some(lobby) => Ok(lobby.inviters()?.is_some()),
        None => Ok(false),
    }
}

/// What is left to offer for one newcomer: the notice, and the lobby devices to
/// ask in order, a lobby admin's first.
struct Offer {
    notice: pb::ServerFrame,
    helpers: Vec<DeviceId>,
}

fn offer(
    conn: &Connection,
    device: &DeviceId,
    server_id: &str,
) -> Result<Option<Offer>, StoreError> {
    let Some(username) = joins::is_waiting(conn, device)? else {
        return Ok(None);
    };
    let Some(lobby) = GroupState::load_main(conn)? else {
        return Ok(None);
    };
    if lobby.inviters()?.is_none() || records_of(conn, &username)?.is_none() {
        return Ok(None);
    }
    let admins = super::group::admin_usernames(conn, lobby.group_id(), server_id)?;
    let (mut helpers, others): (Vec<_>, Vec<_>) =
        super::inactivity::active_members(conn, lobby.group_id())?
            .into_iter()
            .partition(|(_, username)| admins.contains(username));
    helpers.extend(others);
    Ok(Some(Offer {
        notice: joins::lobby_notice(conn, lobby.group_id(), device, &username, server_id)?,
        helpers: helpers.into_iter().map(|(helper, _)| helper).collect(),
    }))
}

/// The newcomers being offered right now, so that each has one round at a time.
/// `true` asks a running round to look again before it ends.
#[derive(Debug, Default)]
pub struct Offers(Mutex<HashMap<DeviceId, bool>>);

impl Offers {
    /// Whether the caller must run the round for `device`.
    fn claim(&self, device: DeviceId) -> bool {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match running.entry(device) {
            Entry::Occupied(mut again) => {
                again.insert(true);
                false
            }
            Entry::Vacant(free) => {
                free.insert(false);
                true
            }
        }
    }

    /// Ends the round for `device`, unless somebody asked it to look again.
    fn finish(&self, device: &DeviceId) -> bool {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match running.get_mut(device) {
            Some(again) if *again => {
                *again = false;
                false
            }
            _ => {
                running.remove(device);
                true
            }
        }
    }
}

/// Offers `device` to one connected lobby device after the other, a lobby
/// admin's first, `offer_interval` apart, until it is in or all were asked
/// (invite-proof: Any member's device lets in an invited person). `told` is a
/// helper that has just had the notice.
pub fn start_offer(state: &State, device: DeviceId, told: Option<DeviceId>) {
    if !state.offers.claim(device) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let mut asked: HashSet<DeviceId> = told.into_iter().collect();
        let mut wait = !asked.is_empty();
        let mut stopping = state.hub.stopping();
        loop {
            if wait {
                tokio::select! {
                    () = tokio::time::sleep(state.config.limits.offer_interval) => {}
                    _ = stopping.wait_for(|stop| *stop) => return,
                }
            }
            wait = match offer_next(&state, &device, &mut asked).await {
                Ok(sent) => sent,
                Err(error) => {
                    tracing::warn!(%error, "offering a newcomer failed");
                    false
                }
            };
            if !wait && state.offers.finish(&device) {
                return;
            }
        }
    });
}

/// Sends the notice to the next connected helper; false if there is none.
async fn offer_next(
    state: &State,
    device: &DeviceId,
    asked: &mut HashSet<DeviceId>,
) -> Result<bool, StoreError> {
    let server_id = state.config.server_id.clone();
    let newcomer = *device;
    let Some(offer) = state
        .store
        .call(move |conn| offer(conn, &newcomer, &server_id))
        .await?
    else {
        return Ok(false);
    };
    for helper in offer.helpers {
        if !asked.contains(&helper) && state.hub.send_frame(&helper, offer.notice.clone()) {
            asked.insert(helper);
            return Ok(true);
        }
    }
    Ok(false)
}
