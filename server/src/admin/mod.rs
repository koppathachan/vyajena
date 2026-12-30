//! Admin service: invites, the group and user removal (server-core tasks
//! 6.1, 6.2). Every RPC is for admin devices only; any other device gets
//! `PERMISSION_DENIED` (device-identity: Invites). The bootstrap invite
//! (device-identity: Bootstrap admin) uses [`invites`] at first start.

pub mod invites;
mod quiet;

use tonic::{Request, Response, Status};

use protocol::device_identity::DeviceId;
use protocol::invite_proof::SignedAuthorization;
use protocol::invite_verified_identity::{MAX_CHALLENGE_QUESTION_BYTES, verify_attestation};
use protocol::service_accounts::{ServiceRefusedRpc, refusal_message};

use crate::auth::{self, Caller, caller};
use crate::membership::{self, GroupState, inactivity};
use crate::pb;
use crate::pb::admin_server::{Admin, AdminServer};
use crate::runtime::State;
use crate::runtime::clock::{from_unix_millis, to_timestamp, unix_millis};
use crate::runtime::config::user_id_part_problem;
use crate::store::records;
use crate::verified_identity;

/// The gRPC service.
pub fn service(state: &State) -> AdminServer<AdminService> {
    AdminServer::new(AdminService {
        state: state.clone(),
    })
}

/// Implements `vyajena.v1.Admin`.
pub struct AdminService {
    state: State,
}

/// The authenticated caller, unless it is the service account's device: every
/// `Admin` RPC refuses it with `FAILED_PRECONDITION` (service-accounts: Server
/// refuses service accounts outside game play).
fn not_service<T>(request: &Request<T>) -> Result<&Caller, Status> {
    let caller = caller(request)?;
    if caller.is_service {
        return Err(Status::failed_precondition(refusal_message(
            ServiceRefusedRpc::Admin,
        )));
    }
    Ok(caller)
}

/// The authenticated caller, if it is a device of the owner-admin (admin-roles:
/// Model A, the owner-admin is the root of promotion).
fn owner<T>(request: &Request<T>) -> Result<Caller, Status> {
    let caller = not_service(request)?;
    if !caller.is_admin {
        return Err(Status::permission_denied(
            "only the owner-admin's devices may do this",
        ));
    }
    Ok(caller.clone())
}

/// The authenticated caller, if it is a device of a server-admin (admin-roles:
/// Two admin tiers by scope).
fn server_admin<T>(request: &Request<T>) -> Result<Caller, Status> {
    let caller = not_service(request)?;
    if !caller.is_server_admin {
        return Err(Status::permission_denied(
            "only a server-admin's devices may do this",
        ));
    }
    Ok(caller.clone())
}

impl AdminService {
    /// The username of `user_id`, a user of this server.
    fn local_username(&self, user_id: Option<pb::UserId>) -> Result<String, Status> {
        let user_id = user_id.ok_or_else(|| Status::invalid_argument("user_id is required"))?;
        if user_id.server_id != self.state.config.server_id {
            return Err(Status::not_found("unknown user"));
        }
        Ok(user_id.username)
    }

    /// The username and id of `device`, which names a device of this server.
    fn local_device(&self, device: Option<pb::DeviceRef>) -> Result<(String, DeviceId), Status> {
        let device = device.ok_or_else(|| Status::invalid_argument("device is required"))?;
        let device_id = records::device_id_from(&device.device_id)
            .ok_or_else(|| Status::invalid_argument("device_id must be 16 bytes"))?;
        Ok((self.local_username(device.user_id)?, device_id))
    }

    /// The invite an admin device made itself, if the request carries one: it
    /// must name the calling device and the invited user of this server
    /// (invite-proof: Invites are authorized by an admin's device). Whether the
    /// signature is good is for the lobby's devices to say.
    fn authorized_invite(
        &self,
        caller: &Caller,
        request: &pb::CreateInviteRequest,
    ) -> Result<Option<invites::Authorized>, Status> {
        if request.code.is_empty() && request.authorization.is_empty() {
            return Ok(None);
        }
        if !invites::is_invite_code(&request.code) {
            return Err(Status::invalid_argument("the invite code is malformed"));
        }
        let signed = SignedAuthorization::parse(&request.authorization)
            .map_err(|_| Status::invalid_argument("the invite authorization does not decode"))?;
        let fields = signed.fields();
        let server_id = &self.state.config.server_id;
        if fields.server_id != *server_id
            || fields.inviter != caller.user_id
            || fields.inviter_device_id != caller.device_id
            || fields.invited != format!("{}@{server_id}", request.username)
        {
            return Err(Status::permission_denied(
                "the invite authorization must name this server, the calling device and the invited user",
            ));
        }
        let expires_at = i64::try_from(fields.expires_at)
            .map_err(|_| Status::invalid_argument("the invite authorization never expires"))?;
        Ok(Some(invites::Authorized {
            code: request.code.clone(),
            authorization: request.authorization.clone(),
            expires_at: from_unix_millis(expires_at),
        }))
    }

    fn to_pb(&self, invite: &invites::Invite) -> pb::Invite {
        pb::Invite {
            code: invite.code.clone(),
            user_id: Some(pb::UserId {
                username: invite.username.clone(),
                server_id: self.state.config.server_id.clone(),
            }),
            created_at: Some(to_timestamp(invite.created_at)),
            expires_at: Some(to_timestamp(invite.expires_at)),
        }
    }
}

#[tonic::async_trait]
impl Admin for AdminService {
    async fn create_invite(
        &self,
        request: Request<pb::CreateInviteRequest>,
    ) -> Result<Response<pb::CreateInviteResponse>, Status> {
        let caller = server_admin(&request)?.clone();
        let request = request.into_inner();
        let authorized = self.authorized_invite(&caller, &request)?;
        let replace = request.replace;
        let username = request.username;
        // invite-verified-identity: Challenge invite binds a shared-secret
        // answer to the joiner's key. Optional; empty is an ordinary invite.
        let challenge_question = request.challenge_question;
        if challenge_question.len() > MAX_CHALLENGE_QUESTION_BYTES {
            return Err(Status::invalid_argument(format!(
                "the challenge question is over {MAX_CHALLENGE_QUESTION_BYTES} bytes"
            )));
        }
        if let Some(problem) = user_id_part_problem(&username) {
            return Err(Status::invalid_argument(format!("username {problem}")));
        }
        // device-identity: Re-inviting an existing user. A re-invite re-keys an
        // existing user and revokes their old devices; for the admin that would
        // revoke the lobby's only committer with no one able to re-add the new
        // admin device. The admin re-keys through admin-recovery (operator reset
        // re-seeds the lobby), never through a self-minted re-invite, so the
        // admin's own username is not invitable here (cf. "the admin cannot be
        // removed").
        if username == self.state.config.admin_username {
            return Err(Status::failed_precondition(
                "the admin re-keys through recovery, not a re-invite",
            ));
        }
        let now = self.state.clock.now();
        let invite_ttl = self.state.config.limits.invite_ttl;
        let invite = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                // device-identity: Usernames are unique across account classes.
                if records::is_service_username(&tx, &username)? {
                    return Ok(Err(Status::failed_precondition(refusal_message(
                        ServiceRefusedRpc::CreateInvite,
                    ))));
                }
                // invite-verified-identity: set or clear the agreed question for
                // this username. A non-empty question starts a fresh challenge
                // (clearing any stale proof); an empty one leaves no challenge,
                // so an ordinary (re-)invite stays unchanged.
                crate::store::verified_identity::set_challenge_question(
                    &tx,
                    &username,
                    &challenge_question,
                )?;
                // An invite for a present, non-removed user is a re-invite: it
                // authorizes Devices.Register to re-key that user on join, with
                // no prior Admin.RemoveUser (device-identity: Re-inviting an
                // existing user). A removed user's username is likewise free
                // again (group-membership: Removing a user). So any username is
                // invitable here; the admin UI confirms a re-invite because it
                // resets the user's devices.
                // At most one pending invite per username: if one is still
                // usable, reuse it instead of minting a duplicate
                // (device-identity: At most one pending invite per username).
                // An authorized invite can be shown again only by the device that
                // holds its secret, so another one takes its place only when the
                // admin asked for that (invite-proof: One pending invite).
                let pending = invites::usable_for_username(&tx, &username, now)?;
                let invite = match (pending, authorized) {
                    (Some(existing), None) => existing,
                    (Some(existing), Some(new)) if existing.code == new.code => existing,
                    (Some(_), Some(_)) if !replace => {
                        return Ok(Err(Status::already_exists(
                            "another invite for this username is open; replace it or revoke it",
                        )));
                    }
                    (_, Some(new)) => {
                        invites::revoke_unused_for(&tx, &username, now)?;
                        match invites::create_authorized(&tx, &username, &new, now, invite_ttl)? {
                            Some(invite) => invite,
                            None => {
                                return Ok(Err(Status::already_exists("the invite code is taken")));
                            }
                        }
                    }
                    (None, None) => invites::create(&tx, &username, now, invite_ttl, false)?,
                };
                tx.commit()?;
                Ok(Ok(invite))
            })
            .await??;
        tracing::info!(username = %invite.username, "created an invite");
        let invite = self.to_pb(&invite);
        let payload = pb::InvitePayload {
            relay_address: self.state.config.public_address.clone(),
            tls_spki_sha256: self.state.keys.tls_spki_sha256().to_vec(),
            invite_code: invite.code.clone(),
            user_id: invite.user_id.clone(),
            tls_rotation_authority: self
                .state
                .keys
                .rotation_authority()
                .map(|a| a.to_vec())
                .unwrap_or_default(),
            // invite-proof: the inviting device fills in the secret and the owner.
            ..Default::default()
        };
        Ok(Response::new(pb::CreateInviteResponse {
            invite: Some(invite),
            payload: Some(payload),
        }))
    }

    async fn list_invites(
        &self,
        request: Request<pb::ListInvitesRequest>,
    ) -> Result<Response<pb::ListInvitesResponse>, Status> {
        server_admin(&request)?;
        let now = self.state.clock.now();
        let list = self
            .state
            .store
            .call(move |conn| invites::list_unused(&conn.transaction()?, now))
            .await?;
        Ok(Response::new(pb::ListInvitesResponse {
            invites: list.iter().map(|invite| self.to_pb(invite)).collect(),
        }))
    }

    async fn revoke_invite(
        &self,
        request: Request<pb::RevokeInviteRequest>,
    ) -> Result<Response<pb::RevokeInviteResponse>, Status> {
        server_admin(&request)?;
        let code = request.into_inner().code;
        let now = self.state.clock.now();
        let outcome = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let outcome = invites::revoke(&tx, &code, now)?;
                tx.commit()?;
                Ok(outcome)
            })
            .await?;
        match outcome {
            invites::RevokeOutcome::Revoked(username) => {
                tracing::info!(username = %username, "revoked an invite");
                Ok(Response::new(pb::RevokeInviteResponse {}))
            }
            invites::RevokeOutcome::NotFound => Err(Status::not_found("no invite with this code")),
            invites::RevokeOutcome::AlreadyUsed => {
                Err(Status::failed_precondition("the invite was already used"))
            }
        }
    }

    async fn create_group(
        &self,
        request: Request<pb::CreateGroupRequest>,
    ) -> Result<Response<pb::CreateGroupResponse>, Status> {
        let caller = owner(&request)?;
        let request = request.into_inner();
        let admin_user_id = self.state.config.admin_user_id();
        let server_id = self.state.config.server_id.clone();
        let server = membership::external_sender(&self.state.config.server_id, &self.state.keys);
        let now = self.state.clock.now();
        let notices = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                match GroupState::create(&tx, &caller, &admin_user_id, &server, &request, now) {
                    Ok(state) => {
                        // admin-recovery: Break-glass re-seeds the admin's lobby.
                        // Surface the members the re-seed re-announced as waiting
                        // to the admin now: the admin connected before this group
                        // existed, so the connect-time announce was missed and
                        // nothing else re-sends it. Idempotent (joins::waiting
                        // skips devices already in the lobby), so this is a no-op
                        // on an ordinary first-ever CreateGroup.
                        let notices =
                            membership::joins::waiting_notices(&tx, state.group_id(), &server_id)?;
                        tx.commit()?;
                        Ok(Ok(notices))
                    }
                    Err(membership::CreateGroupError::Store(error)) => Err(error),
                    Err(error) => Ok(Err(Status::from(error))),
                }
            })
            .await??;
        for (device_id, notice) in notices {
            self.state.hub.send_frame(&device_id, notice);
        }
        tracing::info!("created the group at epoch 0");
        Ok(Response::new(pb::CreateGroupResponse {}))
    }

    async fn create_named_group(
        &self,
        request: Request<pb::CreateNamedGroupRequest>,
    ) -> Result<Response<pb::CreateNamedGroupResponse>, Status> {
        let caller = server_admin(&request)?;
        let request = request.into_inner();
        // multi-group: Named group creation. The creator is the group's first
        // and only admin (admin-roles: Group admin set in the group context).
        let admin_user_id = caller.user_id.clone();
        let server = membership::external_sender(&self.state.config.server_id, &self.state.keys);
        let now = self.state.clock.now();
        self.state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                match GroupState::create_named(&tx, &caller, &admin_user_id, &server, &request, now)
                {
                    Ok(_) => {
                        tx.commit()?;
                        Ok(Ok(()))
                    }
                    Err(membership::CreateGroupError::Store(error)) => Err(error),
                    Err(error) => Ok(Err(Status::from(error))),
                }
            })
            .await??;
        tracing::info!("created a named group at epoch 0");
        Ok(Response::new(pb::CreateNamedGroupResponse {}))
    }

    async fn create_channels_group(
        &self,
        request: Request<pb::CreateChannelsGroupRequest>,
    ) -> Result<Response<pb::CreateChannelsGroupResponse>, Status> {
        let caller = owner(&request)?;
        let request = request.into_inner();
        let admin_user_id = self.state.config.admin_user_id();
        let server_id = self.state.config.server_id.clone();
        let server = membership::external_sender(&self.state.config.server_id, &self.state.keys);
        let now = self.state.clock.now();
        let notices = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                match GroupState::create_channels(
                    &tx,
                    &caller,
                    &admin_user_id,
                    &server,
                    &request,
                    now,
                ) {
                    Ok(_) => {
                        // channels: Everyone is in the channels group. The lobby's
                        // members are announced to the admin right away.
                        let notices = crate::channels::notices(&tx, &server_id)?;
                        tx.commit()?;
                        Ok(Ok(notices))
                    }
                    Err(membership::CreateGroupError::Store(error)) => Err(error),
                    Err(error) => Ok(Err(Status::from(error))),
                }
            })
            .await??;
        for (device_id, notice) in notices {
            self.state.hub.send_frame(&device_id, notice);
        }
        tracing::info!("created the channels group at epoch 0");
        Ok(Response::new(pb::CreateChannelsGroupResponse {}))
    }

    async fn close_group(
        &self,
        request: Request<pb::CloseGroupRequest>,
    ) -> Result<Response<pb::CloseGroupResponse>, Status> {
        let caller = not_service(&request)?.clone();
        let group_id = request.into_inner().group_id;
        let now = self.state.clock.now();
        let notices = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                // multi-group: Closing a named group. Only a group-admin of
                // that group, a user in its 0xF0A1 set, may close it.
                if let Some(state) = GroupState::load(&tx, &group_id)?
                    && state.kind().is_named()
                    && !state.is_group_admin(&caller.user_id)
                {
                    return Ok(Err(Status::permission_denied(
                        "only an admin of this group may close it",
                    )));
                }
                let owed = match membership::named::close_named_group(&tx, &group_id, now)? {
                    Ok(owed) => owed,
                    Err(status) => return Ok(Err(status)),
                };
                let notices = crate::dms::open_notices(&tx, &owed)?;
                tx.commit()?;
                Ok(Ok(notices))
            })
            .await??;
        // message-delivery: Content-free wake for an own-access admin-event.
        let owed: Vec<_> = notices.iter().map(|(device, _)| *device).collect();
        for (device_id, notice) in notices {
            self.state.hub.send_frame(&device_id, notice);
        }
        crate::messaging::notify_own_access(&self.state, owed);
        tracing::info!("closed a named group");
        Ok(Response::new(pb::CloseGroupResponse {}))
    }

    async fn remove_user(
        &self,
        request: Request<pb::RemoveUserRequest>,
    ) -> Result<Response<pb::RemoveUserResponse>, Status> {
        server_admin(&request)?;
        let user_id = request
            .into_inner()
            .user_id
            .ok_or_else(|| Status::invalid_argument("user_id is required"))?;
        if user_id.server_id != self.state.config.server_id {
            return Err(Status::not_found("unknown user"));
        }
        if user_id.username == self.state.config.admin_username {
            return Err(Status::failed_precondition("the admin cannot be removed"));
        }
        let now = self.state.clock.now();
        let revoked = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                if records::is_service_username(&tx, &user_id.username)? {
                    return Ok(Err(Status::failed_precondition(refusal_message(
                        ServiceRefusedRpc::RemoveUser,
                    ))));
                }
                if records::user(&tx, &user_id.username)?.is_none() {
                    return Ok(Err(Status::not_found("unknown user")));
                }
                let devices = records::active_devices(&tx, &user_id.username)?;
                for device in &devices {
                    auth::revoke_device(&tx, &device.device_id, now)?;
                }
                tx.execute(
                    "UPDATE users SET removed_at = coalesce(removed_at, ?2),
                         invite_authorization = NULL, invite_claim = NULL WHERE username = ?1",
                    rusqlite::params![user_id.username, unix_millis(now)],
                )?;
                crate::store::server_admins::demote(&tx, &user_id.username)?;
                let invites = invites::revoke_unused_for(&tx, &user_id.username, now)?;
                // direct-messages: DM closed on user removal.
                let owed = crate::dms::close_dms_of(&tx, &user_id.username, now)?;
                let closed = crate::dms::open_notices(&tx, &owed)?;
                tx.commit()?;
                Ok(Ok((
                    devices.into_iter().map(|d| d.device_id).collect::<Vec<_>>(),
                    invites,
                    closed,
                )))
            })
            .await??;
        let (revoked, invites, closed) = (revoked.0, revoked.1, revoked.2);
        for device_id in &revoked {
            let _ = self.state.revocations.send(*device_id);
        }
        // message-delivery: Content-free wake for an own-access admin-event: the
        // closed DMs' other users.
        let owed: Vec<_> = closed.iter().map(|(device, _)| *device).collect();
        for (device_id, notice) in closed {
            self.state.hub.send_frame(&device_id, notice);
        }
        crate::messaging::notify_own_access(&self.state, owed);
        tracing::info!(devices = revoked.len(), invites, "removed a user");
        Ok(Response::new(pb::RemoveUserResponse {}))
    }

    // invite-verified-identity: Attestations are stored and served
    // self-verifying. The admin uploads one attestation it signed; the server
    // stores it only if the signer is the admin and the signature verifies
    // against the admin's pinned identity key, so the served set only ever
    // holds admin-signed records. The server cannot forge one (no admin key).
    async fn put_attestation(
        &self,
        request: Request<pb::PutAttestationRequest>,
    ) -> Result<Response<pb::PutAttestationResponse>, Status> {
        owner(&request)?;
        let attestation = request
            .into_inner()
            .attestation
            .ok_or_else(|| Status::invalid_argument("attestation is required"))?;
        let admin_username = self.state.config.admin_username.clone();
        let server_id = self.state.config.server_id.clone();
        // Shape and signer checks that need no database.
        let row = verified_identity::row_from_pb(&attestation, &admin_username, &server_id)?;
        let subject = row.subject_username.clone();
        let kind = row.kind;
        self.state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let Some(admin_user) = records::user(&tx, &admin_username)? else {
                    return Ok(Err(Status::internal("the admin user is missing")));
                };
                // Verify the admin's own signature against the admin's pinned
                // identity key: a record that does not verify is rejected, so
                // the server can never store (or serve) a forged badge.
                let body = verified_identity::signing_body(&row, &server_id);
                if verify_attestation(&admin_user.identity_public_key, &body, &row.signature)
                    .is_err()
                {
                    return Ok(Err(Status::permission_denied(
                        "the attestation does not verify against the admin's identity key",
                    )));
                }
                crate::store::verified_identity::put_attestation(&tx, &row)?;
                tx.commit()?;
                Ok(Ok(()))
            })
            .await??;
        tracing::info!(subject = %subject, kind, "stored an attestation");
        Ok(Response::new(pb::PutAttestationResponse {}))
    }

    // admin-roles: Server-admin status is server state, never a group roster.
    // Owner-only (Model A); a server-state write with no group commit.
    async fn promote_server_admin(
        &self,
        request: Request<pb::PromoteServerAdminRequest>,
    ) -> Result<Response<pb::PromoteServerAdminResponse>, Status> {
        owner(&request)?;
        let username = self.local_username(request.into_inner().user_id)?;
        if username == self.state.config.admin_username {
            return Ok(Response::new(pb::PromoteServerAdminResponse {}));
        }
        let now = self.state.clock.now();
        let promoted = username.clone();
        self.state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                match records::user(&tx, &promoted)? {
                    Some(user) if !user.removed => {}
                    _ => return Ok(Err(Status::not_found("unknown user"))),
                }
                crate::store::server_admins::promote(&tx, &promoted, now)?;
                tx.commit()?;
                Ok(Ok(()))
            })
            .await??;
        tracing::info!(username = %username, "promoted a server-admin");
        Ok(Response::new(pb::PromoteServerAdminResponse {}))
    }

    // admin-roles: Model A. The owner-admin seat is permanent.
    async fn demote_server_admin(
        &self,
        request: Request<pb::DemoteServerAdminRequest>,
    ) -> Result<Response<pb::DemoteServerAdminResponse>, Status> {
        caller(&request)?;
        let username = self.local_username(request.get_ref().user_id.clone())?;
        // admin-roles: Model A. The owner-admin seat is permanent, whoever asks.
        if username == self.state.config.admin_username {
            return Err(Status::failed_precondition(
                "the owner-admin cannot be demoted",
            ));
        }
        owner(&request)?;
        let demoted = username.clone();
        self.state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                crate::store::server_admins::demote(&tx, &demoted)?;
                tx.commit()?;
                Ok(())
            })
            .await?;
        tracing::info!(username = %username, "demoted a server-admin");
        Ok(Response::new(pb::DemoteServerAdminResponse {}))
    }

    // device-pause: Quiet devices list.
    async fn list_quiet_devices(
        &self,
        request: Request<pb::ListQuietDevicesRequest>,
    ) -> Result<Response<pb::ListQuietDevicesResponse>, Status> {
        server_admin(&request)?;
        let server_id = self.state.config.server_id.clone();
        let hub = self.state.hub.clone();
        let timeout = self.state.config.limits.inactivity_timeout;
        let now = self.state.clock.now();
        let users = self
            .state
            .store
            .call(move |conn| quiet::list(conn, &server_id, &hub, timeout, now))
            .await?;
        Ok(Response::new(pb::ListQuietDevicesResponse { users }))
    }

    // device-pause: Nudge a quiet device. The nudge is taken before the wake goes
    // out, so two admins at once send one, and given back if none was sent.
    async fn nudge_device(
        &self,
        request: Request<pb::NudgeDeviceRequest>,
    ) -> Result<Response<pb::NudgeDeviceResponse>, Status> {
        server_admin(&request)?;
        let (username, device_id) = self.local_device(request.into_inner().device)?;
        let timeout = self.state.config.limits.inactivity_timeout;
        let now = self.state.clock.now();
        let connected = self.state.hub.is_connected(&device_id);
        let outcome = |outcome: pb::NudgeOutcome| {
            tracing::info!(
                device = %crate::runtime::redact(&device_id),
                outcome = outcome.as_str_name(),
                "nudged a quiet device"
            );
            Ok(Response::new(pb::NudgeDeviceResponse {
                outcome: outcome.into(),
            }))
        };
        let refused = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                match records::device(&tx, &device_id)? {
                    Some(device) if device.username == username && !device.revoked => {}
                    _ => return Ok(Err(Status::not_found("unknown device"))),
                }
                if connected || !inactivity::is_quiet(&tx, &device_id, timeout, now)? {
                    return Ok(Err(Status::failed_precondition("the device is not quiet")));
                }
                if records::push_token(&tx, &device_id)?.is_none() {
                    return Ok(Ok(Some(pb::NudgeOutcome::NoPushToken)));
                }
                if !quiet::take_nudge(&tx, &device_id, now)? {
                    return Ok(Ok(Some(pb::NudgeOutcome::LimitReached)));
                }
                tx.commit()?;
                Ok(Ok(None))
            })
            .await??;
        if let Some(refused) = refused {
            return outcome(refused);
        }
        let sent = crate::messaging::nudge(&self.state, device_id).await?;
        if sent == Some(crate::push::SendResult::Sent) {
            return outcome(pb::NudgeOutcome::Sent);
        }
        self.state
            .store
            .call(move |conn| quiet::give_back_nudge(conn, &device_id, now))
            .await?;
        match sent {
            None => outcome(pb::NudgeOutcome::NoPushToken),
            Some(_) => Err(Status::unavailable("the wake could not be sent; try later")),
        }
    }

    // device-pause: Evict a device. Revokes it and proposes its Removes at once;
    // its paused entries go with the next `MembershipUpkeep`.
    async fn evict_device(
        &self,
        request: Request<pb::EvictDeviceRequest>,
    ) -> Result<Response<pb::EvictDeviceResponse>, Status> {
        server_admin(&request)?;
        let (username, device_id) = self.local_device(request.into_inner().device)?;
        if username == self.state.config.admin_username {
            return Err(Status::permission_denied(
                "a device of the owner-admin cannot be evicted",
            ));
        }
        let now = self.state.clock.now();
        let server_id = self.state.config.server_id.clone();
        let keys = self.state.keys.clone();
        let limits = self.state.config.limits;
        let referee = self.state.config.game.referee.clone();
        let hub = self.state.hub.clone();
        let notify = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                if records::is_service_username(&tx, &username)? {
                    return Ok(Err(Status::failed_precondition(refusal_message(
                        ServiceRefusedRpc::RemoveUser,
                    ))));
                }
                match records::device(&tx, &device_id)? {
                    Some(device) if device.username == username => {}
                    _ => return Ok(Err(Status::not_found("unknown device"))),
                }
                if !auth::revoke_device(&tx, &device_id, now)? {
                    return Ok(Ok(Vec::new()));
                }
                let ctx = crate::messaging::Context {
                    server_id: &server_id,
                    keys: &keys,
                    now,
                    limits,
                    referee: referee.as_deref(),
                    hub: &hub,
                };
                let notify = crate::messaging::evict_revoked(&tx, &ctx, &device_id)?;
                tx.commit()?;
                Ok(Ok(notify))
            })
            .await??;
        let _ = self.state.revocations.send(device_id);
        crate::messaging::notify(&self.state, notify, crate::push::PingClass::Nudge);
        tracing::info!(device = %crate::runtime::redact(&device_id), "evicted a device");
        Ok(Response::new(pb::EvictDeviceResponse {}))
    }

    // admin-roles: the owner-admin and the server-admin set.
    async fn list_admins(
        &self,
        request: Request<pb::ListAdminsRequest>,
    ) -> Result<Response<pb::ListAdminsResponse>, Status> {
        server_admin(&request)?;
        let usernames = self
            .state
            .store
            .call(|conn| crate::store::server_admins::list(conn))
            .await?;
        let server_id = &self.state.config.server_id;
        let user = |username: String| pb::UserId {
            username,
            server_id: server_id.clone(),
        };
        Ok(Response::new(pb::ListAdminsResponse {
            owner: Some(user(self.state.config.admin_username.clone())),
            server_admins: usernames.into_iter().map(user).collect(),
        }))
    }
}
