//! read-state-sync: a user's read marks converge across their own devices,
//! zero-knowledge to the server (change `cross-device-read-state`).
//!
//! On every connect a device sends a `ReadStateRequest` carrying a fresh HPKE
//! public key, signed with its device key. Each other connected device of the
//! same user answers with a `ReadStateUpdate`: its read mark per conversation,
//! as a `server_seq` (design B10), plus its own key, HPKE-sealed to the
//! requester and signed. The requester pushes its own marks back to a key it
//! just learned, so both sides converge on any overlap (design B9). While
//! connected, a local read is pushed, debounced, to every own device whose key
//! is known. A receiver verifies the sender against its leaf credential (same
//! user, a member of each conversation's group) and merges monotonically: a mark
//! only moves forward, and unseen mentions at or below it clear (design B11).
//! The server relays ciphertext between a user's own devices and keeps nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use openmls_traits::OpenMlsProvider as _;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::signatures::Signer as _;
use openmls_traits::types::HpkeCiphertext;
use prost::Message as _;
use protocol::device_history_sync::{HistoryTarget, history_target};
use protocol::device_identity::DeviceId;
use protocol::read_state_sync as rss;

use super::step::ReadPush;
use super::{Engine, EngineError, Out};
use crate::clock::{from_unix_millis, unix_millis};
use crate::device_names::{DeviceName, GUESSED, replaces, valid};
use crate::events::{ChatId, Event, UserId};
use crate::identity::certificate::from_timestamp;
use crate::membership::pause::member_devices;
use crate::mls::{CIPHERSUITE, MlsError, verify};
use crate::pb;

/// This device's read-state bookkeeping, in memory only.
#[derive(Default)]
pub(crate) struct ReadState {
    /// This connection's HPKE keypair `(private, public)`: the public half
    /// rides in the `ReadStateRequest` and every update this device sends.
    keypair: Option<(Vec<u8>, Vec<u8>)>,
    /// This connection's signed request, kept to send again after a join.
    request: Option<pb::ReadStateRequest>,
    /// This user's other devices whose current key this device learned this
    /// connection, by device id.
    peers: BTreeMap<DeviceId, Peer>,
    /// Local reads waiting to be pushed.
    push: ReadPush,
    /// Received marks beyond the newest message this device held when they
    /// arrived, by chat: applied again when a message of that chat arrives.
    ahead: BTreeMap<i64, u64>,
}

struct Peer {
    device: pb::DeviceRef,
    key: Vec<u8>,
}

impl ReadState {
    /// The user read chat `chat` on this device.
    pub(crate) fn read(&mut self, chat: i64, now: Instant) {
        self.push.read(chat, now);
    }
}

/// One conversation this device can send a mark for: its chat and its wire
/// identity.
struct Conversation {
    chat: i64,
    group_id: Vec<u8>,
    channel_id: Option<[u8; 16]>,
}

impl Engine {
    /// read-state-sync: A device catches up when it next overlaps with an own
    /// device. Makes this connection's keypair, forgets the keys learned on the
    /// previous one, and sends a signed `ReadStateRequest`.
    pub(super) async fn request_read_state(&mut self) -> Result<(), EngineError> {
        self.drop_old_device_names()?;
        let (private_key, public_key) = self.derive_request_keypair()?;
        let signature = self
            .keys
            .mls_signer()
            .sign(&rss::request_transcript(&public_key))
            .map_err(|e| MlsError::new("signing a read-state request", e))?;
        let request = pb::ReadStateRequest {
            recipient_hpke_key: public_key.clone(),
            signature,
            requester: None,
        };
        self.read_state.keypair = Some((private_key, public_key));
        self.read_state.request = Some(request.clone());
        self.read_state.peers.clear();
        self.send(Out::ReadStateRequest(request)).await
    }

    /// read-state-sync: sends this connection's `ReadStateRequest` again, same
    /// key, after this device joined a group: an own device ignores a request
    /// from a device it shares no group with yet (a freshly linked one), and can
    /// verify it now.
    pub(super) async fn repeat_read_state_request(&mut self) -> Result<(), EngineError> {
        match self.read_state.request.clone() {
            Some(request) if self.link.is_some() => self.send(Out::ReadStateRequest(request)).await,
            _ => Ok(()),
        }
    }

    /// read-state-sync: answers another own device's `ReadStateRequest` with
    /// every conversation's mark, after checking the request is signed by a
    /// device of this user that this device shares a group with.
    pub(super) async fn on_read_state_request(
        &mut self,
        req: pb::ReadStateRequest,
    ) -> Result<(), EngineError> {
        let Some((requester, device)) = self.own_other_device(req.requester.as_ref()) else {
            return Ok(());
        };
        let Some(signature_key) = self.own_device_signature_key(&device) else {
            tracing::debug!("ignoring a read-state request from a device in no shared group");
            return Ok(());
        };
        let verified = self.store().mls().crypto().verify_signature(
            CIPHERSUITE.signature_algorithm(),
            &rss::request_transcript(&req.recipient_hpke_key),
            &signature_key,
            &req.signature,
        );
        if verified.is_err() || req.recipient_hpke_key.is_empty() {
            tracing::warn!("ignoring a read-state request with a bad signature");
            return Ok(());
        }
        self.read_state.peers.insert(
            device,
            Peer {
                device: requester,
                key: req.recipient_hpke_key,
            },
        );
        let marks = self.read_marks(None)?;
        self.send_read_state(&device, &marks).await
    }

    /// read-state-sync: Read state merges monotonically and idempotently.
    /// Verifies, opens and merges an update from another own device; pushes this
    /// device's marks back to a key it had not known.
    pub(super) async fn on_read_state_update(
        &mut self,
        update: pb::ReadStateUpdate,
    ) -> Result<(), EngineError> {
        let Some((source, device)) = self.own_other_device(update.source.as_ref()) else {
            return Ok(());
        };
        let Some(payload) = self.open_read_state(&device, &update.sealed) else {
            return Ok(());
        };
        if payload.reads.len() > rss::MAX_MARKS_PER_UPDATE {
            tracing::warn!(
                marks = payload.reads.len(),
                "ignoring an oversized read-state update"
            );
            return Ok(());
        }
        self.merge_device_names(&device, &payload.device_names)?;
        let changed = self.merge_read_marks(&device, &payload.reads)?;
        tracing::debug!(
            marks = payload.reads.len(),
            changed = changed.len(),
            "merged a read-state update"
        );
        if !changed.is_empty() {
            for chat in changed {
                self.emit(Event::ChatRead { chat: ChatId(chat) });
            }
            self.emit(Event::ChatsChanged);
        }

        let reply = payload.reply_hpke_key;
        let known = self
            .read_state
            .peers
            .get(&device)
            .is_some_and(|peer| peer.key == reply);
        if !reply.is_empty() && !known {
            self.read_state.peers.insert(
                device,
                Peer {
                    device: source,
                    key: reply,
                },
            );
            let marks = self.read_marks(None)?;
            self.send_read_state(&device, &marks).await?;
        }
        Ok(())
    }

    /// read-state-sync: Read state converges across a user's devices. Once the
    /// push delay has passed since the first unsent local read, sends the marks
    /// of the chats read to every own device whose key is known. With none
    /// known the reads are dropped: the next connect's exchange carries them.
    pub(super) async fn push_read_state_if_due(&mut self) -> Result<(), EngineError> {
        if !self.read_state.push.is_pending() {
            return Ok(());
        }
        let chats = self.read_state.push.take_due(Instant::now());
        if chats.is_empty() || self.link.is_none() || self.read_state.peers.is_empty() {
            return Ok(());
        }
        let marks = self.read_marks(Some(&chats))?;
        if marks.is_empty() {
            return Ok(());
        }
        let peers: Vec<DeviceId> = self.read_state.peers.keys().copied().collect();
        tracing::debug!(
            peers = peers.len(),
            marks = marks.len(),
            "pushing read marks"
        );
        for device in peers {
            self.send_read_state(&device, &marks).await?;
        }
        Ok(())
    }

    /// read-state-sync: Device names stay between a user's own devices. Sends the
    /// names after a rename to every own device whose key is known; the others
    /// get them with the next exchange.
    pub(super) async fn push_device_names(&mut self) -> Result<(), EngineError> {
        if self.link.is_none() {
            return Ok(());
        }
        let peers: Vec<DeviceId> = self.read_state.peers.keys().copied().collect();
        for device in peers {
            self.send_read_state(&device, &[]).await?;
        }
        Ok(())
    }

    /// Every name this device knows, its own included.
    fn known_device_names(&self) -> Result<Vec<pb::DeviceName>, EngineError> {
        let mut names = self.store().device_names()?;
        names
            .entry(self.account.device_id)
            .or_insert_with(|| self.guessed_name());
        Ok(names
            .into_iter()
            .map(|(device, name)| pb::DeviceName {
                device_id: device.to_vec(),
                name: name.name,
                set_at: Some(prost_types::Timestamp::from(from_unix_millis(name.set_at))),
            })
            .collect())
    }

    fn guessed_name(&self) -> DeviceName {
        DeviceName {
            name: self.shared.guessed_name.to_owned(),
            set_at: GUESSED,
        }
    }

    /// Takes the names `sender`, another own device, knows, where they are newer
    /// and of a device of this user.
    fn merge_device_names(
        &self,
        sender: &DeviceId,
        received: &[pb::DeviceName],
    ) -> Result<(), EngineError> {
        let own = self.own_devices();
        let mut held = self.store().device_names()?;
        held.entry(self.account.device_id)
            .or_insert_with(|| self.guessed_name());
        let mut changed = false;
        for entry in received {
            let Ok(device) = DeviceId::try_from(entry.device_id.as_slice()) else {
                continue;
            };
            let (true, Some(name)) = (own.contains(&device), valid(&entry.name)) else {
                continue;
            };
            let name = DeviceName {
                name: name.to_owned(),
                set_at: entry
                    .set_at
                    .as_ref()
                    .map_or(GUESSED, |at| unix_millis(from_timestamp(at))),
            };
            if replaces(held.get(&device), &name, device == *sender) {
                self.store().set_device_name(&device, &name)?;
                held.insert(device, name);
                changed = true;
            }
        }
        if changed {
            self.emit(Event::DeviceNamesChanged);
        }
        Ok(())
    }

    /// This device and every other device of this user that is a member, paused
    /// or not, of a group this device holds. A revoked one is in none.
    fn own_devices(&self) -> BTreeSet<DeviceId> {
        let me = self.user();
        self.groups
            .values()
            .flat_map(member_devices)
            .filter(|(user, _)| *user == me)
            .map(|(_, device)| device)
            .chain([self.account.device_id])
            .collect()
    }

    /// Drops the names of devices that are no longer this user's: after a commit,
    /// and on connect, as a group may have been entered anew. Not without a
    /// lobby, which holds every device.
    pub(super) fn drop_old_device_names(&self) -> Result<(), EngineError> {
        if self.main.is_some() && self.store().keep_device_names(&self.own_devices())? {
            self.emit(Event::DeviceNamesChanged);
        }
        Ok(())
    }

    /// read-state-sync: a mark that arrived before the messages it covers.
    /// Applies the mark again for `chat` now that a message arrived in it;
    /// `true` when the read mark moved.
    pub(super) fn apply_mark_ahead(&self, chat: i64) -> bool {
        let Some(&seq) = self.read_state.ahead.get(&chat) else {
            return false;
        };
        match self.advance_read_mark(chat, seq) {
            Ok(moved) => moved,
            Err(error) => {
                tracing::warn!(%error, chat, "could not apply a pending read mark");
                false
            }
        }
    }

    /// The device `device` names, when it is another device of this user.
    fn own_other_device(
        &self,
        device: Option<&pb::DeviceRef>,
    ) -> Option<(pb::DeviceRef, DeviceId)> {
        let device = device?;
        let user = device.user_id.as_ref().map(UserId::from_pb)?;
        if user != self.user() {
            tracing::warn!("ignoring a read-state frame from another user");
            return None;
        }
        let id = DeviceId::try_from(device.device_id.as_slice()).ok()?;
        (id != self.account.device_id).then(|| (device.clone(), id))
    }

    /// The signature key of `device`, another device of this user, from its
    /// leaf in any group this device holds.
    fn own_device_signature_key(&self, device: &DeviceId) -> Option<Vec<u8>> {
        let me = self.user();
        self.groups.values().find_map(|group| {
            verify::members(group)
                .into_iter()
                .find(|(_, claim)| claim.claimed.device_id == *device && claim.claimed.user == me)
                .map(|(_, claim)| claim.signature_key)
        })
    }

    /// Verifies and opens a `SealedReadState` from `device`; `None` (logged)
    /// when it does not verify, open or decode.
    fn open_read_state(&self, device: &DeviceId, sealed: &[u8]) -> Option<pb::ReadStatePayload> {
        let (private_key, public_key) = self.read_state.keypair.as_ref()?;
        let Some(signature_key) = self.own_device_signature_key(device) else {
            tracing::debug!("ignoring a read-state update from a device in no shared group");
            return None;
        };
        let Ok(sealed) = pb::SealedReadState::decode(sealed) else {
            tracing::warn!("ignoring an undecodable read-state update");
            return None;
        };
        let provider = self.store().mls();
        let crypto = provider.crypto();
        let transcript = rss::update_transcript(&sealed.kem_output, &sealed.ciphertext, public_key);
        if crypto
            .verify_signature(
                CIPHERSUITE.signature_algorithm(),
                &transcript,
                &signature_key,
                &sealed.sender_signature,
            )
            .is_err()
        {
            tracing::warn!("ignoring a read-state update with a bad signature");
            return None;
        }
        let ciphertext = HpkeCiphertext {
            kem_output: sealed.kem_output.into(),
            ciphertext: sealed.ciphertext.into(),
        };
        let Ok(plaintext) = crypto.hpke_open(
            CIPHERSUITE.hpke_config(),
            &ciphertext,
            private_key,
            rss::HPKE_INFO,
            public_key,
        ) else {
            tracing::debug!("could not open a read-state update (an older key)");
            return None;
        };
        let Ok(payload) = pb::ReadStatePayload::decode(plaintext.as_slice()) else {
            tracing::warn!("ignoring an undecodable read-state payload");
            return None;
        };
        Some(payload)
    }

    /// Merges received marks from `device`; returns the chats whose read mark
    /// moved. A mark is taken only for a group this device holds and `device`
    /// is a member of.
    fn merge_read_marks(
        &mut self,
        device: &DeviceId,
        marks: &[pb::ConversationReadMark],
    ) -> Result<Vec<i64>, EngineError> {
        let mut changed = Vec::new();
        for mark in marks {
            let Some(chat) = self.chat_of_mark(device, mark)? else {
                continue;
            };
            let ahead = self.read_state.ahead.entry(chat).or_default();
            *ahead = (*ahead).max(mark.read_up_to_seq);
            if self.advance_read_mark(chat, mark.read_up_to_seq)? {
                changed.push(chat);
            }
            if self.store().read_mark_seq(chat)? >= mark.read_up_to_seq {
                self.read_state.ahead.remove(&chat);
            }
        }
        Ok(changed)
    }

    /// Advances `chat`'s read mark monotonically to its newest message at or
    /// below `seq` and clears the unseen mentions it passes; `true` when the
    /// mark moved.
    fn advance_read_mark(&self, chat: i64, seq: u64) -> Result<bool, EngineError> {
        let local = self.store().read_mark_seq(chat)?;
        let Some(seq) = rss::merge_mark(local, seq) else {
            return Ok(false);
        };
        self.store().mark_chat_read_through_seq(chat, seq)?;
        if self.store().read_mark_seq(chat)? <= local {
            return Ok(false);
        }
        self.store().clear_mentions_through_read_mark(chat)?;
        Ok(true)
    }

    /// The local chat a received mark names, or `None` to skip it.
    fn chat_of_mark(
        &self,
        device: &DeviceId,
        mark: &pb::ConversationReadMark,
    ) -> Result<Option<i64>, EngineError> {
        let Some(group) = self.group_ref(&mark.group_id) else {
            return Ok(None);
        };
        if verify::leaf_of(group, device).is_none() {
            return Ok(None);
        }
        let channels_group = self.store().is_channels_group(&mark.group_id)?;
        Ok(match history_target(&mark.channel_id, channels_group) {
            Some(HistoryTarget::Group) => Some(self.store().chat_of(&mark.group_id)?),
            Some(HistoryTarget::Channel(channel_id)) => self
                .store()
                .channel(&channel_id)?
                .map(|channel| channel.chat),
            None => None,
        })
    }

    /// Every conversation of every group this device holds: each group's own
    /// chat, and each channel of the channels group.
    fn conversations(&self) -> Result<Vec<Conversation>, EngineError> {
        let mut out = Vec::new();
        for group_id in self.groups.keys() {
            out.push(Conversation {
                chat: self.store().chat_of(group_id)?,
                group_id: group_id.clone(),
                channel_id: None,
            });
            if self.store().is_channels_group(group_id)? {
                for channel in self.store().channels()? {
                    out.push(Conversation {
                        chat: channel.chat,
                        group_id: group_id.clone(),
                        channel_id: Some(channel.channel_id),
                    });
                }
            }
        }
        Ok(out)
    }

    /// This device's read marks as `server_seq`s, for `only` those chats or
    /// all; conversations never read are left out.
    fn read_marks(
        &self,
        only: Option<&[i64]>,
    ) -> Result<Vec<pb::ConversationReadMark>, EngineError> {
        let mut marks = Vec::new();
        for conversation in self.conversations()? {
            if only.is_some_and(|chats| !chats.contains(&conversation.chat)) {
                continue;
            }
            let read_up_to_seq = self.store().read_mark_seq(conversation.chat)?;
            if read_up_to_seq == 0 {
                continue;
            }
            marks.push(pb::ConversationReadMark {
                group_id: conversation.group_id,
                channel_id: conversation
                    .channel_id
                    .map(|id| id.to_vec())
                    .unwrap_or_default(),
                read_up_to_seq,
            });
        }
        Ok(marks)
    }

    /// Seals every device name this device knows and `marks` (in updates of at most
    /// [`MAX_MARKS_PER_UPDATE`](rss::MAX_MARKS_PER_UPDATE), at least one so the
    /// peer learns this device's key) to `device`'s known key and sends them.
    async fn send_read_state(
        &mut self,
        device: &DeviceId,
        marks: &[pb::ConversationReadMark],
    ) -> Result<(), EngineError> {
        let Some(peer) = self.read_state.peers.get(device) else {
            return Ok(());
        };
        let recipient = peer.device.clone();
        let key = peer.key.clone();
        let reply = self
            .read_state
            .keypair
            .as_ref()
            .map(|(_, public)| public.clone())
            .unwrap_or_default();
        let names = self.known_device_names()?;
        let mut updates = Vec::new();
        let mut chunks = marks.chunks(rss::MAX_MARKS_PER_UPDATE).peekable();
        if chunks.peek().is_none() {
            updates.push(self.seal_read_state(&[], &names, &reply, &key)?);
        }
        for chunk in chunks {
            let names = if updates.is_empty() { &names[..] } else { &[] };
            updates.push(self.seal_read_state(chunk, names, &reply, &key)?);
        }
        for sealed in updates {
            self.send(Out::ReadStateUpdate(pb::ReadStateUpdate {
                recipient: Some(recipient.clone()),
                sealed,
                source: None,
            }))
            .await?;
        }
        Ok(())
    }

    /// One encoded `SealedReadState`: `marks`, `names` and `reply` sealed to `key` and
    /// signed with this device's key.
    fn seal_read_state(
        &self,
        marks: &[pb::ConversationReadMark],
        names: &[pb::DeviceName],
        reply: &[u8],
        key: &[u8],
    ) -> Result<Vec<u8>, EngineError> {
        let payload = pb::ReadStatePayload {
            reads: marks.to_vec(),
            reply_hpke_key: reply.to_vec(),
            device_names: names.to_vec(),
        };
        let sealed = self
            .store()
            .mls()
            .crypto()
            .hpke_seal(
                CIPHERSUITE.hpke_config(),
                key,
                rss::HPKE_INFO,
                key,
                &payload.encode_to_vec(),
            )
            .map_err(|e| MlsError::new("sealing a read-state update", e))?;
        let kem_output = sealed.kem_output.as_slice().to_vec();
        let ciphertext = sealed.ciphertext.as_slice().to_vec();
        let sender_signature = self
            .keys
            .mls_signer()
            .sign(&rss::update_transcript(&kem_output, &ciphertext, key))
            .map_err(|e| MlsError::new("signing a read-state update", e))?;
        Ok(pb::SealedReadState {
            kem_output,
            ciphertext,
            sender_signature,
        }
        .encode_to_vec())
    }
}
