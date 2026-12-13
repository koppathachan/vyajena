//! server-federation: F1 forwarding over an established link (D3, D4, D8, change
//! `server-federation`). The home server owns a shared group's order; it pushes
//! each ordered envelope to every peer that has members in the group
//! (`ForwardFromHome`), and the forwarder admits them in `server_seq` order,
//! re-sequences them under its own local order, queues them to its own users and
//! wakes them. This module is the forwarder's receive side; the home's dispatch
//! side pushes frames through [`crate::federation::registry`].

use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use protocol::server_federation::{ForwardAdmit, HomeSequenceCursor};
use rusqlite::Connection;

use super::cursors;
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
) -> Result<Vec<DeviceId>, StoreError> {
    let home_seq = envelope.server_seq;
    let mut cursor = match cursors::delivered_through(tx, home_server_id, group_id)? {
        Some(mark) => HomeSequenceCursor::resuming_from(mark),
        None => HomeSequenceCursor::new(),
    };
    if cursor.admit(home_seq) == ForwardAdmit::Duplicate {
        return Ok(Vec::new());
    }
    // The home already validated framing; re-check so a malformed forward is
    // dropped rather than stored.
    let Ok(kind) = write::precheck(envelope) else {
        return Ok(Vec::new());
    };
    let sender = envelope
        .sender
        .as_ref()
        .and_then(|r| device_id_from(&r.device_id));
    let local_seq = log::next_seq(tx)?;
    log::insert_envelope(
        tx,
        &NewEnvelope {
            server_seq: local_seq,
            group_id,
            msg_id: &envelope.msg_id,
            sender: sender.as_ref(),
            kind,
            epoch: envelope.epoch,
            ciphertext: &envelope.ciphertext,
            welcome: envelope.welcome.as_ref().map(|b| b.welcome.as_slice()),
            silent: kind == pb::envelope::Kind::Application && envelope.silent,
            accepted_at: now,
        },
    )?;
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
    for recipient in recipients {
        if let Some(device) = device_id_from(&recipient.device_id) {
            let is_welcome = welcomed.contains(recipient.device_id.as_slice());
            log::insert_delivery(tx, &device, local_seq, is_welcome)?;
            woken.push(device);
        }
    }
    cursors::record(tx, home_server_id, group_id, home_seq)?;
    Ok(woken)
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
pub async fn on_forward_from_home(state: &State, frame: pb::ForwardFromHome) {
    let Some(envelope) = frame.envelope else {
        return;
    };
    let now = state.clock.now();
    let group_id = frame.group_id;
    let home_server_id = frame.home_server_id;
    let recipients = frame.recipients;
    let gid = group_id.clone();
    let woken = state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            let woken = receive_from_home(&tx, &home_server_id, &gid, &envelope, &recipients, now)?;
            tx.commit()?;
            Ok(woken)
        })
        .await;
    match woken {
        Ok(woken) if !woken.is_empty() => crate::messaging::notify_in(
            state,
            woken,
            Some(group_id),
            crate::push::PingClass::Message,
        ),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "forwarder: receiving a ForwardFromHome failed"),
    }
}
