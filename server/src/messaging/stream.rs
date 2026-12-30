//! One `Connect` stream (wire-transport: Single persistent messaging stream;
//! Heartbeats; Protocol version negotiation).
//!
//! The stream task waits for `Hello`, registers with the [`Hub`] (ending an
//! older stream of the device with `ABORTED`), sends the connect-time notices
//! and the catch-up, then serves client frames and hub events until the
//! client leaves, the stream idles out or the hub closes it. Everything the
//! device receives comes from its stored deliveries, read in `server_seq`
//! order after the last one this stream sent, so catch-up and live traffic
//! are one ordered sequence (message-delivery: Ordered delivery and
//! catch-up).
//!
//! [`Hub`]: super::Hub

use std::time::Duration;

use protocol::device_identity::DeviceId;
use protocol::key_directory::KEY_PACKAGES_LOW_WATER_MARK;
use protocol::wire_transport::SUPPORTED_PROTOCOL_VERSIONS;
use tokio::sync::{mpsc, watch};
use tonic::{Status, Streaming};

use super::hub::Event;
use super::log;
use super::write::{self, Context, Outcome};
use crate::auth::Caller;
use crate::dms;
use crate::membership::{group, inactivity, joins, paused, prompts, proof, upkeep};
use crate::pb;
use crate::pb::client_frame::Frame as In;
use crate::pb::envelope::Kind;
use crate::pb::server_frame::Frame as Out;
use crate::runtime::State;
use crate::runtime::clock::to_timestamp;
use crate::store::{StoreError, records};

/// How often a stream checks the clock for the idle timeout. The deadline
/// itself is read from the injectable clock (design D7), so tests can move
/// past it without waiting 90 seconds.
pub const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// Entries read from the database per batch.
const DELIVERY_BATCH: usize = 128;

pub(crate) type Outgoing = mpsc::Sender<Result<pb::ServerFrame, Status>>;

fn frame(frame: Out) -> pb::ServerFrame {
    pb::ServerFrame { frame: Some(frame) }
}

/// The stream ended; the reason was already sent or the client is gone.
struct Ended;

/// What handling a client send resolved to: ordered here, or relayed to the
/// group's home server (server-federation D4).
enum SendStep {
    /// The group is homed by a peer; the send was enqueued to that home's durable
    /// to-home outbox in the ordering transaction, and its pump woken.
    Forward { home: String },
    /// The group is homed here; the local ordering outcome.
    Submitted(Box<Outcome>),
}

struct Session {
    state: State,
    caller: Caller,
    out: Outgoing,
    /// The highest `server_seq` sent on this stream.
    sent_up_to: u64,
    /// The `Hello.protocol_version` this stream negotiated (manual-presence:
    /// presence frames are gated to version 4+).
    protocol_version: u32,
}

impl Session {
    async fn send(&self, frame: pb::ServerFrame) -> Result<(), Ended> {
        self.out.send(Ok(frame)).await.map_err(|_| Ended)
    }

    async fn fail(&self, status: Status) -> Ended {
        let _ = self.out.send(Err(status)).await;
        Ended
    }

    async fn store<R, F>(&self, job: F) -> Result<R, Ended>
    where
        R: Send + 'static,
        F: FnOnce(&mut rusqlite::Connection) -> Result<R, StoreError> + Send + 'static,
    {
        match self.state.store.call(job).await {
            Ok(value) => Ok(value),
            Err(error) => Err(self.fail(Status::from(error)).await),
        }
    }

    /// Sends every stored entry after `sent_up_to`, in order.
    async fn deliver_pending(&mut self) -> Result<(), Ended> {
        self.deliver_below(u64::MAX).await
    }

    /// Sends every stored entry after `sent_up_to` and below `below`, in
    /// order.
    async fn deliver_below(&mut self, below: u64) -> Result<(), Ended> {
        loop {
            let device_id = self.caller.device_id;
            let after = self.sent_up_to;
            let server_id = self.state.config.server_id.clone();
            let batch = self
                .store(move |conn| {
                    log::pending(conn, &server_id, &device_id, after, below, DELIVERY_BATCH)
                })
                .await?;
            let full = batch.len() == DELIVERY_BATCH;
            for (seq, envelope) in batch {
                self.send(frame(Out::Envelope(envelope))).await?;
                self.sent_up_to = seq;
            }
            if !full {
                return Ok(());
            }
        }
    }

    /// Connect-time work: presence, the cursor, and the notices this device
    /// is owed; also tells the devices that can re-add it that it is back.
    async fn on_connect(&mut self) -> Result<(), Ended> {
        let caller = self.caller.clone();
        let now = self.state.clock.now();
        let server_id = self.state.config.server_id.clone();
        let protocol_version = self.protocol_version;
        let keys = self.state.keys.clone();
        let limits = self.state.config.limits;
        let referee = self.state.config.game.referee.clone();
        let hub = self.state.hub.clone();
        let info = self
            .store(move |conn| {
                let tx = conn.transaction()?;
                let ctx = Context {
                    server_id: &server_id,
                    keys: &keys,
                    now,
                    limits,
                    referee: referee.as_deref(),
                    hub: &hub,
                };
                let info = connect_info(&tx, &ctx, &caller, protocol_version)?;
                tx.commit()?;
                Ok(info)
            })
            .await?;
        self.sent_up_to = info.cursor;
        for frame in info.frames {
            self.send(frame).await?;
        }
        for newcomer in info.offerable {
            let told = info.told_of_waiting.then_some(self.caller.device_id);
            proof::start_offer(&self.state, newcomer, told);
        }
        if !info.gaps_sent.is_empty() {
            let device_id = self.caller.device_id;
            let groups = info.gaps_sent;
            self.store(move |conn| {
                for group_id in &groups {
                    log::clear_gap(conn, &device_id, group_id)?;
                }
                Ok(())
            })
            .await?;
        }
        Ok(())
    }

    async fn on_frame(&mut self, frame: pb::ClientFrame) -> Result<(), Ended> {
        match frame.frame {
            Some(In::Heartbeat(_)) => {
                self.send(self::frame(Out::Heartbeat(pb::Heartbeat {})))
                    .await
            }
            Some(In::Hello(_)) => Err(self
                .fail(Status::invalid_argument("Hello is only the first frame"))
                .await),
            Some(In::Ack(ack)) => self.on_ack(ack).await,
            Some(In::Envelope(envelope)) => self.on_envelope(envelope).await,
            Some(In::SetPresence(set)) => self.on_set_presence(set).await,
            Some(In::HistoryRequest(req)) => self.on_history_request(req).await,
            Some(In::HistoryBundle(bundle)) => self.on_history_bundle(bundle).await,
            Some(In::ReadStateRequest(req)) => {
                self.on_read_state_request(req);
                Ok(())
            }
            Some(In::ReadStateUpdate(update)) => {
                self.on_read_state_update(update);
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// device-history-sync: A joining device requests history for groups it
    /// lacks. The server relays the request, filling `requester` from the
    /// authenticated stream, to the caller's own other connected devices only —
    /// never to another user, never fanned out to the group. It holds nothing; a
    /// device still lacking history re-sends on its next connect.
    async fn on_history_request(&mut self, mut req: pb::HistoryRequest) -> Result<(), Ended> {
        let server_id = self.state.config.server_id.clone();
        req.requester = Some(device_ref(
            &self.caller.device_id,
            &self.caller.username,
            &server_id,
        ));
        let out = frame(Out::HistoryRequest(req));
        for (device, username) in self.state.hub.connected() {
            if username == self.caller.username && device != self.caller.device_id {
                self.state.hub.send_frame(&device, out.clone());
            }
        }
        Ok(())
    }

    /// device-history-sync: An online source device serves a bounded E2EE bundle.
    /// The server routes the sealed bundle (opaque ciphertext) to the one
    /// `recipient` device, and only when that device is another *connected* device
    /// of the caller's own user — so a bundle can never be addressed across users.
    /// It fills `source` from the authenticated stream and retains nothing; if the
    /// recipient is not connected the bundle is dropped and the joiner re-requests.
    async fn on_history_bundle(&mut self, mut bundle: pb::HistoryBundle) -> Result<(), Ended> {
        let Some(recipient): Option<DeviceId> = bundle
            .recipient
            .as_ref()
            .and_then(|r| r.device_id.as_slice().try_into().ok())
        else {
            return Ok(());
        };
        let same_user = self
            .state
            .hub
            .connected()
            .into_iter()
            .any(|(device, username)| device == recipient && username == self.caller.username);
        if !same_user {
            return Ok(());
        }
        let server_id = self.state.config.server_id.clone();
        bundle.source = Some(device_ref(
            &self.caller.device_id,
            &self.caller.username,
            &server_id,
        ));
        self.state
            .hub
            .send_frame(&recipient, frame(Out::HistoryBundle(bundle)));
        Ok(())
    }

    /// read-state-sync: A device catches up when it next overlaps with an own
    /// device. Relays the request, `requester` filled from the authenticated
    /// stream, to the caller's own other connected devices only, as for a
    /// `HistoryRequest`. It holds nothing and reads no read position.
    fn on_read_state_request(&self, mut req: pb::ReadStateRequest) {
        req.requester = Some(device_ref(
            &self.caller.device_id,
            &self.caller.username,
            &self.state.config.server_id,
        ));
        let out = frame(Out::ReadStateRequest(req));
        let mut relayed = 0usize;
        for (device, username) in self.state.hub.connected() {
            if username == self.caller.username && device != self.caller.device_id {
                self.state.hub.send_frame(&device, out.clone());
                relayed += 1;
            }
        }
        tracing::debug!(relayed, "relayed a read-state request");
    }

    /// read-state-sync: Read state converges across a user's devices. Routes
    /// the sealed update (opaque ciphertext) to the one `recipient` device, and
    /// only when that device is another connected device of the caller's own
    /// user; fills `source` from the authenticated stream and retains nothing.
    /// An update for anyone else, or for a device not connected, is dropped.
    fn on_read_state_update(&self, mut update: pb::ReadStateUpdate) {
        let Some(recipient): Option<DeviceId> = update
            .recipient
            .as_ref()
            .and_then(|r| r.device_id.as_slice().try_into().ok())
        else {
            return;
        };
        let own_other_device = recipient != self.caller.device_id
            && self
                .state
                .hub
                .connected()
                .into_iter()
                .any(|(device, username)| device == recipient && username == self.caller.username);
        if !own_other_device {
            return;
        }
        update.source = Some(device_ref(
            &self.caller.device_id,
            &self.caller.username,
            &self.state.config.server_id,
        ));
        tracing::debug!(bytes = update.sealed.len(), "relayed a read-state update");
        self.state
            .hub
            .send_frame(&recipient, frame(Out::ReadStateUpdate(update)));
    }

    /// manual-presence: Setting your status; Broadcasting a status change. Stores
    /// the caller's user's manual flag (ignoring `UNSPECIFIED`), then sends a
    /// `PresenceUpdate` to every connected v4+ device of every other user who
    /// shares a conversation with the caller, and to the caller's own v4+ devices
    /// so they converge too (own-device-presence). The server sets the flag from
    /// nothing but this frame and never derives it from any other signal.
    async fn on_set_presence(&mut self, set: pb::SetPresence) -> Result<(), Ended> {
        let Some(status) = protocol::presence::Presence::from_wire(set.status) else {
            // UNSPECIFIED or an unknown value: the server stores nothing.
            return Ok(());
        };
        let username = self.caller.username.clone();
        let server_id = self.state.config.server_id.clone();
        let now = self.state.clock.now();
        let stored = self
            .store(move |conn| crate::presence::set(conn, &username, status, now))
            .await?;
        // The set of other users who may see this change (D1), plus the caller's
        // own user, so the caller's own other devices converge too
        // (own-device-presence). Broadcasting to the caller's own user also
        // reaches the sending device; that echo carries the server's `updated_at`,
        // which the sender uses to stamp its own stored value.
        let username = self.caller.username.clone();
        let mut recipients = self
            .store(move |conn| crate::presence::co_member_usernames(conn, &username))
            .await?;
        recipients.insert(self.caller.username.clone());
        let frame = crate::presence::update_frame(&self.caller.username, &server_id, stored);
        self.state.hub.broadcast_presence(&recipients, &frame);
        tracing::info!(status = set.status, "set a manual presence flag");
        Ok(())
    }

    /// message-delivery: Acknowledgement. Cumulative, and never beyond what
    /// this stream sent, so a client cannot drop entries it was never given.
    async fn on_ack(&mut self, ack: pb::Ack) -> Result<(), Ended> {
        let device_id = self.caller.device_id;
        let upto = ack.server_seq.min(self.sent_up_to);
        self.store(move |conn| {
            let tx = conn.transaction()?;
            // direct-messages: DM closed on user removal. `server_seq` 0
            // acknowledges the `DmClosed` of that group.
            if ack.server_seq == 0 {
                dms::ack_closed(&tx, &device_id, &ack.group_id)?;
                tx.commit()?;
                return Ok(());
            }
            // server-federation: A peer-homed group's envelopes are acknowledged.
            if group::row(&tx, &ack.group_id)?.is_some()
                || crate::federation::homes::home_of(&tx, &ack.group_id)?.is_some()
            {
                log::ack(&tx, &device_id, upto)?;
                tx.commit()?;
            }
            Ok(())
        })
        .await
    }

    async fn on_envelope(&mut self, envelope: pb::Envelope) -> Result<(), Ended> {
        let msg_id = envelope.msg_id.clone();
        let group_id = envelope.group_id.clone();
        let precheck = write::precheck(&envelope);
        let is_commit = matches!(precheck, Ok(Kind::Commit));
        let outcome = match precheck {
            Err(reason) => Outcome::Rejected {
                reason,
                current_epoch: 0,
            },
            Ok(kind) => {
                let caller = self.caller.clone();
                let keys = self.state.keys.clone();
                let server_id = self.state.config.server_id.clone();
                let now = self.state.clock.now();
                let limits = self.state.config.limits;
                let referee = self.state.config.game.referee.clone();
                let hub = self.state.hub.clone();
                let gid = group_id.clone();
                let step = self
                    .store(move |conn| {
                        let mut envelope = envelope;
                        let tx = conn.transaction()?;
                        // server-federation (D4): an application message for a
                        // group a peer homes is relayed to that home to be
                        // ordered, not ordered here; the home's ordered copy
                        // comes back and resolves the send. Only application
                        // messages are relayed for a @peer member; the home
                        // drives its own group's commits.
                        if let Some(home) = crate::federation::homes::home_of(&tx, &gid)? {
                            match kind {
                                Kind::Application => {
                                    // The client leaves `sender` unset (the server
                                    // knows it from the authenticated stream);
                                    // stamp it so the home can attribute the
                                    // forwarded send to this @peer member (D5).
                                    // Never trust a client-set sender.
                                    envelope.sender = Some(pb::DeviceRef {
                                        user_id: Some(pb::UserId {
                                            username: caller.username.clone(),
                                            server_id: server_id.clone(),
                                        }),
                                        device_id: caller.device_id.to_vec(),
                                    });
                                    let msg_id = envelope.msg_id.clone();
                                    let frame = crate::federation::forward::to_home_frame(
                                        &gid, envelope,
                                    );
                                    // H2: enqueue durably in this transaction so a
                                    // full or down link never drops the relay; the
                                    // home-link pump drains it with back-pressure
                                    // and a reconnect re-sends it.
                                    crate::federation::outbox::enqueue_to_home(
                                        &tx,
                                        &home,
                                        &gid,
                                        &msg_id,
                                        &pb::LinkFrame {
                                            frame: Some(
                                                pb::link_frame::Frame::ForwardToHome(frame),
                                            ),
                                        },
                                    )?;
                                    tx.commit()?;
                                    return Ok(SendStep::Forward { home });
                                }
                                // server-federation (L4/D17): a local member's
                                // commit or proposal in a peer-homed group has no
                                // path here — the home drives a shared group's
                                // commits (D3). Reject it cleanly instead of the
                                // opaque "unknown group" MALFORMED that `submit`
                                // would return for a group with no local state.
                                Kind::Commit | Kind::Proposal => {
                                    tracing::debug!(
                                        home_server_id = %home,
                                        "commit/proposal in a peer-homed group is not ordered here; rejected"
                                    );
                                    return Ok(SendStep::Submitted(Box::new(Outcome::Rejected {
                                        reason: pb::RejectionReason::PolicyViolation,
                                        current_epoch: 0,
                                    })));
                                }
                                Kind::Welcome | Kind::Unspecified => {}
                            }
                        }
                        let ctx = Context {
                            server_id: &server_id,
                            keys: &keys,
                            now,
                            limits,
                            referee: referee.as_deref(),
                            hub: &hub,
                        };
                        let outcome = write::submit(&tx, &ctx, &caller, &envelope, kind)?;
                        if matches!(outcome, Outcome::Accepted { .. }) {
                            tx.commit()?;
                        }
                        Ok(SendStep::Submitted(Box::new(outcome)))
                    })
                    .await?;
                match step {
                    SendStep::Forward { home } => {
                        // No SendResult now: the forwarder does not order or
                        // reject; the ordered copy returns via ForwardFromHome
                        // and resolves the send (matched by msg_id). Wake the
                        // home-link pump to drain the just-enqueued relay.
                        self.state.federation_links.wake(&home);
                        return Ok(());
                    }
                    SendStep::Submitted(outcome) => *outcome,
                }
            }
        };
        let result = match outcome {
            Outcome::Accepted {
                server_seq,
                accepted_at,
                notify,
                notices,
                own_access,
                forward_peers,
            } => {
                tracing::debug!(
                    server_seq,
                    recipients = notify.len(),
                    "accepted an envelope"
                );
                super::notify_in(
                    &self.state,
                    notify,
                    Some(group_id),
                    crate::push::PingClass::Message,
                );
                super::notify_own_access(&self.state, own_access);
                // server-federation (D3/D8, H2): the ordered ForwardFromHome frames
                // were written to each peer's durable outbox in the transaction;
                // wake their pumps to drain them in server_seq order.
                crate::federation::forward::dispatch_from_home(&self.state, forward_peers);
                for (device, notice) in notices {
                    self.state.hub.send_frame(&device, notice);
                }
                // message-delivery: Ordered delivery and catch-up. The
                // committer reads every entry sequenced before its commit
                // (in the old epoch) before it learns the commit was
                // accepted and merges it.
                if is_commit {
                    self.deliver_below(server_seq).await?;
                }
                pb::send_result::Result::Accepted(pb::send_result::Accepted {
                    server_seq,
                    accepted_at: Some(to_timestamp(accepted_at)),
                })
            }
            Outcome::Rejected {
                reason,
                current_epoch,
            } => {
                tracing::debug!(reason = reason.as_str_name(), "rejected an envelope");
                pb::send_result::Result::Rejected(pb::send_result::Rejected {
                    reason: reason as i32,
                    current_epoch,
                })
            }
        };
        self.send(frame(Out::SendResult(pb::SendResult {
            msg_id,
            result: Some(result),
        })))
        .await
    }

    fn idle(&self, last_frame: std::time::SystemTime) -> bool {
        self.state
            .clock
            .now()
            .duration_since(last_frame)
            .is_ok_and(|idle| idle >= self.state.config.limits.stream_idle_timeout)
    }
}

fn idle_status() -> Status {
    Status::unavailable("no frame received for 90 seconds")
}

/// What a device is owed when it connects.
struct ConnectInfo {
    cursor: u64,
    frames: Vec<pb::ServerFrame>,
    /// The groups whose gap notice `frames` carries.
    gaps_sent: Vec<Vec<u8>>,
    /// The newcomers this device, now connected, could let in.
    offerable: Vec<DeviceId>,
    /// Whether `frames` already carries a notice about each of them.
    told_of_waiting: bool,
}

pub(crate) fn device_ref(device_id: &DeviceId, username: &str, server_id: &str) -> pb::DeviceRef {
    pb::DeviceRef {
        user_id: Some(pb::UserId {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
        }),
        device_id: device_id.to_vec(),
    }
}

pub(crate) fn rejoin_notice(group_id: &[u8], device: pb::DeviceRef) -> pb::ServerFrame {
    frame(Out::RejoinNotice(pb::RejoinNotice {
        group_id: group_id.to_vec(),
        device: Some(device),
    }))
}

/// group-roster: Reconciler surfaces drift (change `roster-of-record`). An
/// advisory prompt to remove a non-revoked leaf that is not a roster member.
pub(crate) fn remove_prompt(group_id: &[u8], device: pb::DeviceRef) -> pb::ServerFrame {
    frame(Out::RemovePrompt(pb::RemovePrompt {
        group_id: group_id.to_vec(),
        device: Some(device),
    }))
}

/// Whether `helper` (of `helper_user`) may re-add a device of `user`: one of
/// the user's own other devices, or a device of a user in the group's admin set
/// `admins` (group-membership: Automatic re-add; admin-roles).
pub(crate) fn can_readd(
    helper: &DeviceId,
    helper_user: &str,
    device: &DeviceId,
    user: &str,
    admins: &[String],
    is_dm: bool,
) -> bool {
    // In a DM either member may re-add the other's stuck device (DM commit
    // authority: a member Adds either user's devices and commits a server Remove;
    // change `dm-welcome-recovery`). In the lobby and named groups it is the user's
    // own device or an admin.
    helper != device
        && (is_dm || helper_user == user || admins.iter().any(|admin| admin == helper_user))
}

fn connect_info(
    conn: &rusqlite::Connection,
    ctx: &Context<'_>,
    caller: &Caller,
    protocol_version: u32,
) -> Result<ConnectInfo, StoreError> {
    let (server_id, now) = (ctx.server_id, ctx.now);
    let device_id = caller.device_id;
    inactivity::touch(conn, &device_id, now)?;
    log::clear_alerted(conn, &device_id)?;
    let cursor = log::cursor(conn, &device_id)?;
    let mut frames = Vec::new();
    let mut gaps_sent = Vec::new();
    let mut offerable = Vec::new();
    let mut told_of_waiting = false;
    if let Some((group_id, lobby_epoch)) = log::group_row(conn)? {
        let inactive = inactivity::get(conn, &device_id)?;
        // A re-add committed while the device was away already made it active
        // again; it is owed the notice all the same. That period came first.
        let missed_since = inactivity::take_missed_notice(conn, &device_id)?
            .or(inactive.as_ref().map(|inactive| inactive.missed_since));
        if let Some(missed_since) = missed_since {
            // It was undeliverable while away. Liveness never ends a membership,
            // so it never left: tell it once it was unreachable and since when
            // (per group and DM), then — if it only went quiet — clear the mark
            // so the server queues for it again and it resumes as a full member.
            // A device that explicitly asked to be re-added (returned_at set, a
            // wedged device: Re-add into a DM or named group) stays marked until
            // a human commits its Add; it is not silently made deliverable.
            let removed = |group_id: &[u8]| {
                frame(Out::RemovedNotice(pb::RemovedNotice {
                    group_id: group_id.to_vec(),
                    missed_since: Some(to_timestamp(missed_since)),
                }))
            };
            frames.push(removed(&group_id));
            for dm in group::open_dms(conn)? {
                if let group::GroupKind::Dm { users, .. } = &dm.kind
                    && (users.0 == caller.username || users.1 == caller.username)
                {
                    frames.push(removed(&dm.group_id));
                }
            }
            if inactive.is_some_and(|inactive| inactive.returned_at.is_none()) {
                inactivity::clear(conn, &device_id, now)?;
            }
        }
        if inactivity::active_members(conn, &group_id)?
            .iter()
            .any(|(id, _)| *id == device_id)
        {
            // group-membership: Automatic add of new users. A lobby admin's
            // member device hears about every device still waiting for its
            // first add.
            let lobby_admins = group::admin_usernames(conn, &group_id, server_id)?;
            offerable = proof::offerable(conn)?;
            if lobby_admins.contains(&caller.username) {
                told_of_waiting = true;
                for (waiting, user) in joins::waiting(conn)? {
                    frames.push(joins::lobby_notice(
                        conn, &group_id, &waiting, &user, server_id,
                    )?);
                }
            }
            // channels: Everyone is in the channels group; its admins add.
            frames.extend(crate::channels::notices_for(conn, &device_id, server_id)?);
            // group-membership: Re-add into a DM or named group. A lobby member
            // that asked to be added again while this device was away. Once per
            // lobby epoch (Advisory prompts are not repeated). A member that is
            // only undeliverable raises nothing (Inactive devices are kept out).
            for (waiting, user) in inactivity::asked_for_readd(conn, &group_id)? {
                if can_readd(
                    &device_id,
                    &caller.username,
                    &waiting,
                    &user,
                    &lobby_admins,
                    false,
                ) && prompts::due(
                    conn,
                    &device_id,
                    &group_id,
                    &waiting,
                    prompts::Kind::Rejoin,
                    lobby_epoch,
                )? {
                    frames.push(rejoin_notice(
                        &group_id,
                        device_ref(&waiting, &user, server_id),
                    ));
                }
            }
            // direct-messages: DM members kept complete. The devices its DMs
            // still need.
            frames.extend(joins::dm_notices_for(conn, &device_id, server_id)?);
            // group-membership: Re-add into a DM or named group. A device that
            // asked to be re-added while nobody who could add it was online is
            // re-prompted now: for each group this device may re-add into, every
            // member there awaiting re-add is surfaced again, so the ask is not
            // lost when the confirming device was offline at the time — once per
            // group epoch, not on every connect (Advisory prompts are not repeated).
            for row in group::groups_of(conn, &device_id)? {
                if row.kind.is_closed() {
                    continue;
                }
                let is_dm = row.kind.is_dm();
                let admins = group::admin_usernames(conn, &row.group_id, server_id)?;
                for (waiting, user) in inactivity::awaiting_readd(conn, &row.group_id)? {
                    if can_readd(
                        &device_id,
                        &caller.username,
                        &waiting,
                        &user,
                        &admins,
                        is_dm,
                    ) && prompts::due(
                        conn,
                        &device_id,
                        &row.group_id,
                        &waiting,
                        prompts::Kind::Rejoin,
                        row.epoch,
                    )? {
                        frames.push(rejoin_notice(
                            &row.group_id,
                            device_ref(&waiting, &user, server_id),
                        ));
                    }
                }
                // self-rejoin: Return setting, Return limit. A paused device that
                // asked while this helper was away.
                frames.extend(write::asking_notices_for(conn, ctx, &row, &device_id)?);
            }
        }
        // self-rejoin: A device returns without help. A device that stayed away past
        // `commit_log_ttl` no longer gets the commit that paused it, so it hears of
        // the pause here, on every connect until it is back. No `missed_since`: that
        // is told once, above.
        for group_id in paused::groups_of(conn, &device_id)? {
            if !log::has_queued_commit(conn, &device_id, &group_id)? {
                frames.push(frame(Out::RemovedNotice(pb::RemovedNotice {
                    group_id,
                    missed_since: None,
                })));
            }
        }
        for (group_id, at) in log::gaps(conn, &device_id)? {
            frames.push(frame(Out::GapNotice(pb::GapNotice {
                group_id: group_id.clone(),
                newest_expired_at: Some(to_timestamp(at)),
            })));
            gaps_sent.push(group_id);
        }
        // direct-messages: DM closed on user removal, until acknowledged.
        frames.extend(dms::closed_notices(conn, &device_id)?);
        // message-deletion: Removed-conversation sync. The caller's user's own set.
        frames.extend(dms::removed_frames(conn, &caller.username)?);
        // notification-prefs: Mute preference sync. One snapshot of the caller's
        // user's own mute set, after the close notices and the removed set.
        frames.push(crate::prefs::mute_frame(conn, &caller.username)?);
    }
    // manual-presence: Status snapshot on connect (D1, D7). One `PresenceUpdate`
    // per user this user may see, before live traffic, so every visible avatar's
    // dot renders at once. Only a stream that negotiated version 4+ receives it;
    // an older client would ignore the unknown frame anyway.
    if protocol_version >= protocol::wire_transport::PRESENCE_MIN_PROTOCOL_VERSION {
        frames.extend(crate::presence::snapshot_frames(
            conn,
            &caller.username,
            server_id,
        )?);
    }
    // device-pause: A quiet device is paused. What this device is asked to commit
    // in each of its groups; a stream below version 7 does not know the frame.
    if protocol_version >= protocol::wire_transport::MEMBERSHIP_UPKEEP_MIN_PROTOCOL_VERSION {
        for row in group::groups_of(conn, &device_id)? {
            if upkeep::helpers(conn, &row.group_id)?.contains(&device_id) {
                frames.extend(upkeep::owed(conn, &ctx.commit(), &row)?);
            }
        }
    }
    // key-directory: Replenishment signal, for a count that dropped while
    // the device was away.
    let remaining = records::one_time_key_packages(conn, &device_id)?;
    if usize::try_from(remaining).unwrap_or(usize::MAX) < KEY_PACKAGES_LOW_WATER_MARK {
        frames.push(frame(Out::LowKeyPackages(pb::LowKeyPackages { remaining })));
    }
    Ok(ConnectInfo {
        cursor,
        frames,
        gaps_sent,
        offerable,
        told_of_waiting,
    })
}

/// Runs one `Connect` stream until it ends.
pub(crate) async fn run(
    state: State,
    caller: Caller,
    mut inbound: Streaming<pb::ClientFrame>,
    out: Outgoing,
) {
    let opened_at = std::time::Instant::now();
    let mut session = Session {
        state,
        caller,
        out,
        sent_up_to: 0,
        protocol_version: 0,
    };
    let mut tick = tokio::time::interval(IDLE_CHECK_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_frame = session.state.clock.now();
    let mut stopping = session.state.hub.stopping();

    // wire-transport: Protocol version negotiation.
    let hello = loop {
        tokio::select! {
            message = inbound.message() => break message,
            _ = tick.tick() => {
                if session.idle(last_frame) {
                    session.fail(idle_status()).await;
                    return;
                }
            }
            () = session.out.closed() => return,
            () = stopped(&mut stopping) => {
                session.fail(stopping_status()).await;
                return;
            }
        }
    };
    match hello {
        Ok(Some(pb::ClientFrame {
            frame: Some(In::Hello(hello)),
        })) if SUPPORTED_PROTOCOL_VERSIONS.contains(&hello.protocol_version) => {
            session.protocol_version = hello.protocol_version;
        }
        Ok(Some(pb::ClientFrame {
            frame: Some(In::Hello(hello)),
        })) => {
            session
                .fail(Status::failed_precondition(format!(
                    "protocol version {} is not supported; supported versions: {:?}",
                    hello.protocol_version, SUPPORTED_PROTOCOL_VERSIONS
                )))
                .await;
            return;
        }
        Ok(Some(_)) => {
            session
                .fail(Status::invalid_argument("the first frame must be Hello"))
                .await;
            return;
        }
        Ok(None) | Err(_) => return,
    }
    last_frame = session.state.clock.now();

    let device_id = session.caller.device_id;
    let (stream_id, mut events, reopens) = session.state.hub.register(
        device_id,
        &session.caller.username,
        session.protocol_version,
    );
    // relay-privacy-logging: Connection metrics — one event per stream open,
    // the device id redacted.
    tracing::info!(
        device = %crate::runtime::redact(&device_id),
        open_ms = opened_at.elapsed().as_millis() as u64,
        reopens,
        active_streams = session.state.hub.active(),
        "stream open"
    );
    let _ = serve(
        &mut session,
        &mut inbound,
        &mut events,
        &mut tick,
        &mut stopping,
        last_frame,
    )
    .await;
    session.state.hub.unregister(&device_id, stream_id);
    // The device was connected until now (group-membership: Inactive devices
    // are kept out).
    let now = session.state.clock.now();
    let _ = session
        .state
        .store
        .call(move |conn| inactivity::touch(conn, &device_id, now))
        .await;
    // notification-reliability: Re-ping on stream loss with a backlog. The
    // stream closed or idled out; if the device still has undelivered entries
    // (queued while this stream was open but dead, or never acked), wake it so
    // the backlog is not left unpinged. This delivers a pending message, so it is
    // a `Message`-class ping (the inner gate still requires a notifiable backlog);
    // `notify` skips a device that reconnected meanwhile and applies the
    // per-device message interval. Opening the stream cleared the alerted mark,
    // so an iPhone is alerted once more for what this stream did not deliver.
    let had_backlog = session
        .state
        .store
        .call(move |conn| log::has_backlog(conn, &device_id))
        .await
        .unwrap_or(false);
    if had_backlog {
        super::notify(
            &session.state,
            vec![device_id],
            crate::push::PingClass::Message,
        );
    }
    tracing::debug!(device = %crate::runtime::redact(&device_id), "stream closed");
}

async fn serve(
    session: &mut Session,
    inbound: &mut Streaming<pb::ClientFrame>,
    events: &mut mpsc::UnboundedReceiver<Event>,
    tick: &mut tokio::time::Interval,
    stopping: &mut watch::Receiver<bool>,
    mut last_frame: std::time::SystemTime,
) -> Result<(), Ended> {
    session.on_connect().await?;
    session.deliver_pending().await?;
    loop {
        tokio::select! {
            message = inbound.message() => match message {
                Ok(Some(frame)) => {
                    last_frame = session.state.clock.now();
                    session.on_frame(frame).await?;
                }
                Ok(None) | Err(_) => return Ok(()),
            },
            event = events.recv() => match event {
                Some(Event::Wake) => session.deliver_pending().await?,
                Some(Event::Frame(frame)) => session.send(*frame).await?,
                Some(Event::Close(status)) => return Err(session.fail(status).await),
                None => return Ok(()),
            },
            _ = tick.tick() => {
                if session.idle(last_frame) {
                    return Err(session.fail(idle_status()).await);
                }
            }
            () = session.out.closed() => return Ok(()),
            // Polled only between frames: a frame in progress (an envelope
            // being accepted) finishes first (server-runtime: Graceful stop).
            () = stopped(stopping) => return Err(session.fail(stopping_status()).await),
        }
    }
}

/// Completes once the server is stopping.
async fn stopped(stopping: &mut watch::Receiver<bool>) {
    // An error means the hub is gone, which also means stopping.
    let _ = stopping.wait_for(|stop| *stop).await;
}

fn stopping_status() -> Status {
    Status::unavailable("the server is stopping; reconnect later")
}
