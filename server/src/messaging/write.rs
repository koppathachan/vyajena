//! The one write path per accepted envelope (server-core design D4):
//! checks, then in one transaction on the store's single writer the next
//! `server_seq`, the envelope, its deliveries (queue entries, commit-log
//! entries, Welcomes), the dedup record and the new group state. `Accepted`
//! is sent only after that transaction commits (message-delivery: Accepted
//! means durable).
//!
//! Check order, each failing check rejecting the envelope with nothing
//! stored: `msg_id` length and kind (`MALFORMED`, a client `WELCOME`
//! included), size (`TOO_LARGE`), a Welcome bundle on anything but a
//! `COMMIT` (`MALFORMED`), dedup (`DUPLICATE_MISMATCH`, or the original
//! result for an identical retry), the group id and MLS framing (`MALFORMED`),
//! the strict epoch rule (`STALE_EPOCH`), the sender being an active member
//! (`POLICY_VIOLATION`), then the handshake checks of
//! [`GroupState::check_commit`] / [`GroupState::check_proposal`] and the
//! Welcome bundle (`MALFORMED`).

use std::time::SystemTime;

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{ContentType, MlsMessageBodyIn, MlsMessageIn, ProtocolMessage};
use prost::Message as _;
use protocol::device_identity::DeviceId;
use protocol::message_deletion::{DeleteAuthority, may_delete};
use protocol::message_delivery::MSG_ID_LEN;
use protocol::server_federation::{
    application_ciphertext_fits_link, forwarder_sees_member, handshake_envelope_fits_link,
};
use rusqlite::{Connection, Transaction};
use sha2::{Digest, Sha256};

use super::hub::Hub;
use super::log::{self, DedupRow, NewEnvelope};
use crate::auth::Caller;
use crate::membership::group::{self, GroupKind};
use crate::membership::{
    AcceptedCommit, CommitContext, GroupState, inactivity, joins, paused, prompts,
};
use crate::pb;
use crate::pb::RejectionReason;
use crate::pb::envelope::Kind;
use crate::runtime::ServerKeys;
use crate::store::StoreError;

/// What the write path needs besides the database.
pub(crate) struct Context<'a> {
    pub server_id: &'a str,
    pub keys: &'a ServerKeys,
    pub now: SystemTime,
    /// The effective, operator-tunable limits (server-runtime: Configuration).
    pub limits: crate::runtime::config::Limits,
    /// The referee this server offers (`[game] referee`), whom a hidden game
    /// group may hold besides its parent's members (hidden-game-groups: A
    /// hidden game group mirrors its chat).
    pub referee: Option<&'a str>,
    /// The open streams.
    pub hub: &'a Hub,
}

impl<'a> Context<'a> {
    /// What [`GroupState::check_commit`] needs of this.
    pub fn commit(&self) -> CommitContext<'a> {
        CommitContext {
            server_id: self.server_id,
            referee: self.referee,
            now: self.now,
            limits: self.limits,
            hub: self.hub,
        }
    }
}

/// The result for one client envelope.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// Durably stored (or an identical retry of a stored one).
    Accepted {
        server_seq: u64,
        accepted_at: SystemTime,
        /// Devices that got new entries, to wake or ping.
        notify: Vec<DeviceId>,
        /// Notices to send to connected devices (direct-messages: DM members
        /// kept complete, after a main-group commit adds a device back).
        notices: Vec<(DeviceId, pb::ServerFrame)>,
        /// Devices whose own user's access just changed (removed from the
        /// conversation, or added to a new named group): they get a
        /// content-free wake push although the entry is control traffic
        /// (message-delivery: Content-free wake for an own-access admin-event).
        own_access: Vec<DeviceId>,
        /// server-federation (D3/D8, H2/H3): the peers whose durable outbox got a
        /// new `ForwardFromHome` in this transaction. The caller wakes each peer's
        /// pump after the commit; the pump drains the outbox in `server_seq` order.
        /// Empty for a single-server group.
        forward_peers: Vec<String>,
    },
    /// Refused; nothing stored.
    Rejected {
        reason: RejectionReason,
        /// The group's epoch, with `STALE_EPOCH`.
        current_epoch: u64,
    },
}

fn reject(reason: RejectionReason) -> Outcome {
    Outcome::Rejected {
        reason,
        current_epoch: 0,
    }
}

/// The checks that need no database: `msg_id`, kind, size, and where a
/// Welcome bundle or a GroupInfo may appear.
pub(crate) fn precheck(envelope: &pb::Envelope) -> Result<Kind, RejectionReason> {
    if envelope.msg_id.len() != MSG_ID_LEN {
        return Err(RejectionReason::Malformed);
    }
    let kind = Kind::try_from(envelope.kind).map_err(|_| RejectionReason::Malformed)?;
    match kind {
        Kind::Application => {
            // The ceiling is the fixed `protocol/` interop constant, identical on
            // every build and across the federation link (D6).
            if !application_ciphertext_fits_link(envelope.ciphertext.len()) {
                return Err(RejectionReason::TooLarge);
            }
        }
        Kind::Commit | Kind::Proposal => {
            if !handshake_envelope_fits_link(envelope.encoded_len()) {
                return Err(RejectionReason::TooLarge);
            }
        }
        // Only the server sends Welcomes (message-delivery: Framing matches the
        // envelope).
        Kind::Welcome | Kind::Unspecified => return Err(RejectionReason::Malformed),
    }
    if kind != Kind::Commit && (envelope.welcome.is_some() || !envelope.group_info.is_empty()) {
        return Err(RejectionReason::Malformed);
    }
    Ok(kind)
}

/// message-delivery: Framing matches the envelope. The MLS message parses,
/// has the wire format of `kind` (`PrivateMessage` for `APPLICATION`,
/// `PublicMessage` for handshakes), and its group id, epoch and content type
/// are the envelope's. Returns whether it is an external commit, or `None` if it
/// does not match.
fn matching_frame(envelope: &pb::Envelope, kind: Kind) -> Option<Framed> {
    let message = MlsMessageIn::tls_deserialize_exact(envelope.ciphertext.as_slice())
        .ok()?
        .try_into_protocol_message()
        .ok()?;
    let (wire_ok, content_type) = match kind {
        Kind::Application => (
            matches!(message, ProtocolMessage::PrivateMessage(_)),
            ContentType::Application,
        ),
        Kind::Commit => (
            matches!(message, ProtocolMessage::PublicMessage(_)),
            ContentType::Commit,
        ),
        Kind::Proposal => (
            matches!(message, ProtocolMessage::PublicMessage(_)),
            ContentType::Proposal,
        ),
        Kind::Welcome | Kind::Unspecified => return None,
    };
    let matches = wire_ok
        && message.content_type() == content_type
        && message.group_id().as_slice() == envelope.group_id.as_slice()
        && message.epoch().as_u64() == envelope.epoch;
    let external_commit = matches!(
        &message,
        ProtocolMessage::PublicMessage(public) if group::is_external_commit(public)
    );
    matches.then_some(Framed { external_commit })
}

/// What an envelope's MLS framing says beyond the envelope.
struct Framed {
    /// The sender is not a member yet: it puts itself back (self-rejoin: Who may
    /// rejoin).
    external_commit: bool,
}

/// message-delivery: Welcome travels with its commit. A commit that adds
/// devices carries a bundle whose Welcome parses and whose recipients are
/// exactly the added devices; a commit that adds none carries no bundle.
fn welcome_matches(
    bundle: Option<&pb::WelcomeBundle>,
    accepted: &AcceptedCommit,
    server_id: &str,
) -> bool {
    let Some(bundle) = bundle else {
        return accepted.added.is_empty();
    };
    if accepted.added.is_empty() {
        return false;
    }
    let is_welcome = MlsMessageIn::tls_deserialize_exact(bundle.welcome.as_slice())
        .is_ok_and(|m| matches!(m.extract(), MlsMessageBodyIn::Welcome(_)));
    if !is_welcome || bundle.recipients.len() != accepted.added.len() {
        return false;
    }
    accepted.added.iter().all(|added| {
        // server-federation: a @peer member's Welcome recipient names its own
        // server, not this one; a local member's names this server (D11/D12).
        let is_peer = accepted.peer_added.contains(&added.device_id);
        bundle.recipients.iter().any(|r| {
            r.device_id.as_slice() == added.device_id.as_slice()
                && r.user_id.as_ref().is_some_and(|u| {
                    u.username == added.username
                        && if is_peer {
                            u.server_id != server_id
                        } else {
                            u.server_id == server_id
                        }
                })
        })
    })
}

fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// server-federation (D3): whether `caller` is a `@peer` member of `group_id`,
/// recorded by an accepted cross-server Add. Only the home's forwarded-send path
/// synthesizes such a caller, after verifying the relaying link's origin; this
/// re-check in the store is defense in depth.
fn caller_is_remote_member(
    conn: &Transaction<'_>,
    group_id: &[u8],
    caller: &Caller,
) -> Result<bool, StoreError> {
    Ok(crate::federation::members::of_group(conn, group_id)?
        .iter()
        .any(|m| {
            m.device_id == caller.device_id
                && m.username == caller.username
                && format!("{}@{}", m.username, m.server_id) == caller.user_id
        }))
}

/// Checks and, if accepted, stores one envelope from `caller` (after
/// [`precheck`]). Runs inside the caller's transaction; commit it only on
/// [`Outcome::Accepted`] (a rejection writes nothing anyway).
pub(crate) fn submit(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    caller: &Caller,
    envelope: &pb::Envelope,
    kind: Kind,
) -> Result<Outcome, StoreError> {
    // message-delivery: Idempotent sends.
    let ciphertext_sha256 = sha256(&envelope.ciphertext);
    let welcome_sha256 = envelope
        .welcome
        .as_ref()
        .map(|bundle| sha256(&bundle.encode_to_vec()));
    if let Some(original) = log::dedup_lookup(conn, &caller.device_id, &envelope.msg_id)? {
        if original.ciphertext_sha256 == ciphertext_sha256
            && original.welcome_sha256 == welcome_sha256
        {
            return Ok(Outcome::Accepted {
                server_seq: original.server_seq,
                accepted_at: original.accepted_at,
                notify: Vec::new(),
                notices: Vec::new(),
                own_access: Vec::new(),
                forward_peers: Vec::new(),
            });
        }
        return Ok(reject(RejectionReason::DuplicateMismatch));
    }

    let Some(row) = group::row(conn, &envelope.group_id)? else {
        return Ok(reject(RejectionReason::Malformed));
    };
    // direct-messages: DM closed on user removal.
    if row.kind.is_closed() {
        return Ok(reject(RejectionReason::GroupClosed));
    }
    let group_kind = row.kind.clone();
    let (group_id, epoch) = (row.group_id, row.epoch);
    let Some(framed) = matching_frame(envelope, kind) else {
        return Ok(reject(RejectionReason::Malformed));
    };
    // channels: Channel posts carry the channel id.
    if !crate::channels::tag_allowed(
        group_kind.is_channels(),
        kind == Kind::Application,
        envelope.silent,
        &envelope.channel_id,
    ) {
        return Ok(reject(RejectionReason::Malformed));
    }
    // message-delivery: Strict epoch rule.
    if envelope.epoch != epoch {
        return Ok(Outcome::Rejected {
            reason: RejectionReason::StaleEpoch,
            current_epoch: epoch,
        });
    }
    // Only active members send: a device removed for inactivity waits for
    // its re-add (group-membership: Inactive devices are kept out).
    // server-federation: the caller may be a `@peer` member whose device is on a
    // forwarder (D3). A local device never matches a federation-member row (its
    // identity differs and it is in `active` anyway), so the short-circuit keeps
    // the local send path free of the extra query; a forwarded send reaches here
    // only after the home verified the link origin and membership.
    let active: Vec<DeviceId> = inactivity::active_members(conn, &group_id)?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    // self-rejoin: A device returns without help. A returning device is no active
    // member; [`GroupState::check_commit`] decides whether it may come back.
    if !framed.external_commit
        && !active.contains(&caller.device_id)
        && !caller_is_remote_member(conn, &group_id, caller)?
    {
        return Ok(reject(RejectionReason::PolicyViolation));
    }
    // message-delivery: Commit log. An undeliverable member gets no application
    // messages, but every handshake, or it could not follow the group on return.
    let receiving = match kind {
        Kind::Commit | Kind::Proposal => inactivity::commit_log_members(conn, &group_id)?,
        Kind::Application | Kind::Welcome | Kind::Unspecified => active,
    };
    let recipients: Vec<DeviceId> = receiving
        .into_iter()
        .filter(|id| *id != caller.device_id)
        .collect();

    // message-deletion: Who may delete. An `APPLICATION` envelope that names a
    // delete target in `deletes` is authorised from the stream metadata before
    // anything is stored: an admin device in the lobby or a named group, or
    // (in a DM) the target's original sender, else `POLICY_VIOLATION` with
    // nothing stored. The server never reads the encrypted `Content`.
    if kind == Kind::Application
        && let Some(target) = &envelope.deletes
    {
        let authority = match group_kind {
            GroupKind::System
            | GroupKind::Named { .. }
            | GroupKind::Game { .. }
            | GroupKind::Channels => DeleteAuthority::Group,
            GroupKind::Dm { .. } => DeleteAuthority::Dm,
        };
        let is_target_sender = target
            .target_sender
            .as_ref()
            .is_some_and(|sender| sender.device_id.as_slice() == caller.device_id.as_slice());
        // admin-roles: an admin of this group, a user in its 0xF0A1 set.
        let is_admin = authority == DeleteAuthority::Group
            && group::admin_usernames(conn, &group_id, ctx.server_id)?.contains(&caller.username);
        if !may_delete(authority, is_admin, is_target_sender) {
            return Ok(reject(RejectionReason::PolicyViolation));
        }
    }

    let mut group = None;
    let mut accepted_commit = None;
    match kind {
        Kind::Commit => {
            let mut state = GroupState::load(conn, &group_id)?
                .ok_or_else(|| StoreError::Inconsistent("group row without state".into()))?;
            let accepted =
                match state.check_commit(conn, caller, &ctx.commit(), &envelope.ciphertext)? {
                    Ok(accepted) => accepted,
                    Err(rejection) => {
                        tracing::debug!(reason = ?rejection.reason(), "rejected a commit");
                        return Ok(Outcome::Rejected {
                            reason: rejection.reason(),
                            current_epoch: rejection.current_epoch().unwrap_or(0),
                        });
                    }
                };
            // self-rejoin: Fresh group state for a returning device.
            if (accepted.owes_group_info || !envelope.group_info.is_empty())
                && let Err(rejection) =
                    state.check_group_info(accepted.committer.leaf_index, &envelope.group_info)
            {
                tracing::debug!(reason = ?rejection.reason(), "rejected a commit for its GroupInfo");
                return Ok(reject(rejection.reason()));
            }
            if !welcome_matches(envelope.welcome.as_ref(), &accepted, ctx.server_id) {
                return Ok(reject(RejectionReason::Malformed));
            }
            group = Some(state);
            accepted_commit = Some(accepted);
        }
        Kind::Proposal => {
            let mut state = GroupState::load(conn, &group_id)?
                .ok_or_else(|| StoreError::Inconsistent("group row without state".into()))?;
            if let Err(rejection) = state.check_proposal(conn, caller, &envelope.ciphertext)? {
                return Ok(Outcome::Rejected {
                    reason: rejection.reason(),
                    current_epoch: rejection.current_epoch().unwrap_or(0),
                });
            }
            group = Some(state);
        }
        Kind::Application | Kind::Welcome | Kind::Unspecified => {}
    }

    // Accepted: write everything in this transaction.
    let server_seq = log::next_seq(conn)?;
    let accepted_at = ctx.now;
    // server-federation (D3/D5): a @peer member's device has no local `devices`
    // row, so the envelope's `sender_device_id` is left NULL and the sender's
    // `username@server_id` identity is recorded separately for the delivery read.
    let sender_is_local =
        crate::store::records::device(conn, caller.device_id.as_slice())?.is_some();
    // server-federation (M1/D16): the sender's own `server_id`, read from the
    // caller's `username@server_id`. For a local caller this is `ctx.server_id`;
    // for a `@peer` member whose send the home is ordering (on_forward_to_home) it
    // is the peer's id, so the ordered envelope the home forwards on to other peers
    // attributes the true origin, not this home server (migration 0021 invariant).
    let sender_server_id = caller
        .user_id
        .rsplit_once('@')
        .map(|(_, server_id)| server_id)
        .unwrap_or(ctx.server_id);
    log::insert_envelope(
        conn,
        &NewEnvelope {
            server_seq,
            group_id: &group_id,
            msg_id: &envelope.msg_id,
            sender: sender_is_local.then_some(&caller.device_id),
            kind,
            epoch,
            ciphertext: &envelope.ciphertext,
            welcome: envelope.welcome.as_ref().map(|b| b.welcome.as_slice()),
            // push-silent-app-envelopes: the sender marks a profile/group-settings/
            // delete `APPLICATION` envelope silent so it alerts no offline device.
            silent: kind == Kind::Application && envelope.silent,
            channel_id: (!envelope.channel_id.is_empty()).then_some(envelope.channel_id.as_slice()),
            accepted_at,
        },
    )?;
    if !sender_is_local {
        crate::federation::envelope_senders::record(
            conn,
            server_seq,
            &caller.device_id,
            &caller.username,
            sender_server_id,
        )?;
    }
    log::dedup_insert(
        conn,
        &caller.device_id,
        &envelope.msg_id,
        &DedupRow {
            server_seq,
            accepted_at,
            ciphertext_sha256,
            welcome_sha256,
        },
    )?;

    let mut notify = Vec::new();
    let mut notices = Vec::new();
    let mut own_access = Vec::new();
    match kind {
        Kind::Application => {
            // message-delivery: Per-device queues. A full queue never fails
            // the send; that device is marked undeliverable instead, and keeps
            // its queue and its leaf (group-membership: Liveness never ends a
            // membership).
            let mut full = Vec::new();
            for recipient in &recipients {
                if queue_is_full(conn, ctx, recipient)? {
                    full.push(*recipient);
                } else {
                    log::insert_delivery(conn, recipient, server_seq, false)?;
                    notify.push(*recipient);
                }
            }
            for device_id in &full {
                mark_undeliverable(conn, ctx, device_id)?;
            }
            // message-deletion: Deletion retracts undelivered copies. After
            // queuing the authorised Delete, drop the target's still-queued
            // `APPLICATION` copies for every device that has not acked them, so
            // a device not yet delivered the original never gets its plaintext,
            // only the delete (design D4). The Delete itself was just queued
            // above, so the retract is always paired with a delivered
            // tombstone. The target need not still exist: an expired or
            // unknown target simply has nothing to retract.
            if let Some(target) = &envelope.deletes
                && let Some(sender) = &target.target_sender
                && let Some(target_sender) =
                    crate::store::records::device_id_from(&sender.device_id)
            {
                log::retract_undelivered(conn, &target_sender, &target.target_msg_id)?;
            }
        }
        Kind::Proposal => {
            for recipient in &recipients {
                log::insert_delivery(conn, recipient, server_seq, false)?;
                notify.push(*recipient);
            }
            if let Some(state) = &group {
                state.save(conn)?;
            }
        }
        Kind::Commit => {
            // The members of the epoch the commit was sent in get the commit;
            // the devices it adds get its Welcome instead (message-delivery:
            // Commit log; Welcome travels with its commit). A device the commit both
            // keeps as a member and re-adds (its old leaf Removed and a fresh leaf
            // Added in one commit) is in both sets; it gets only the Welcome, never
            // also the commit, or the duplicate (device_id, server_seq) delivery
            // fails the write (change `fix-readd-delivery-fanout`).
            let added: Vec<DeviceId> = accepted_commit
                .as_ref()
                .map(|accepted| accepted.added.iter().map(|m| m.device_id).collect())
                .unwrap_or_default();
            for recipient in &recipients {
                if added.contains(recipient) {
                    continue;
                }
                log::insert_delivery(conn, recipient, server_seq, false)?;
                notify.push(*recipient);
            }
            if let (Some(mut state), Some(accepted)) = (group, accepted_commit) {
                own_access.extend(own_access_changes(conn, &state, caller, &accepted)?);
                for added in &accepted.added {
                    // server-federation (D12): a @peer member is delivered to by
                    // its own server over the link, never queued or tracked for
                    // liveness on the home — queuing it here is the D4 bug (a
                    // device that never connects would leave the entry forever).
                    if accepted.peer_added.contains(&added.device_id) {
                        crate::federation::revocations::clear_proposed(
                            conn,
                            &added.device_id,
                            &group_id,
                        )?;
                        continue;
                    }
                    log::insert_delivery(conn, &added.device_id, server_seq, true)?;
                    // Back in the main group means active again; its DMs
                    // follow (direct-messages: Inactivity across groups). A re-add
                    // into a DM or named group leaves no pending server Remove for
                    // the device, so clear it or `dm_needing` re-announces it for
                    // good (change `dm-welcome-recovery`).
                    if *state.kind() == GroupKind::System {
                        inactivity::re_added(conn, &added.device_id, ctx.now)?;
                    } else {
                        inactivity::clear_proposed(conn, &added.device_id, &group_id)?;
                    }
                    notify.push(added.device_id);
                }
                if accepted.rejoined {
                    // Its leaf is fresh: no older Remove or ask of it stands.
                    let device_id = &accepted.committer.device_id;
                    inactivity::clear_proposed(conn, device_id, &group_id)?;
                    if *state.kind() == GroupKind::System {
                        inactivity::clear(conn, device_id, ctx.now)?;
                    }
                }
                state.save(conn)?;
                group::keep_group_info(conn, &group_id, state.epoch(), &envelope.group_info)?;
                // The new epoch needs the server's pending inactivity Removes
                // again (group-membership: Inactive devices are kept out).
                notify.extend(reissue_removes(conn, ctx, &mut state)?);
                state.save(conn)?;
                // direct-messages: DM members kept complete. A device whose
                // announcement waited for its user's revoked leaf to leave this
                // DM is announced now that a commit removed leaves here.
                if state.kind().is_dm()
                    && !accepted.removed.is_empty()
                    && let Some(row) = group::row(conn, &group_id)?
                {
                    notices.extend(joins::dm_notices(conn, &row, ctx.server_id)?);
                }
                // self-rejoin: Return limit. A device that asked while its entry was
                // not marked is announced to the helpers now.
                if !accepted.marked.is_empty()
                    && let Some(row) = group::row(conn, &group_id)?
                {
                    notices.extend(asking_notices(conn, ctx, &row, &accepted.marked)?);
                }
                if *state.kind() == GroupKind::System {
                    let returned = accepted.rejoined.then_some(&accepted.committer);
                    for added in accepted.added.iter().chain(returned) {
                        notices.extend(joins::dm_notices_about(
                            conn,
                            &added.device_id,
                            ctx.server_id,
                        )?);
                        // channels: Everyone is in the channels group. A new lobby
                        // member is next owed the channels group.
                        notices.extend(crate::channels::notices_about(
                            conn,
                            &added.device_id,
                            ctx.server_id,
                        )?);
                    }
                }
                // channels: a device that waited for a revoked leaf of its user
                // to leave the channels group is announced once a commit removed
                // leaves there.
                if state.kind().is_channels() && !accepted.removed.is_empty() {
                    notices.extend(crate::channels::notices(conn, ctx.server_id)?);
                }
            }
        }
        Kind::Welcome | Kind::Unspecified => {}
    }
    notify.sort_unstable();
    notify.dedup();
    // server-federation (D3/D8): the ordered envelope the home forwards to peers
    // carries this server's assigned `server_seq`, `accepted_at` and the sender.
    let mut ordered = envelope.clone();
    // self-rejoin: only the home serves a group's state (`Keys.GetRejoinInfo`).
    ordered.group_info = Vec::new();
    ordered.server_seq = server_seq;
    ordered.accepted_at = Some(crate::runtime::clock::to_timestamp(accepted_at));
    ordered.sender = Some(pb::DeviceRef {
        user_id: Some(pb::UserId {
            username: caller.username.clone(),
            // M1/D16: the caller's real origin, not this home server.
            server_id: sender_server_id.to_owned(),
        }),
        device_id: caller.device_id.to_vec(),
    });
    let forward_peers = forward_to_peers(conn, ctx.server_id, &group_id, &ordered, kind)?;
    Ok(Outcome::Accepted {
        server_seq,
        accepted_at,
        notify,
        notices,
        own_access,
        forward_peers,
    })
}

/// server-federation (H3): queues `ordered` for every peer with members in
/// `group_id`, inside the single-writer transaction that assigned its
/// `server_seq`, so the per-peer pump dispatches in strict `server_seq` order.
/// Returns the peers to wake after the commit.
fn forward_to_peers(
    conn: &Transaction<'_>,
    server_id: &str,
    group_id: &[u8],
    ordered: &pb::Envelope,
    kind: Kind,
) -> Result<Vec<String>, StoreError> {
    let mut peers = Vec::new();
    for (peer, frame) in forward_plans(conn, server_id, group_id, ordered, kind)? {
        crate::federation::outbox::enqueue_from_home(
            conn,
            &peer,
            ordered.server_seq,
            group_id,
            &pb::LinkFrame {
                frame: Some(pb::link_frame::Frame::ForwardFromHome(frame)),
            },
        )?;
        peers.push(peer);
    }
    Ok(peers)
}

/// server-federation (D3/D8): the ordered envelopes to push to each peer that has
/// members in `group_id`. A message a member receives (application, commit or
/// proposal) is forwarded to every peer with a member there; the home fills the
/// envelope's `server_seq`, `sender` and `accepted_at`, and names only that peer's
/// own member devices as recipients (D9). Empty for a single-server group.
fn forward_plans(
    conn: &Transaction<'_>,
    server_id: &str,
    group_id: &[u8],
    ordered: &pb::Envelope,
    kind: Kind,
) -> Result<Vec<(String, pb::ForwardFromHome)>, StoreError> {
    if !matches!(kind, Kind::Application | Kind::Commit | Kind::Proposal) {
        return Ok(Vec::new());
    }
    let members = crate::federation::members::of_group(conn, group_id)?;
    if members.is_empty() {
        return Ok(Vec::new());
    }
    let mut by_peer: std::collections::BTreeMap<String, Vec<pb::DeviceRef>> =
        std::collections::BTreeMap::new();
    for member in members {
        by_peer
            .entry(member.server_id.clone())
            .or_default()
            .push(pb::DeviceRef {
                user_id: Some(pb::UserId {
                    username: member.username,
                    server_id: member.server_id,
                }),
                device_id: member.device_id.to_vec(),
            });
    }
    Ok(by_peer
        .into_iter()
        .map(|(peer, recipients)| {
            // D9: strip the Welcome bundle's recipient roster to this peer's own
            // members, so a forwarder never learns the home-side roster. The MLS
            // Welcome blob itself is opaque (each member decrypts only its own
            // secret); the peer's member finds its entry and is delivered a Welcome.
            let mut envelope = ordered.clone();
            if let Some(bundle) = envelope.welcome.as_mut() {
                // D9: a forwarder sees only its own users' leaves
                // (`protocol::server_federation::forwarder_sees_member`).
                bundle.recipients.retain(|r| {
                    r.user_id
                        .as_ref()
                        .is_some_and(|u| forwarder_sees_member(&u.server_id, &peer))
                });
            }
            let frame = pb::ForwardFromHome {
                home_server_id: server_id.to_owned(),
                group_id: group_id.to_vec(),
                envelope: Some(envelope),
                recipients,
            };
            (peer, frame)
        })
        .collect())
}

/// message-delivery: Content-free wake for an own-access admin-event. The devices
/// of a user whose access to this conversation an accepted commit changes for
/// good: every device of a user the commit removes entirely, and the devices of
/// a user the commit adds to a *named* group where they had none. Not a user's
/// other device being linked or unlinked, not the committer's own leave, not the
/// server's inactivity Removes, and not the lobby or a DM (routine churn). Nor a
/// pause: a paused device stays a member while it is listed (device-pause). `state`
/// is the group after the commit. Read before the commit is
/// saved, so `mls_members` still holds the old members.
fn own_access_changes(
    conn: &Transaction<'_>,
    state: &GroupState,
    caller: &Caller,
    accepted: &AcceptedCommit,
) -> Result<Vec<DeviceId>, StoreError> {
    let group_id = state.group_id();
    let listed = state.paused_set()?;
    let before = GroupState::members(conn, group_id)?;
    let paused_before = paused::members(conn, group_id)?;
    let in_before = |user: &str| {
        before.iter().any(|m| m.username == user)
            || paused_before.iter().any(|(_, member)| member == user)
    };
    let mut wake = Vec::new();
    for removed in &accepted.removed {
        if accepted.paused.contains(&removed.device_id) {
            continue;
        }
        // A removed `@peer` device is woken by its own server, not here.
        if crate::store::records::device(conn, removed.device_id.as_slice())?.is_none() {
            continue;
        }
        let stays = before.iter().any(|m| {
            m.username == removed.username
                && (accepted.paused.contains(&m.device_id)
                    || !accepted.removed.iter().any(|r| r.device_id == m.device_id))
        }) || paused_before
            .iter()
            .any(|(id, member)| *member == removed.username && listed.get(id).is_some());
        if removed.username != caller.username
            && !stays
            && !inactivity::is_inactive(conn, &removed.device_id)?
        {
            wake.push(removed.device_id);
        }
    }
    if state.kind().is_named() {
        for added in &accepted.added {
            if !in_before(&added.username) {
                wake.push(added.device_id);
            }
        }
    }
    Ok(wake)
}

/// While a device is connected its queue may hold this many times `queue_cap`.
/// A device that comes back with a full queue is still reading it while new
/// messages arrive; with the plain cap the first of them would mark it
/// undeliverable again, and it would lose everything sent until its next connect.
/// The bound stays, for a device that is connected but never acknowledges.
const CONNECTED_QUEUE_FACTOR: usize = 2;

/// Whether `device_id`'s queue takes no further application message
/// (message-delivery: Per-device queues).
pub(crate) fn queue_is_full(
    conn: &Connection,
    ctx: &Context<'_>,
    device_id: &DeviceId,
) -> Result<bool, StoreError> {
    let queued = log::application_queue_len(conn, device_id)?;
    let cap = ctx.limits.queue_cap;
    Ok(queued >= cap
        && (queued >= cap.saturating_mul(CONNECTED_QUEUE_FACTOR)
            || !ctx.hub.is_connected(device_id)))
}

/// group-membership: Inactive devices are kept out; Liveness never ends a
/// membership. Marks `device_id` undeliverable: from now on no application
/// message is queued for it, in any group, until it connects again. What is
/// already queued stays until it is acknowledged or expires, commits and
/// proposals go on being queued, and its leaf stays in every tree. Nobody is
/// prompted: the device returns by itself, and admins see quiet devices in their
/// list (Admin is told when a member goes inactive).
pub(crate) fn mark_undeliverable(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    device_id: &DeviceId,
) -> Result<(), StoreError> {
    if inactivity::is_inactive(conn, device_id)? {
        return Ok(());
    }
    inactivity::mark(conn, device_id, ctx.now)?;
    tracing::info!(
        device = %crate::runtime::redact(device_id),
        queued = log::application_queue_len(conn, device_id)?,
        "marked a device undeliverable"
    );
    Ok(())
}

/// group-roster: Reconciler surfaces drift (change `roster-of-record`). For each
/// open lobby or named group, compares the roster of record with the MLS tree
/// and builds advisory frames to the admin's (and members' own) devices: a
/// `RejoinNotice` for each active member missing from the tree (anti-collapse),
/// a `RemovePrompt` for each non-revoked leaf that is not a roster member. The
/// group is unchanged; the server commits nothing, a person decides. DMs are
/// left out: a DM has no roster of record. Only `connected` devices are prompted,
/// each once per group epoch (group-membership: Advisory prompts are not
/// repeated), so a prompt is recorded only when it can be delivered.
pub(crate) fn reconcile_prompts(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    connected: &[DeviceId],
) -> Result<Vec<(DeviceId, pb::ServerFrame)>, StoreError> {
    let mut prompts = Vec::new();
    for row in group::open_groups(conn)? {
        if row.kind.is_dm() || row.kind.is_closed() {
            continue;
        }
        let drift = crate::membership::roster::reconcile(conn, &row.group_id)?;
        let helpers = inactivity::active_members(conn, &row.group_id)?;
        let admins = group::admin_usernames(conn, &row.group_id, ctx.server_id)?;
        for (device_id, frame_for) in drift
            .missing
            .iter()
            .map(|d| (d, true))
            .chain(drift.extra.iter().map(|d| (d, false)))
        {
            let Some(device) = crate::store::records::device(conn, device_id.as_slice())? else {
                continue;
            };
            let target = super::stream::device_ref(device_id, &device.username, ctx.server_id);
            let kind = if frame_for {
                prompts::Kind::Rejoin
            } else {
                prompts::Kind::Remove
            };
            for (helper, helper_user) in &helpers {
                if connected.contains(helper)
                    && super::stream::can_readd(
                        helper,
                        helper_user,
                        device_id,
                        &device.username,
                        &admins,
                        false,
                    )
                    && prompts::due(conn, helper, &row.group_id, device_id, kind, row.epoch)?
                {
                    let frame = if frame_for {
                        super::stream::rejoin_notice(&row.group_id, target.clone())
                    } else {
                        super::stream::remove_prompt(&row.group_id, target.clone())
                    };
                    prompts.push((*helper, frame));
                }
            }
        }
    }
    Ok(prompts)
}

/// Who may agree to add a paused device of `username` back into the open group
/// `row`: the group's admins and the user's own other devices, and in a DM either
/// user's (self-rejoin: Return setting, Return limit). A hidden game group follows
/// its parent.
fn may_add_back(
    conn: &Connection,
    ctx: &Context<'_>,
    row: &group::GroupRow,
    username: &str,
    device_id: &DeviceId,
) -> Result<Vec<DeviceId>, StoreError> {
    let governing = match &row.kind {
        GroupKind::Game {
            parent_group_id, ..
        } => group::row(conn, parent_group_id)?.unwrap_or_else(|| row.clone()),
        _ => row.clone(),
    };
    let admins = group::admin_usernames(conn, &governing.group_id, ctx.server_id)?;
    Ok(inactivity::active_members(conn, &row.group_id)?
        .into_iter()
        .filter(|(helper, helper_user)| {
            super::stream::can_readd(
                helper,
                helper_user,
                device_id,
                username,
                &admins,
                governing.kind.is_dm(),
            )
        })
        .map(|(helper, _)| helper)
        .collect())
}

/// The `RejoinNotice`s about the paused devices of `row` that asked to be added
/// back and may be announced now ([`paused::asking`]), only those in `only`, for
/// the helpers that are connected, each once per group epoch (group-membership:
/// Advisory prompts are not repeated).
pub(crate) fn asking_notices(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    row: &group::GroupRow,
    only: &[DeviceId],
) -> Result<Vec<(DeviceId, pb::ServerFrame)>, StoreError> {
    let mut notices = Vec::new();
    for (device_id, username) in asking(conn, ctx, row)? {
        if !only.contains(&device_id) {
            continue;
        }
        for helper in may_add_back(conn, ctx, row, &username, &device_id)? {
            if ctx.hub.is_connected(&helper) {
                notices.extend(
                    asking_notice(conn, ctx, row, &helper, &device_id, &username)?
                        .map(|frame| (helper, frame)),
                );
            }
        }
    }
    Ok(notices)
}

/// The same for one `helper` that just connected, about every device asking.
pub(crate) fn asking_notices_for(
    conn: &Connection,
    ctx: &Context<'_>,
    row: &group::GroupRow,
    helper: &DeviceId,
) -> Result<Vec<pb::ServerFrame>, StoreError> {
    let mut notices = Vec::new();
    for (device_id, username) in asking(conn, ctx, row)? {
        if may_add_back(conn, ctx, row, &username, &device_id)?.contains(helper) {
            notices.extend(asking_notice(
                conn, ctx, row, helper, &device_id, &username,
            )?);
        }
    }
    Ok(notices)
}

fn asking(
    conn: &Connection,
    ctx: &Context<'_>,
    row: &group::GroupRow,
) -> Result<Vec<(DeviceId, String)>, StoreError> {
    let parent = match &row.kind {
        GroupKind::Game {
            parent_group_id, ..
        } => Some(parent_group_id.as_slice()),
        _ => None,
    };
    paused::asking(
        conn,
        &row.group_id,
        parent,
        ctx.limits.pause_return_limit,
        ctx.now,
    )
}

fn asking_notice(
    conn: &Connection,
    ctx: &Context<'_>,
    row: &group::GroupRow,
    helper: &DeviceId,
    device_id: &DeviceId,
    username: &str,
) -> Result<Option<pb::ServerFrame>, StoreError> {
    let due = prompts::due(
        conn,
        helper,
        &row.group_id,
        device_id,
        prompts::Kind::Rejoin,
        row.epoch,
    )?;
    Ok(due.then(|| {
        super::stream::rejoin_notice(
            &row.group_id,
            super::stream::device_ref(device_id, username, ctx.server_id),
        )
    }))
}

/// Issues (or reissues) the server's external Remove of `device_id`'s leaf in the
/// current epoch of `state`'s group as a `PROPOSAL` envelope to every member of
/// that group.
fn propose_remove(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    state: &mut GroupState,
    device_id: &DeviceId,
) -> Result<Vec<DeviceId>, StoreError> {
    let Some(leaf) = state.leaf_of(conn, device_id)? else {
        return Ok(Vec::new());
    };
    let notify = issue_remove(conn, ctx, state, leaf)?;
    inactivity::set_proposed(conn, device_id, state.group_id(), state.epoch())?;
    Ok(notify)
}

/// Issues the server's external Remove of `leaf` in the current epoch and queues
/// it to the group's local members, undeliverable ones included (message-delivery:
/// Commit log), who are returned, and to the peers with members there
/// (server-federation: The home's own proposals reach its peers). The caller wakes
/// the peers' pumps after the commit.
fn issue_remove(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    state: &mut GroupState,
    leaf: u32,
) -> Result<Vec<DeviceId>, StoreError> {
    let proposal = state.issue_external_remove(leaf, ctx.keys)?;
    let mut msg_id = [0u8; MSG_ID_LEN];
    getrandom::fill(&mut msg_id)
        .map_err(|e| StoreError::Inconsistent(format!("no randomness for a msg_id: {e}")))?;
    let server_seq = log::next_seq(conn)?;
    log::insert_envelope(
        conn,
        &NewEnvelope {
            server_seq,
            group_id: state.group_id(),
            msg_id: &msg_id,
            sender: None,
            kind: Kind::Proposal,
            epoch: state.epoch(),
            ciphertext: &proposal,
            welcome: None,
            // A control envelope is never silent; the push gate excludes it by kind.
            silent: false,
            channel_id: None,
            accepted_at: ctx.now,
        },
    )?;
    let mut notify = Vec::new();
    for member in inactivity::commit_log_members(conn, state.group_id())? {
        log::insert_delivery(conn, &member, server_seq, false)?;
        notify.push(member);
    }
    forward_to_peers(
        conn,
        ctx.server_id,
        state.group_id(),
        &pb::Envelope {
            msg_id: msg_id.to_vec(),
            group_id: state.group_id().to_vec(),
            epoch: state.epoch(),
            kind: Kind::Proposal as i32,
            ciphertext: proposal,
            server_seq,
            accepted_at: Some(crate::runtime::clock::to_timestamp(ctx.now)),
            ..Default::default()
        },
        Kind::Proposal,
    )?;
    tracing::info!(
        leaf,
        epoch = state.epoch(),
        server_seq,
        "issued an external Remove proposal"
    );
    Ok(notify)
}

/// group-membership: Re-add into a DM or named group (change
/// `dm-welcome-recovery`). Issues the server's external Remove of `device_id`'s
/// leaf in `group_id` only — a DM or named group it is stuck out of — without
/// marking the device globally inactive, since it is active elsewhere (the lobby).
/// Returns the members that got the proposal.
pub(crate) fn propose_remove_in(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    group_id: &[u8],
    device_id: &DeviceId,
) -> Result<Vec<DeviceId>, StoreError> {
    let mut state = GroupState::load(conn, group_id)?
        .ok_or_else(|| StoreError::Inconsistent("re-add into a missing group".into()))?;
    let notify = propose_remove(conn, ctx, &mut state, device_id)?;
    state.save(conn)?;
    Ok(notify)
}

/// server-federation: A stuck peer member is added again. Issues the server's
/// external Remove of the `@peer` `device_id` at `leaf` in `group_id`, owed until a
/// commit includes it. Returns the members that got the proposal.
pub(crate) fn propose_peer_remove(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    group_id: &[u8],
    device_id: &DeviceId,
    leaf: u32,
) -> Result<Vec<DeviceId>, StoreError> {
    let mut state = GroupState::load(conn, group_id)?
        .ok_or_else(|| StoreError::Inconsistent("group row without state".into()))?;
    let notify = issue_remove(conn, ctx, &mut state, leaf)?;
    crate::federation::revocations::set_proposed(conn, device_id, group_id, state.epoch())?;
    state.save(conn)?;
    Ok(notify)
}

/// group-membership: Revoked devices leave every group. Issues the server's
/// external Remove of revoked `device_id`'s leaf in every open group it is still
/// in, at once — without marking it inactive (it never returns) — so the
/// remaining members commit it before, or together with, any Add of its user's
/// new device. [`reissue_removes`] repeats it in each new epoch until a commit
/// includes it. Returns the members that got a proposal.
pub(crate) fn propose_removes_of_revoked(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    device_id: &DeviceId,
) -> Result<Vec<DeviceId>, StoreError> {
    let mut notify = Vec::new();
    for row in group::groups_of(conn, device_id)? {
        let mut state = GroupState::load(conn, &row.group_id)?
            .ok_or_else(|| StoreError::Inconsistent("group row without state".into()))?;
        notify.extend(propose_remove(conn, ctx, &mut state, device_id)?);
        state.save(conn)?;
    }
    Ok(notify)
}

/// account-deletion: Deletion evicts the user from every group. Drops a revoked
/// `device_id`'s queued entries and issues the server's external Remove of its
/// (revoked) leaf in every group, owed to the remaining members
/// (group-membership: Revoked devices leave every group). The device is already
/// revoked, so this shrinks the tree legitimately — unlike inactivity, which only
/// marks a device undeliverable ([`mark_undeliverable`]).
pub(crate) fn evict_revoked(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    device_id: &DeviceId,
) -> Result<Vec<DeviceId>, StoreError> {
    log::delete_all_deliveries(conn, device_id)?;
    propose_removes_of_revoked(conn, ctx, device_id)
}

/// Reissues the server's Remove for every revoked device still in the
/// tree that has none for the current epoch. Persist `state` afterwards.
pub(crate) fn reissue_removes(
    conn: &Transaction<'_>,
    ctx: &Context<'_>,
    state: &mut GroupState,
) -> Result<Vec<DeviceId>, StoreError> {
    let mut notify = Vec::new();
    let group_id = state.group_id().to_vec();
    for device_id in inactivity::needing_proposal(conn, &group_id, state.epoch())? {
        notify.extend(propose_remove(conn, ctx, state, &device_id)?);
    }
    // server-federation: A peer's device revocation reaches the groups it homes.
    // A `@peer` device its owning server revoked is owed the same Remove.
    for (device_id, leaf) in
        crate::federation::revocations::needing_proposal(conn, &group_id, state.epoch())?
    {
        notify.extend(issue_remove(conn, ctx, state, leaf)?);
        crate::federation::revocations::set_proposed(conn, &device_id, &group_id, state.epoch())?;
    }
    Ok(notify)
}
