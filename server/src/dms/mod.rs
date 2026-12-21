//! Dms service: opening a DM, a 2-user MLS group next to the main group, and
//! closing DMs when a user is removed (direct-messages, change `dms`).
//!
//! Any member opens a DM with any other member; the admin has no extra power
//! here (owner, 2026-11-17). The server learns the pair, never the text.

use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use protocol::service_accounts::{ServiceRefusedRpc, refusal_message};
use rusqlite::{Connection, Transaction, params};
use tonic::{Request, Response, Status};

use crate::auth::{Caller, caller};
use crate::membership::group::{self, GroupState};
use crate::membership::{CreateGroupError, external_sender, joins};
use crate::pb;
use crate::pb::dms_server::{Dms, DmsServer};
use crate::runtime::State;
use crate::runtime::clock::{to_timestamp, unix_millis};
use crate::store::{StoreError, records};

/// The gRPC service.
pub fn service(state: &State) -> DmsServer<DmsService> {
    DmsServer::new(DmsService {
        state: state.clone(),
    })
}

/// Implements `vyajena.v1.Dms`.
pub struct DmsService {
    state: State,
}

/// Whether `device` is DM-capable: its last-resort KeyPackage lists the DM
/// extension (direct-messages: Old apps never join a DM).
pub fn is_dm_capable(conn: &Connection, device: &DeviceId) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM key_packages
                        WHERE device_id = ?1 AND last_resort = 1 AND dm_capable = 1)",
        params![device.as_slice()],
        |row| row.get(0),
    )?)
}

/// What `CreateDm` decided.
enum Created {
    New(Vec<(DeviceId, pb::ServerFrame)>),
    Existing(Vec<u8>),
}

fn create(
    tx: &Transaction<'_>,
    caller: &Caller,
    server_id: &str,
    server: &openmls::prelude::ExternalSender,
    request: &pb::CreateDmRequest,
    now: SystemTime,
) -> Result<Result<Created, Status>, StoreError> {
    let Some(peer) = request.peer.as_ref() else {
        return Ok(Err(Status::invalid_argument("peer is required")));
    };
    // direct-messages: No DM with a service account, whether it is this
    // server's or a peer's vouched referee.
    let refused = || Status::failed_precondition(refusal_message(ServiceRefusedRpc::CreateDm));
    if peer.server_id != server_id {
        let class = crate::federation::identities::identity_with_class(
            tx,
            &peer.username,
            &peer.server_id,
        )?
        .map(|(_, class)| class);
        if class.is_some_and(|class| class.is_service()) {
            return Ok(Err(refused()));
        }
        return Ok(Err(Status::not_found("unknown user")));
    }
    if records::is_service_username(tx, &peer.username)? {
        return Ok(Err(refused()));
    }
    if peer.username == caller.username {
        return Ok(Err(Status::invalid_argument("a DM needs another user")));
    }
    let known = records::user(tx, &peer.username)?.is_some_and(|user| !user.removed)
        && !records::active_devices(tx, &peer.username)?.is_empty();
    if !known {
        return Ok(Err(Status::not_found("unknown user")));
    }
    let in_main = match group::main_row(tx)? {
        Some(main) => crate::membership::inactivity::active_members(tx, &main.group_id)?
            .iter()
            .any(|(id, _)| *id == caller.device_id),
        None => false,
    };
    if !in_main {
        return Ok(Err(Status::failed_precondition(
            "only an active member of the main group opens a DM",
        )));
    }
    if !is_dm_capable(tx, &caller.device_id)? {
        return Ok(Err(Status::failed_precondition(
            "this device has no KeyPackage that lists the DM extension",
        )));
    }
    if let Some(open) = group::open_dm_between(tx, &caller.username, &peer.username)? {
        return Ok(Ok(Created::Existing(open.group_id)));
    }
    match GroupState::create_dm(tx, caller, &peer.username, server_id, server, request, now) {
        Ok(_) => {}
        Err(CreateGroupError::Store(error)) => return Err(error),
        Err(error) => return Ok(Err(Status::from(error))),
    }
    let row = group::row(tx, &request.group_id)?
        .ok_or_else(|| StoreError::Inconsistent("a new DM without its row".into()))?;
    // group-roster: Pseudonymous member reference (change `roster-of-record`).
    // The caller may carry its own ref for this DM; record it in the roster of
    // record at open time (design D7). Transitional: without a proof the DM still
    // opens, addressed by `peer`.
    if let Some(proof) = request.member_ref_proof.as_ref() {
        let device = records::device(tx, caller.device_id.as_slice())?
            .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
        if protocol::group_roster::verify_member_ref_proof(
            &device.auth_public_key,
            &proof.member_ref,
            &request.group_id,
            &proof.signature,
        )
        .is_err()
        {
            return Ok(Err(Status::invalid_argument(
                "the member_ref proof does not verify",
            )));
        }
        crate::membership::roster::present(
            tx,
            &request.group_id,
            &caller.device_id,
            &proof.member_ref,
            crate::membership::roster::ROLE_MEMBER,
            now,
        )?;
        // The ref goes in the slot of the caller's side of the pair (member_ref_a
        // is dm_user_a's, the lower username).
        let is_a = matches!(&row.kind,
            group::GroupKind::Dm { users, .. } if users.0 == caller.username);
        if is_a {
            tx.execute(
                "UPDATE mls_groups SET member_ref_a = ?2 WHERE group_id = ?1",
                params![request.group_id, proof.member_ref],
            )?;
        } else {
            tx.execute(
                "UPDATE mls_groups SET member_ref_b = ?2 WHERE group_id = ?1",
                params![request.group_id, proof.member_ref],
            )?;
        }
    }
    // direct-messages: DM members kept complete. The new DM needs the peer's
    // devices and the caller's other devices at once.
    Ok(Ok(Created::New(joins::dm_notices(tx, &row, server_id)?)))
}

#[tonic::async_trait]
impl Dms for DmsService {
    async fn create_dm(
        &self,
        request: Request<pb::CreateDmRequest>,
    ) -> Result<Response<pb::CreateDmResponse>, Status> {
        let caller = caller(&request)?.clone();
        let request = request.into_inner();
        // direct-messages: No DM with a service account: not by it, and not with
        // the referee this server offers.
        let names_referee = request.peer.as_ref().is_some_and(|peer| {
            self.state.config.game.referee_parts()
                == Some((peer.username.as_str(), peer.server_id.as_str()))
        });
        if caller.is_service || names_referee {
            return Err(Status::failed_precondition(refusal_message(
                ServiceRefusedRpc::CreateDm,
            )));
        }
        let server_id = self.state.config.server_id.clone();
        let server = external_sender(&server_id, &self.state.keys);
        let now = self.state.clock.now();
        let group_id = request.group_id.clone();
        let created = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let created = create(&tx, &caller, &server_id, &server, &request, now)?;
                if matches!(created, Ok(Created::New(_))) {
                    tx.commit()?;
                }
                Ok(created)
            })
            .await??;
        match created {
            Created::New(notices) => {
                tracing::info!("opened a DM");
                for (helper, notice) in notices {
                    self.state.hub.send_frame(&helper, notice);
                }
                Ok(Response::new(pb::CreateDmResponse {
                    created: true,
                    group_id,
                }))
            }
            Created::Existing(group_id) => Ok(Response::new(pb::CreateDmResponse {
                created: false,
                group_id,
            })),
        }
    }

    async fn remove_closed_dm(
        &self,
        request: Request<pb::RemoveClosedDmRequest>,
    ) -> Result<Response<pb::RemoveClosedDmResponse>, Status> {
        let caller = caller(&request)?.clone();
        let group_id = request.into_inner().group_id;
        let allowed = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                if !is_removable_by(&tx, &group_id, &caller.username)? {
                    return Ok(false);
                }
                tx.execute(
                    "INSERT INTO removed_conversations (username, group_id) VALUES (?1, ?2)
                     ON CONFLICT DO NOTHING",
                    params![caller.username, group_id],
                )?;
                tx.commit()?;
                Ok(true)
            })
            .await?;
        if !allowed {
            return Err(Status::permission_denied(
                "not a closed DM of yours or a closed group",
            ));
        }
        tracing::info!("a closed conversation was removed by a user");
        Ok(Response::new(pb::RemoveClosedDmResponse {}))
    }
}

/// Whether `username` may put `group_id` in their removed set: a closed DM they
/// belonged to, or any closed named group (its members are dropped on close, and
/// the id only enters the caller's own set).
fn is_removable_by(conn: &Connection, group_id: &[u8], username: &str) -> Result<bool, StoreError> {
    Ok(
        group::row(conn, group_id)?.is_some_and(|row| match &row.kind {
            group::GroupKind::Dm {
                users,
                closed_at: Some(_),
            } => users.0 == username || users.1 == username,
            group::GroupKind::Named { closed_at: Some(_) } => true,
            _ => false,
        }),
    )
}

/// message-deletion: Removed-conversation sync. The `ConversationRemoved`
/// frames of `username`'s private set, sent on every connect.
pub(crate) fn removed_frames(
    conn: &Connection,
    username: &str,
) -> Result<Vec<pb::ServerFrame>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT group_id FROM removed_conversations WHERE username = ?1 ORDER BY group_id",
    )?;
    let rows = stmt.query_map(params![username], |row| row.get::<_, Vec<u8>>(0))?;
    let mut frames = Vec::new();
    for group_id in rows {
        frames.push(pb::ServerFrame {
            frame: Some(pb::server_frame::Frame::ConversationRemoved(
                pb::ConversationRemoved {
                    group_id: group_id?,
                },
            )),
        });
    }
    Ok(frames)
}

/// direct-messages: DM closed on user removal. Closes every open DM of
/// `username`: records `closed_at`, drops its queued entries, public state
/// and members, and owes a `DmClosed` to each device of the other user that
/// was a member. Returns those devices.
pub fn close_dms_of(
    tx: &Transaction<'_>,
    username: &str,
    now: SystemTime,
) -> Result<Vec<DeviceId>, StoreError> {
    let mut owed = Vec::new();
    for dm in group::open_dms(tx)? {
        let group::GroupKind::Dm { users, .. } = &dm.kind else {
            continue;
        };
        if users.0 != username && users.1 != username {
            continue;
        }
        let members = GroupState::members(tx, &dm.group_id)?;
        for member in members.iter().filter(|m| m.username != username) {
            tx.execute(
                "INSERT INTO dm_closed_notices (device_id, group_id) VALUES (?1, ?2)
                 ON CONFLICT DO NOTHING",
                params![member.device_id.as_slice(), dm.group_id],
            )?;
            owed.push(member.device_id);
        }
        drop_group_state(tx, &dm.group_id, now)?;
        tracing::info!("closed a DM: one of its users was removed");
    }
    Ok(owed)
}

/// Closes a group for good: drops its queued entries, public state, members
/// and pending server Removes, and records `closed_at`. Shared by a closed DM
/// and a closed named group.
pub(crate) fn drop_group_state(
    tx: &Transaction<'_>,
    group_id: &[u8],
    now: SystemTime,
) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM deliveries WHERE server_seq IN
             (SELECT server_seq FROM envelopes WHERE group_id = ?1)",
        params![group_id],
    )?;
    tx.execute(
        "DELETE FROM envelopes WHERE group_id = ?1",
        params![group_id],
    )?;
    for table in ["mls_public_state", "mls_members", "pi_removes", "gaps"] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE group_id = ?1"),
            params![group_id],
        )?;
    }
    tx.execute(
        "UPDATE mls_groups SET closed_at = ?2 WHERE group_id = ?1",
        params![group_id, unix_millis(now)],
    )?;
    Ok(())
}

/// The close notices (`DmClosed` for a DM, `GroupClosed` for a named group)
/// `device` still has to acknowledge.
pub(crate) fn closed_notices(
    conn: &Connection,
    device: &DeviceId,
) -> Result<Vec<pb::ServerFrame>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT n.group_id, g.closed_at, g.kind FROM dm_closed_notices n
         JOIN mls_groups g ON g.group_id = n.group_id
         WHERE n.device_id = ?1 ORDER BY g.closed_at, n.group_id",
    )?;
    let rows = stmt.query_map(params![device.as_slice()], |row| {
        Ok((
            row.get::<_, Vec<u8>>(0)?,
            row.get::<_, Option<i64>>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut frames = Vec::new();
    for row in rows {
        let (group_id, closed_at, kind) = row?;
        let closed_at = closed_at.map(crate::runtime::clock::from_unix_millis);
        frames.push(if kind == "named" {
            named_closed_frame(group_id, closed_at)
        } else {
            closed_frame(group_id, closed_at)
        });
    }
    Ok(frames)
}

/// One `DmClosed` frame.
pub(crate) fn closed_frame(group_id: Vec<u8>, closed_at: Option<SystemTime>) -> pb::ServerFrame {
    pb::ServerFrame {
        frame: Some(pb::server_frame::Frame::DmClosed(pb::DmClosed {
            group_id,
            closed_at: closed_at.map(to_timestamp),
        })),
    }
}

/// One `GroupClosed` frame (multi-group: Closing a named group).
pub(crate) fn named_closed_frame(
    group_id: Vec<u8>,
    closed_at: Option<SystemTime>,
) -> pb::ServerFrame {
    pb::ServerFrame {
        frame: Some(pb::server_frame::Frame::GroupClosed(pb::GroupClosed {
            group_id,
            closed_at: closed_at.map(to_timestamp),
        })),
    }
}

/// The close notices each of `devices` is owed now, to send to the
/// connected ones at once.
pub fn open_notices(
    conn: &Connection,
    devices: &[DeviceId],
) -> Result<Vec<(DeviceId, pb::ServerFrame)>, StoreError> {
    let mut out = Vec::new();
    for device in devices {
        for frame in closed_notices(conn, device)? {
            out.push((*device, frame));
        }
    }
    out.dedup();
    Ok(out)
}

/// `device` acknowledged the `DmClosed` of `group_id`.
pub(crate) fn ack_closed(
    conn: &Connection,
    device: &DeviceId,
    group_id: &[u8],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM dm_closed_notices WHERE device_id = ?1 AND group_id = ?2",
        params![device.as_slice(), group_id],
    )?;
    Ok(())
}
