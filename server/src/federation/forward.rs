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
use rusqlite::Connection;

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
/// wake, empty on a duplicate. Runs in `tx`; the caller wakes after commit.
pub fn receive_from_home(
    tx: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    envelope: &pb::Envelope,
    recipients: &[pb::DeviceRef],
    now: SystemTime,
) -> Result<Received, StoreError> {
    let home_seq = envelope.server_seq;
    let mut cursor = match cursors::delivered_through(tx, home_server_id, group_id)? {
        Some(mark) => HomeSequenceCursor::resuming_from(mark),
        None => HomeSequenceCursor::new(),
    };
    if cursor.admit(home_seq) == ForwardAdmit::Duplicate {
        return Ok(Received::empty());
    }
    // The home already validated framing; re-check so a malformed forward is
    // dropped rather than stored.
    let Ok(kind) = write::precheck(envelope) else {
        return Ok(Received::empty());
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
    for recipient in recipients {
        if let Some(device) = device_id_from(&recipient.device_id) {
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
            let is_welcome = welcomed.contains(recipient.device_id.as_slice());
            log::insert_delivery(tx, &device, local_seq, is_welcome)?;
            woken.push(device);
        }
    }
    cursors::record(tx, home_server_id, group_id, home_seq)?;
    // D4: record that this group is homed by the peer, so a local member's send
    // for it is relayed to the home (`ForwardToHome`) rather than ordered here.
    homes::record_home(tx, group_id, home_server_id)?;
    Ok(Received { woken, own_echo })
}

/// What admitting a `ForwardFromHome` produced: the devices to wake, and — when
/// the ordered copy is of the forwarder's own member's send — the `SendResult`
/// to hand that member (D3), now that the home has ordered it.
pub struct Received {
    pub woken: Vec<DeviceId>,
    pub own_echo: Option<OwnEcho>,
}

impl Received {
    fn empty() -> Self {
        Received {
            woken: Vec::new(),
            own_echo: None,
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

/// Pushes each `ForwardFromHome` the home produced (in `Outcome::Accepted`) to
/// its peer's link, if one is up. The peer is the shared `server_id` of the
/// frame's recipients. A peer whose link is down misses the frame; the
/// forwarder's cumulative `FederationAck` and the home's resend make delivery
/// eventually complete, so a missed frame is re-sent, never lost. Non-blocking: a
/// full link channel drops the frame rather than stalling the sender.
pub fn dispatch_from_home(state: &State, frames: Vec<pb::ForwardFromHome>) {
    for frame in frames {
        let Some(peer) = frame
            .recipients
            .first()
            .and_then(|r| r.user_id.as_ref())
            .map(|u| u.server_id.clone())
        else {
            continue;
        };
        if let Some(sender) = state.federation_links.sender(&peer) {
            let link_frame = pb::LinkFrame {
                frame: Some(pb::link_frame::Frame::ForwardFromHome(frame)),
            };
            if sender.try_send(link_frame).is_err() {
                tracing::debug!(peer_server_id = %peer, "federation link busy or down; frame dropped, will resend");
            }
        }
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

/// Relays a `ForwardToHome` to the group's home over its link, if one is up. As
/// with [`dispatch_from_home`], a home whose link is down misses the frame and
/// the forwarder's resend makes it eventually complete; non-blocking.
pub fn dispatch_to_home(state: &State, home_server_id: &str, frame: pb::ForwardToHome) {
    if let Some(sender) = state.federation_links.sender(home_server_id) {
        let link_frame = pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::ForwardToHome(frame)),
        };
        if sender.try_send(link_frame).is_err() {
            tracing::debug!(home_server_id = %home_server_id, "federation link busy or down; forward-to-home dropped, will resend");
        }
    }
}

/// Handles an inbound `ForwardFromHome` on the forwarder: runs
/// [`receive_from_home`] in a transaction, then wakes the queued devices.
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
    let now = state.clock.now();
    let group_id = frame.group_id;
    let home_server_id = frame.home_server_id;
    let recipients = frame.recipients;
    let gid = group_id.clone();
    let received = state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            let received =
                receive_from_home(&tx, &home_server_id, &gid, &envelope, &recipients, now)?;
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
            if !received.woken.is_empty() {
                crate::messaging::notify_in(
                    state,
                    received.woken,
                    Some(group_id),
                    crate::push::PingClass::Message,
                );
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
    let admin_username = state.config.admin_username.clone();
    let keys = state.keys.clone();
    let limits = state.config.limits;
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
                admin_username: &admin_username,
                keys: &keys,
                now,
                limits,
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
            notify, forward, ..
        })) => {
            crate::messaging::notify_in(
                state,
                notify,
                Some(group_id),
                crate::push::PingClass::Message,
            );
            dispatch_from_home(state, forward);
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
