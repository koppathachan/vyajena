//! server-federation: F1 forwarding over an established link (D3, D4, D8, change
//! `server-federation`). The home server owns a shared group's order; it pushes
//! each ordered envelope to every peer that has members in the group
//! (`ForwardFromHome`), and the forwarder admits them in `server_seq` order,
//! re-sequences them under its own local order, queues them to its own users and
//! wakes them. This module is the forwarder's receive side; the home's dispatch
//! side pushes frames through [`crate::federation::registry`].

use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use protocol::server_federation::{ForwardAdmit, HomeSequenceCursor, vouch_accepted};

use super::{cursors, envelope_senders, homes, members};
use crate::auth::Caller;
use crate::messaging::log::{self, NewEnvelope};
use crate::messaging::write;
use crate::pb;
use crate::runtime::State;
use crate::store::StoreError;
use crate::store::records::device_id_from;

/// Admits a `ForwardFromHome` on the forwarder: deduplicates by the home's
/// `server_seq` against the delivery cursor (D8), re-sequences the envelope under
/// a local `server_seq`, queues it to the named recipient devices — the
/// forwarder's own users (D9) — and advances the cursor. Returns the devices to
/// wake (empty on a duplicate) and the cumulative mark to acknowledge to the home
/// (H2). Runs in `tx`; the caller wakes and acks after commit.
pub(crate) fn receive_from_home(
    tx: &rusqlite::Transaction<'_>,
    ctx: &write::Context<'_>,
    home_server_id: &str,
    group_id: &[u8],
    envelope: &pb::Envelope,
    recipients: &[pb::DeviceRef],
) -> Result<Received, StoreError> {
    let now = ctx.now;
    let home_seq = envelope.server_seq;
    let mut cursor = match cursors::delivered_through(tx, home_server_id, group_id)? {
        Some(mark) => HomeSequenceCursor::resuming_from(mark),
        None => HomeSequenceCursor::new(),
    };
    // The mark to acknowledge even when nothing new is queued (a duplicate or a
    // dropped frame): re-acking a lost ack lets the home prune (H2).
    let persisted = cursor.delivered_through();
    if cursor.admit(home_seq) == ForwardAdmit::Duplicate {
        return Ok(Received::empty(persisted));
    }
    // The home already validated framing; re-check so a malformed forward is
    // dropped rather than stored.
    let Ok(kind) = write::precheck(envelope) else {
        return Ok(Received::empty(persisted));
    };
    // The home's sender has no local `devices` row on this forwarder, so store the
    // envelope with a NULL sender and keep the `username@server_id` identity
    // separately for the delivery read (D3/D5); a sender that is in fact local
    // (the forwarder's own user, e.g. the ordered copy of its member's own send)
    // keeps its local sender row.
    let sender = envelope
        .sender
        .as_ref()
        .and_then(|r| device_id_from(&r.device_id));
    let sender_is_local = match sender.as_ref() {
        Some(device) => crate::store::records::device(tx, device.as_slice())?.is_some(),
        None => false,
    };
    let local_seq = log::next_seq(tx)?;
    log::insert_envelope(
        tx,
        &NewEnvelope {
            server_seq: local_seq,
            group_id,
            msg_id: &envelope.msg_id,
            sender: if sender_is_local {
                sender.as_ref()
            } else {
                None
            },
            kind,
            epoch: envelope.epoch,
            ciphertext: &envelope.ciphertext,
            welcome: envelope.welcome.as_ref().map(|b| b.welcome.as_slice()),
            silent: kind == pb::envelope::Kind::Application && envelope.silent,
            // channels are never federated.
            channel_id: None,
            accepted_at: now,
        },
    )?;
    if !sender_is_local
        && let (Some(device), Some(user)) = (
            sender.as_ref(),
            envelope.sender.as_ref().and_then(|r| r.user_id.as_ref()),
        )
    {
        envelope_senders::record(tx, local_seq, device, &user.username, &user.server_id)?;
    }
    // A Welcome rides its commit: a recipient named in the envelope's Welcome
    // bundle is a member this commit adds, so it is delivered the Welcome (as the
    // home delivers a local added member), not the opaque commit it cannot read.
    let welcomed: std::collections::HashSet<&[u8]> = envelope
        .welcome
        .as_ref()
        .map(|b| {
            b.recipients
                .iter()
                .map(|r| r.device_id.as_slice())
                .collect()
        })
        .unwrap_or_default();
    let mut woken = Vec::new();
    let mut own_echo = None;
    let mut notices = Vec::new();
    for recipient in recipients {
        let Some(device) = device_id_from(&recipient.device_id) else {
            continue;
        };
        // server-federation (D3): the ordered copy of a forwarder's own
        // member's send comes back named for that member's own device. The
        // home has ordered it, so the forwarder resolves the member's send
        // with a SendResult (as the home resolves a local member's send),
        // not a delivery of its own message back to it.
        if sender_is_local && sender.as_ref() == Some(&device) {
            own_echo = Some(OwnEcho {
                device,
                msg_id: envelope.msg_id.clone(),
                server_seq: local_seq,
                accepted_at: now,
            });
            continue;
        }
        // server-federation (M3): a home may only name this forwarder's own
        // users' devices as recipients. A device with no local `devices` row is
        // not one of them (a buggy or hostile home naming a stranger's device),
        // so it is never queued for or woken.
        let Some(local) = crate::store::records::device(tx, device.as_slice())? else {
            tracing::warn!("forward-from-home: a recipient is not a local device; skipped");
            continue;
        };
        // server-federation: A peer's device revocation reaches the groups it
        // homes. The recipient's user is a member of a group the peer homes.
        super::revocations::record_user_home(tx, &local.username, home_server_id)?;
        let is_welcome = welcomed.contains(recipient.device_id.as_slice());
        if is_welcome {
            super::readd::answered(tx, home_server_id, group_id, &device)?;
        }
        // server-federation (M3): a full application queue marks the device
        // undeliverable instead of growing without bound, exactly as the local
        // send path does (write.rs). Welcomes ride a commit and are membership
        // traffic, so they bypass the cap as they do locally.
        if kind == pb::envelope::Kind::Application
            && !is_welcome
            && log::application_queue_len(tx, &device)? >= ctx.limits.queue_cap
        {
            notices.extend(write::mark_undeliverable(tx, ctx, &device)?);
            continue;
        }
        log::insert_delivery(tx, &device, local_seq, is_welcome)?;
        woken.push(device);
    }
    cursors::record(tx, home_server_id, group_id, home_seq)?;
    // D4: record that this group is homed by the peer, so a local member's send
    // for it is relayed to the home (`ForwardToHome`) rather than ordered here.
    homes::record_home(tx, group_id, home_server_id)?;
    Ok(Received {
        woken,
        own_echo,
        notices,
        delivered_through: Some(home_seq),
    })
}

/// What admitting a `ForwardFromHome` produced: the devices to wake, the
/// `SendResult` for the forwarder's own member's send if this was its ordered
/// copy (D3), notices for devices marked undeliverable (M3), and the cumulative
/// mark to acknowledge to the home (H2).
pub struct Received {
    pub woken: Vec<DeviceId>,
    pub own_echo: Option<OwnEcho>,
    pub notices: Vec<(DeviceId, pb::ServerFrame)>,
    /// The home `server_seq` the forwarder has now durably queued through, to
    /// send back in a `FederationAck` so the home can prune (H2). `None` only
    /// when this forwarder has admitted nothing for this (home, group) yet.
    pub delivered_through: Option<u64>,
}

impl Received {
    fn empty(delivered_through: Option<u64>) -> Self {
        Received {
            woken: Vec::new(),
            own_echo: None,
            notices: Vec::new(),
            delivered_through,
        }
    }
}

/// The ordered copy of a local member's own forwarded send, to resolve with a
/// `SendResult` instead of delivering it back to the sender.
pub struct OwnEcho {
    pub device: DeviceId,
    pub msg_id: Vec<u8>,
    pub server_seq: u64,
    pub accepted_at: SystemTime,
}

/// Wakes each peer whose durable outbox got a new `ForwardFromHome` in the
/// just-committed write (`Outcome::Accepted.forward_peers`), so its pump drains
/// the outbox in `server_seq` order (H3). A peer whose link is down has no pump
/// to wake; its rows wait in the outbox and are drained when it reconnects (H2),
/// so a frame is retained until the peer acknowledges it, never dropped.
pub fn dispatch_from_home(state: &State, peers: Vec<String>) {
    for peer in peers {
        state.federation_links.wake(&peer);
    }
}

/// Handles a `FederationAck` on the home: the peer has durably queued every
/// `ForwardFromHome` for `ack.group_id` through `ack.server_seq`, so the home
/// drops those rows from the peer's outbox (H2). Cumulative — one ack prunes
/// every retained frame at or below the mark.
pub async fn on_ack(state: &State, peer_server_id: &str, ack: pb::FederationAck) {
    let peer = peer_server_id.to_owned();
    let group_id = ack.group_id;
    let through = ack.server_seq;
    if let Err(error) = state
        .store
        .call(move |conn| super::outbox::prune_from_home(conn, &peer, &group_id, through))
        .await
    {
        tracing::warn!(%error, "federation ack: pruning the from-home outbox failed");
    }
}

/// Builds the `ForwardToHome` a forwarder relays for one of its own members'
/// outgoing envelopes in a peer-homed group. The envelope keeps the member's own
/// `sender`; the home assigns `server_seq` and `accepted_at` and trusts `sender`
/// only as a `@forwarder` device the forwarder vouches for (D3/D5).
pub fn to_home_frame(group_id: &[u8], envelope: pb::Envelope) -> pb::ForwardToHome {
    pb::ForwardToHome {
        group_id: group_id.to_vec(),
        envelope: Some(envelope),
    }
}

/// Handles an inbound `ForwardFromHome` on the forwarder: runs
/// [`receive_from_home`] in a transaction, then wakes the queued devices and
/// acknowledges the home.
///
/// `peer_server_id` is the authenticated server on the other end of this link.
/// A home only ever forwards over its own link, so the frame's claimed
/// `home_server_id` must be that peer; a frame that names any other home is a
/// compromised or buggy peer trying to attribute the group to a third server
/// (and, via [`receive_from_home`]'s `record_home`, redirect where this
/// forwarder relays its own users' sends). It is dropped.
pub async fn on_forward_from_home(state: &State, peer_server_id: &str, frame: pb::ForwardFromHome) {
    let Some(envelope) = frame.envelope else {
        return;
    };
    if frame.home_server_id != peer_server_id {
        tracing::warn!(
            peer_server_id = %peer_server_id,
            claimed_home = %frame.home_server_id,
            "forward-from-home: a peer named a home that is not itself; dropped"
        );
        return;
    }
    let server_id = state.config.server_id.clone();
    let keys = state.keys.clone();
    let limits = state.config.limits;
    let referee = state.config.game.referee.clone();
    let now = state.clock.now();
    let group_id = frame.group_id;
    let home_server_id = frame.home_server_id;
    let recipients = frame.recipients;
    let gid = group_id.clone();
    let home = home_server_id.clone();
    let received = state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            let ctx = write::Context {
                server_id: &server_id,
                keys: &keys,
                now,
                limits,
                referee: referee.as_deref(),
            };
            let received = receive_from_home(&tx, &ctx, &home, &gid, &envelope, &recipients)?;
            // H2: a local member's own relayed send is acknowledged by the home
            // returning its ordered copy (`own_echo`); drop its to-home outbox row
            // now that copy is durable here, so a reconnect does not re-relay it.
            if let Some(echo) = &received.own_echo {
                super::outbox::prune_to_home(&tx, &home, &gid, &echo.msg_id)?;
            }
            tx.commit()?;
            Ok(received)
        })
        .await;
    match received {
        Ok(received) => {
            // D3: resolve a local member's own forwarded send now the home has
            // ordered it, by handing its device a SendResult (not a delivery of
            // its own message back to it).
            if let Some(echo) = received.own_echo {
                state.hub.send_frame(&echo.device, send_result(&echo));
            }
            // M3: devices marked undeliverable by a full queue get their notices.
            for (device, notice) in received.notices {
                state.hub.send_frame(&device, notice);
            }
            if !received.woken.is_empty() {
                crate::messaging::notify_in(
                    state,
                    received.woken,
                    Some(group_id.clone()),
                    crate::push::PingClass::Message,
                );
            }
            // H2: acknowledge the cumulative mark so the home prunes its outbox.
            // Best-effort over the link; a lost ack is re-sent on the next frame,
            // and the home re-sends anything still unacked on reconnect.
            if let Some(through) = received.delivered_through
                && let Some(sender) = state.federation_links.sender(peer_server_id)
            {
                let ack = pb::LinkFrame {
                    frame: Some(pb::link_frame::Frame::Ack(pb::FederationAck {
                        group_id,
                        server_seq: through,
                    })),
                };
                if sender.try_send(ack).is_err() {
                    tracing::debug!(peer_server_id = %peer_server_id, "federation ack not sent; link busy or down");
                }
            }
        }
        Err(error) => tracing::warn!(%error, "forwarder: receiving a ForwardFromHome failed"),
    }
}

/// The `SendResult` that resolves a local member's own forwarded send: the home
/// ordered it, so it is `Accepted` at the forwarder's local `server_seq`.
fn send_result(echo: &OwnEcho) -> pb::ServerFrame {
    pb::ServerFrame {
        frame: Some(pb::server_frame::Frame::SendResult(pb::SendResult {
            msg_id: echo.msg_id.clone(),
            result: Some(pb::send_result::Result::Accepted(
                pb::send_result::Accepted {
                    server_seq: echo.server_seq,
                    accepted_at: Some(crate::runtime::clock::to_timestamp(echo.accepted_at)),
                },
            )),
        })),
    }
}

/// Synthesizes the [`Caller`] for a `@peer` member's forwarded envelope: the
/// sending device, named `username@peer_server_id`, never an admin here. Returns
/// `None` unless the envelope's sender names `peer_server_id` as its server (D5:
/// a forwarder only relays for its own users).
fn forwarded_caller(peer_server_id: &str, envelope: &pb::Envelope) -> Option<Caller> {
    let sender = envelope.sender.as_ref()?;
    let user = sender.user_id.as_ref()?;
    // D5: a forwarder only relays for its own users, so the relaying peer must own
    // the sender (`protocol::server_federation::vouch_accepted`).
    if !vouch_accepted(peer_server_id, &user.server_id) {
        return None;
    }
    let device_id = device_id_from(&sender.device_id)?;
    Some(Caller {
        device_id,
        username: user.username.clone(),
        user_id: format!("{}@{}", user.username, user.server_id),
        is_admin: false,
        is_server_admin: false,
        is_service: false,
    })
}

/// Handles an inbound `ForwardToHome` on the home server: orders a `@peer`
/// member's forwarded envelope exactly as it orders a local member's, then fans
/// it out — to local members and back over the links, so the sender's own
/// devices get the ordered copy through the `ForwardFromHome` to their server
/// (D3). The home accepts the frame only if it is the group's home and the sender
/// is a verified `@peer` member on the relaying link (D5).
///
/// Scope: only `APPLICATION` envelopes are ordered on behalf of a `@peer` member
/// here; cross-server commits and proposals are driven by the home itself and are
/// a follow-up.
pub async fn on_forward_to_home(state: &State, peer_server_id: String, frame: pb::ForwardToHome) {
    let Some(envelope) = frame.envelope else {
        return;
    };
    let group_id = frame.group_id;
    let Ok(kind) = write::precheck(&envelope) else {
        return;
    };
    if kind != pb::envelope::Kind::Application {
        tracing::debug!(peer_server_id = %peer_server_id, "forward-to-home: only application messages are ordered for a peer member; dropped");
        return;
    }
    let Some(caller) = forwarded_caller(&peer_server_id, &envelope) else {
        return;
    };
    let server_id = state.config.server_id.clone();
    let keys = state.keys.clone();
    let limits = state.config.limits;
    let referee = state.config.game.referee.clone();
    let now = state.clock.now();
    let gid = group_id.clone();
    let peer = peer_server_id.clone();
    let caller_device = caller.device_id;
    let outcome = state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            // We must be the home of this group, not a forwarder for it.
            if homes::home_of(&tx, &gid)?.is_some() {
                return Ok(None);
            }
            // D5: the sender is a @peer member of this group on the relaying peer.
            let is_member = members::of_group(&tx, &gid)?
                .into_iter()
                .any(|m| m.device_id == caller_device && m.server_id == peer);
            if !is_member {
                return Ok(None);
            }
            let ctx = write::Context {
                server_id: &server_id,
                keys: &keys,
                now,
                limits,
                referee: referee.as_deref(),
            };
            let outcome = write::submit(&tx, &ctx, &caller, &envelope, kind)?;
            if matches!(outcome, write::Outcome::Accepted { .. }) {
                tx.commit()?;
            }
            Ok(Some(outcome))
        })
        .await;
    match outcome {
        Ok(Some(write::Outcome::Accepted {
            notify,
            forward_peers,
            ..
        })) => {
            crate::messaging::notify_in(
                state,
                notify,
                Some(group_id),
                crate::push::PingClass::Message,
            );
            dispatch_from_home(state, forward_peers);
        }
        Ok(Some(write::Outcome::Rejected { reason, .. })) => tracing::debug!(
            reason = reason.as_str_name(),
            "forward-to-home: the home rejected a forwarded envelope"
        ),
        Ok(None) => tracing::debug!(
            peer_server_id = %peer_server_id,
            "forward-to-home: not homed here or sender not a verified peer member; dropped"
        ),
        Err(error) => {
            tracing::warn!(%error, "forward-to-home: ordering a forwarded envelope failed")
        }
    }
}
