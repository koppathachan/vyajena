//! device-history-sync: peer-to-peer, E2EE history backfill to a freshly linked
//! or re-added device (change `device-history-sync`).
//!
//! When a device of user U joins a group with no earlier local history, it asks
//! its own other online devices for the whole of that group's messages
//! (A joining device requests history for groups it lacks). A source device that
//! holds the history seals it, in chunks, to a fresh per-request HPKE key the joiner
//! put in the request, signs it with its device key, and the server relays the
//! ciphertext to the one joining device (An online source device serves a bounded
//! E2EE bundle). The joiner verifies the signature against the source leaf's
//! pinned credential, opens the bundle, and merges by `server_seq`,
//! de-duplicating by `(sender, msg_id)` (The joiner merges history by order and
//! de-duplicates). Keys never leave the core; the server sees ciphertext only.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use openmls::prelude::LeafNodeIndex;
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::types::HpkeCiphertext;
use prost::Message as _;
use protocol::device_history_sync::{self as dhs, HistoryTarget};
use protocol::device_identity::DeviceId;

use super::{Engine, EngineError, Out};
use crate::events::{Event, UserId};
use crate::identity::certificate;
use crate::mls::{CIPHERSUITE, verify};
use crate::pb;
use crate::store::{IncomingMessage, InsertOutcome, StoredMessage};

/// Base delay before the first retry of an unanswered history request, within a
/// single connection. A source device may not yet see a just-joined device as a
/// group member when the request first arrives (membership propagation), so a
/// short burst of retries covers that window.
const HISTORY_RETRY_BASE: Duration = Duration::from_secs(2);

/// The most retries of an unanswered request within one connection (on top of
/// the first send), with exponential backoff. Bounded so a device with no other
/// device to serve it (its floor never clears) does not re-ask forever; the next
/// connect restarts the burst.
const HISTORY_MAX_RETRIES: u8 = 4;

/// The `HistoryRequest.recent_limit` that asks for the whole history (design
/// B6: a new device always copies full history).
const FULL_HISTORY: u32 = 0;

/// How many stored messages a source reads per page while it walks a chat for
/// a full backfill, so it never loads the whole chat at once.
const HISTORY_PAGE: usize = 500;

/// device-history-sync: a history request this device sent and is still awaiting
/// an answer to (A joining device requests history for groups it lacks). Keyed by
/// `request_id` in [`Engine::history_requests`].
pub(crate) struct PendingHistory {
    /// The group the backfill is for.
    group_id: Vec<u8>,
    /// How much history was asked for (echoed when the request is re-sent).
    recent_limit: u32,
    /// The per-request ephemeral HPKE private key the answering bundle is sealed
    /// to. In memory only, never persisted (forward secrecy, design B1).
    private_key: Vec<u8>,
    /// The matching public key, carried in the request and bound by the source's
    /// signature; kept to rebuild the signature transcript when a bundle arrives.
    public_key: Vec<u8>,
    /// Chunk indices already applied, so a re-delivered chunk is a no-op.
    applied: BTreeSet<u32>,
    /// Retries sent so far on the current connection (not counting the first
    /// send), bounded by [`HISTORY_MAX_RETRIES`].
    retries: u8,
    /// When the next retry is due (monotonic clock).
    next_retry: Instant,
}

impl PendingHistory {
    /// The `HistoryRequest` frame for this pending request. The server fills
    /// `requester` from the authenticated stream.
    fn to_request(&self, request_id: &[u8; dhs::REQUEST_ID_LEN]) -> pb::HistoryRequest {
        pb::HistoryRequest {
            group_id: self.group_id.clone(),
            recent_limit: self.recent_limit,
            request_id: request_id.to_vec(),
            recipient_hpke_key: self.public_key.clone(),
            requester: None,
        }
    }
}

impl Engine {
    /// device-history-sync: A joining device requests history for groups it
    /// lacks. Called when this device joins a group (fresh link or re-add). If it
    /// holds the group but has no stored chat messages for it, mark the chat's
    /// history floor (persisted, so the floor notice and the re-request survive a
    /// restart) and send a `HistoryRequest`.
    pub(super) async fn request_history_if_needed(
        &mut self,
        group_id: &[u8],
    ) -> Result<(), EngineError> {
        if self.group_ref(group_id).is_none() {
            return Ok(());
        }
        let chat = self.store().chat_of(group_id)?;
        if !self.store().history_in(chat, 1)?.is_empty() {
            // Already holds history for this group: nothing to backfill.
            return Ok(());
        }
        self.store().set_history_floor(chat)?;
        self.send_history_request(group_id).await
    }

    /// device-history-sync: A joining device requests history for groups it
    /// lacks, retried on reconnect (design B3). Ensures every group whose history
    /// floor is still set has an outstanding request — recreating one after a
    /// restart, when the in-memory ephemeral keypair is gone — then re-sends every
    /// outstanding request now that the link is up. A source that was offline at
    /// join time can answer on a later connect.
    pub(super) async fn resend_history_requests(&mut self) -> Result<(), EngineError> {
        for group_id in self.history_floor_groups()? {
            if !self
                .history_requests
                .values()
                .any(|p| p.group_id == group_id)
            {
                self.stash_history_request(&group_id)?;
            }
        }
        // Restart the retry burst for every outstanding request on this fresh
        // connection and send them all now.
        let now = Instant::now();
        let pending: Vec<pb::HistoryRequest> = self
            .history_requests
            .iter_mut()
            .map(|(request_id, p)| {
                p.retries = 0;
                p.next_retry = now + HISTORY_RETRY_BASE;
                p.to_request(request_id)
            })
            .collect();
        for request in pending {
            self.send(Out::HistoryRequest(request)).await?;
        }
        Ok(())
    }

    /// device-history-sync: A joining device requests history for groups it
    /// lacks. Re-sends unanswered requests a bounded number of times within one
    /// connection (with backoff), so a source device that did not yet see this
    /// device as a group member when the request first arrived still answers.
    /// Called from the engine tick. Stops after [`HISTORY_MAX_RETRIES`]; the next
    /// connect restarts the burst.
    pub(super) async fn retry_history_requests(&mut self) -> Result<(), EngineError> {
        if self.history_requests.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        let mut due = Vec::new();
        for (request_id, p) in self.history_requests.iter_mut() {
            if p.retries < HISTORY_MAX_RETRIES && now >= p.next_retry {
                p.retries += 1;
                let backoff = HISTORY_RETRY_BASE.saturating_mul(1u32 << u32::from(p.retries));
                p.next_retry = now + backoff;
                due.push(p.to_request(request_id));
            }
        }
        for request in due {
            self.send(Out::HistoryRequest(request)).await?;
        }
        Ok(())
    }

    /// Stashes a fresh request for `group_id` (if none is outstanding) and sends
    /// it. The private key is kept in memory only.
    async fn send_history_request(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
        if !self
            .history_requests
            .values()
            .any(|p| p.group_id == group_id)
        {
            self.stash_history_request(group_id)?;
        }
        let request = self
            .history_requests
            .iter()
            .find(|(_, p)| p.group_id == group_id)
            .map(|(request_id, p)| p.to_request(request_id));
        if let Some(request) = request {
            tracing::info!(group = %hex16(group_id), "requesting history backfill");
            self.send(Out::HistoryRequest(request)).await?;
        }
        Ok(())
    }

    /// Generates a per-request ephemeral HPKE keypair and stashes a
    /// [`PendingHistory`] for `group_id` under a fresh `request_id`.
    fn stash_history_request(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
        let request_id = random_request_id()?;
        let (private_key, public_key) = self.derive_request_keypair()?;
        self.history_requests.insert(
            request_id,
            PendingHistory {
                group_id: group_id.to_vec(),
                recent_limit: FULL_HISTORY,
                private_key,
                public_key,
                applied: BTreeSet::new(),
                retries: 0,
                next_retry: Instant::now() + HISTORY_RETRY_BASE,
            },
        );
        Ok(())
    }

    /// The ids of the groups this device holds whose history floor is still set.
    fn history_floor_groups(&self) -> Result<Vec<Vec<u8>>, EngineError> {
        let mut groups: Vec<Vec<u8>> = Vec::new();
        if let Some(group) = self.main_group() {
            groups.push(group.group_id().as_slice().to_vec());
        }
        groups.extend(self.side_groups().map(|(group_id, _)| group_id.clone()));
        let mut floored = Vec::new();
        for group_id in groups {
            let chat = self.store().chat_of(&group_id)?;
            if self.store().has_history_floor(chat)? {
                floored.push(group_id);
            }
        }
        Ok(floored)
    }

    /// device-history-sync: An online source device serves a bounded E2EE bundle.
    /// Answers a relayed `HistoryRequest` from another device of this user by
    /// sealing a bounded window of the group's history to the request's ephemeral
    /// key, signing it, chunking it under
    /// [`dhs::MAX_CHUNK_BYTES`](protocol::device_history_sync::MAX_CHUNK_BYTES),
    /// and sending the `HistoryBundle` frames.
    pub(super) async fn on_history_request(
        &mut self,
        req: pb::HistoryRequest,
    ) -> Result<(), EngineError> {
        // The server sets `requester` from the authenticated sending stream.
        let Some(requester) = req.requester.as_ref() else {
            return Ok(());
        };
        let Some(requester_user) = requester.user_id.as_ref().map(UserId::from_pb) else {
            return Ok(());
        };
        // Only ever serve this user's own devices.
        if requester_user != self.user() {
            tracing::warn!("ignoring a history request from another user");
            return Ok(());
        }
        let Ok(requester_device) = DeviceId::try_from(requester.device_id.as_slice()) else {
            return Ok(());
        };
        // Never answer our own request echoed back.
        if requester_device == self.account.device_id {
            return Ok(());
        }
        // Must hold the group and the requester must be a member of it.
        let group_id = req.group_id.clone();
        let Some(group) = self.group_ref(&group_id) else {
            tracing::debug!("ignoring a history request for a group this device does not hold");
            return Ok(());
        };
        if verify::leaf_of(group, &requester_device).is_none() {
            tracing::warn!("ignoring a history request from a non-member device");
            return Ok(());
        }
        if req.recipient_hpke_key.is_empty() || req.request_id.len() != dhs::REQUEST_ID_LEN {
            tracing::warn!("ignoring a malformed history request");
            return Ok(());
        }

        // Walk the requested history and build the sealed, signed chunks: the
        // group's own chat, then, for the channels group, every channel's
        // posts tagged with their channel id (design B9).
        let mut sources = vec![HistorySource {
            chat: self.store().chat_of(&group_id)?,
            channel_id: None,
        }];
        let mut channel_reads = Vec::new();
        if self.store().is_channels_group(&group_id)? {
            for channel in self.store().channels()? {
                let read_up_to_seq = self.store().read_mark_seq(channel.chat)?;
                if read_up_to_seq > 0 {
                    channel_reads.push(pb::ChannelReadMark {
                        channel_id: channel.channel_id.to_vec(),
                        read_up_to_seq,
                    });
                }
                sources.push(HistorySource {
                    chat: channel.chat,
                    channel_id: Some(channel.channel_id),
                });
            }
        }
        // Profiles reach a new device from its own: every profile this device
        // holds, once, with the lobby's history.
        let profiles = if sources.first().map(|s| s.chat) == Some(crate::store::MAIN_CHAT) {
            self.known_profiles()?
        } else {
            Vec::new()
        };
        let chunks = self.seal_history(&req, &sources, &channel_reads, profiles)?;

        let chunk_count = chunks.len() as u32;
        tracing::info!(
            group = %hex16(&group_id),
            chunk_count,
            "serving history backfill"
        );
        for (index, sealed) in chunks.into_iter().enumerate() {
            self.send(Out::HistoryBundle(pb::HistoryBundle {
                recipient: Some(requester.clone()),
                group_id: group_id.clone(),
                request_id: req.request_id.clone(),
                sealed,
                chunk_index: index as u32,
                chunk_count,
                // The server fills `source` from the authenticated stream.
                source: None,
            }))
            .await?;
        }
        Ok(())
    }

    /// device-history-sync: The joiner merges history by order and de-duplicates.
    /// Receives a `HistoryBundle` chunk answering one of this device's own
    /// requests: looks up the stashed private key, verifies the source is a device
    /// of this user and a group member, verifies the source signature, opens the
    /// HPKE seal, and merges each message idempotently by `(sender, msg_id)` /
    /// `server_seq`. Drops the stashed key once every chunk has arrived.
    pub(super) async fn on_history_bundle(
        &mut self,
        bundle: pb::HistoryBundle,
    ) -> Result<(), EngineError> {
        let Ok(request_id) = <[u8; dhs::REQUEST_ID_LEN]>::try_from(bundle.request_id.as_slice())
        else {
            return Ok(());
        };
        // Only act on a bundle answering a request we actually made.
        let Some((group_id, public_key, private_key)) =
            self.history_requests.get(&request_id).and_then(|p| {
                (p.group_id == bundle.group_id).then(|| {
                    (
                        p.group_id.clone(),
                        p.public_key.clone(),
                        p.private_key.clone(),
                    )
                })
            })
        else {
            tracing::debug!("ignoring a history bundle that matches no outstanding request");
            return Ok(());
        };

        // The server sets `source` from the authenticated stream.
        let Some(source) = bundle.source.as_ref() else {
            return Ok(());
        };
        let Some(source_user) = source.user_id.as_ref().map(UserId::from_pb) else {
            return Ok(());
        };
        if source_user != self.user() {
            tracing::warn!("ignoring a history bundle from another user");
            return Ok(());
        }
        let Ok(source_device) = DeviceId::try_from(source.device_id.as_slice()) else {
            return Ok(());
        };

        // The source must be a member of the group; verify against its pinned leaf.
        let Some(group) = self.group_ref(&group_id) else {
            return Ok(());
        };
        let Some(leaf) = verify::leaf_of(group, &source_device) else {
            tracing::warn!("ignoring a history bundle from a non-member device");
            return Ok(());
        };
        let claim = verify::member_claim(group, LeafNodeIndex::new(leaf))
            .map_err(|e| crate::mls::MlsError::new("reading the source leaf", e))?;
        if claim.claimed.user != source_user {
            tracing::warn!("ignoring a history bundle whose leaf claims a different user");
            return Ok(());
        }
        let source_signature_key = claim.signature_key.clone();

        // Decode, verify the signature, and open the seal.
        let sealed = pb::SealedBundle::decode(bundle.sealed.as_slice())
            .map_err(|e| crate::mls::MlsError::new("decoding a sealed bundle", e))?;
        let transcript = dhs::sealed_bundle_transcript(
            &sealed.kem_output,
            &sealed.ciphertext,
            &request_id,
            &public_key,
            &group_id,
        );
        let provider = self.store().mls();
        let crypto = provider.crypto();
        crypto
            .verify_signature(
                CIPHERSUITE.signature_algorithm(),
                &transcript,
                &source_signature_key,
                &sealed.sender_signature,
            )
            .map_err(|e| crate::mls::MlsError::new("verifying a history bundle", e))?;
        let hpke = HpkeCiphertext {
            kem_output: sealed.kem_output.into(),
            ciphertext: sealed.ciphertext.into(),
        };
        let plaintext = crypto
            .hpke_open(
                CIPHERSUITE.hpke_config(),
                &hpke,
                &private_key,
                dhs::HPKE_INFO,
                &request_id,
            )
            .map_err(|e| crate::mls::MlsError::new("opening a history bundle", e))?;
        let payload = pb::HistoryPayload::decode(plaintext.as_slice())
            .map_err(|e| crate::mls::MlsError::new("decoding a history payload", e))?;

        // Merge the window. `insert_incoming_in` is idempotent (it de-duplicates
        // by `server_seq` and by `(sender_device, msg_id)`), so a chunk applied
        // twice, or a message already received live, is a no-op. A channel
        // post goes to its channel's chat, recorded unnamed when the directory
        // has not named it yet, as the live path does (design B9).
        let chat = self.store().chat_of(&group_id)?;
        let channels_group = self.store().is_channels_group(&group_id)?;
        // hidden-game-groups: Games in a chat are played in its hidden game
        // group, so a game backfilled into such a chat is one of its hidden
        // games, played on there.
        let games_hidden = self.chat_facts(&group_id).is_some();
        let now = self.now();
        let mut merged = 0usize;
        let mut skipped = 0usize;
        for message in &payload.messages {
            let chat = match dhs::history_target(&message.channel_id, channels_group) {
                Some(HistoryTarget::Group) => chat,
                Some(HistoryTarget::Channel(channel_id)) => {
                    self.store().ensure_channel(&channel_id, now)?.chat
                }
                None => {
                    skipped += 1;
                    continue;
                }
            };
            let Some(sender) = message.sender.as_ref() else {
                continue;
            };
            let Some(sender_user) = sender
                .user_id
                .as_ref()
                .map(|u| UserId::from_pb(u).to_string())
            else {
                continue;
            };
            let Ok(sender_device) = DeviceId::try_from(sender.device_id.as_slice()) else {
                continue;
            };
            let Ok(msg_id) = <[u8; 16]>::try_from(message.msg_id.as_slice()) else {
                continue;
            };
            let Some(content) = message.content.as_ref() else {
                continue;
            };
            let content_bytes = content.encode_to_vec();
            let accepted_at = message
                .accepted_at
                .as_ref()
                .map(certificate::from_timestamp)
                .unwrap_or(now);
            let outcome = self.store().insert_incoming_in(
                chat,
                &IncomingMessage {
                    server_seq: message.server_seq,
                    msg_id,
                    sender_user: &sender_user,
                    sender_device,
                    content: &content_bytes,
                    accepted_at,
                    received_at: now,
                    // Backfilled history is not a fresh unseen mention.
                    mentions_me: false,
                },
            )?;
            if matches!(outcome, InsertOutcome::Inserted(_)) {
                merged += 1;
            }
            // Backfilled game events join the game log: fold each into the
            // (chat, game_id) log exactly as the live path does, so a game
            // started before this device joined shows its board and can be
            // joined here. Idempotent by (chat, game_id, server_seq).
            if let Some(pb::content::Body::GameEvent(event)) = content.body.clone()
                && let Some(event) = crate::games::content::decode_game_event(event)
            {
                if games_hidden {
                    self.store().mark_hidden_game(chat, &event.game_id)?;
                }
                self.store().record_game_event(
                    chat,
                    message.server_seq,
                    &sender_user,
                    crate::clock::unix_millis(accepted_at),
                    &event,
                )?;
            }
        }

        // Backfilled history arrives as read as it was on the source: advance
        // the read mark, never backwards, to the newest merged message at or
        // below the source's mark. An older source sends 0: nothing is marked.
        self.store()
            .mark_chat_read_through_seq(chat, payload.read_up_to_seq)?;
        for mark in &payload.channel_reads {
            if let Some(HistoryTarget::Channel(channel_id)) =
                dhs::history_target(&mark.channel_id, channels_group)
            {
                let channel_chat = self.store().ensure_channel(&channel_id, now)?.chat;
                self.store()
                    .mark_chat_read_through_seq(channel_chat, mark.read_up_to_seq)?;
            }
        }

        self.merge_known_profiles(&payload.profiles)?;

        // A valid bundle arrived, so earlier history is no longer missing: clear
        // the floor (Notice clears once history is backfilled). An empty bundle
        // ("no earlier history exists") clears it too, so the notice does not
        // linger on a genuinely empty group.
        self.store().clear_history_floor(chat)?;

        // Record the chunk; drop the stashed key once the whole answer is in.
        if let Some(pending) = self.history_requests.get_mut(&request_id) {
            pending.applied.insert(bundle.chunk_index);
            if bundle.chunk_count > 0 && pending.applied.len() as u32 >= bundle.chunk_count {
                self.history_requests.remove(&request_id);
            }
        }
        tracing::info!(
            group = %hex16(&group_id),
            merged,
            skipped,
            "merged backfilled history"
        );
        self.emit(Event::ChatsChanged);
        Ok(())
    }

    /// Every profile this device holds, as a lobby backfill carries them
    /// (device-history-sync: Profiles reach a new device from its own).
    fn known_profiles(&self) -> Result<Vec<pb::KnownProfile>, EngineError> {
        Ok(self
            .store()
            .profiles()?
            .into_iter()
            .filter_map(|(user, profile)| {
                let user = UserId::parse(&user)?;
                Some(pb::KnownProfile {
                    user_id: Some(user.to_pb()),
                    profile: Some(crate::messaging::encode_profile_body(&profile)),
                })
            })
            .collect())
    }

    /// Stores each backfilled profile of a user this device has none for yet:
    /// one it holds came from that user's own device and wins.
    fn merge_known_profiles(&self, profiles: &[pb::KnownProfile]) -> Result<(), EngineError> {
        let now = self.now();
        for known in profiles {
            let (Some(user), Some(profile)) = (known.user_id.as_ref(), known.profile.as_ref())
            else {
                continue;
            };
            let user = UserId::from_pb(user);
            let key = user.to_string();
            if self.store().profile(&key)?.is_some() {
                continue;
            }
            let row = crate::messaging::decode_profile_body(profile.clone());
            self.store().set_profile(&key, &row, now)?;
            self.emit(Event::ProfileChanged {
                user,
                display_name: row.display_name,
                about: row.about,
            });
        }
        Ok(())
    }

    /// Derives a fresh ephemeral HPKE keypair for one request, returning
    /// `(private, public)` byte vectors (design B1).
    pub(super) fn derive_request_keypair(&self) -> Result<(Vec<u8>, Vec<u8>), EngineError> {
        let mut ikm = [0u8; 32];
        getrandom::fill(&mut ikm)
            .map_err(|e| crate::mls::MlsError::new("history keypair randomness", e))?;
        let keypair = self
            .store()
            .mls()
            .crypto()
            .derive_hpke_keypair(CIPHERSUITE.hpke_config(), &ikm)
            .map_err(|e| crate::mls::MlsError::new("deriving a history keypair", e))?;
        Ok((keypair.private.to_vec(), keypair.public))
    }

    /// Seals the history of each of `sources` (the group's own chat first, its
    /// read mark carried as a `server_seq`, design B7; then any channel chats,
    /// each message tagged with its channel id, design B9) to `recipient_key`,
    /// signs each sealed bundle with this device's MLS signature key, and
    /// splits the result into ordered chunks each under
    /// [`dhs::MAX_CHUNK_BYTES`]. A `recent_limit` of [`FULL_HISTORY`] walks
    /// each chat in pages with no message-count cap (design B6); any other
    /// value sends that many newest messages per chat, clamped to
    /// [`dhs::MAX_RECENT_WINDOW`]. Every chunk carries the read marks. Always
    /// returns at least one chunk (an empty one answers "no earlier history",
    /// so the joiner stops waiting).
    fn seal_history(
        &self,
        req: &pb::HistoryRequest,
        sources: &[HistorySource],
        channel_reads: &[pb::ChannelReadMark],
        profiles: Vec<pb::KnownProfile>,
    ) -> Result<Vec<Vec<u8>>, EngineError> {
        let recent_limit = req.recent_limit;
        // Keep sealed bundles well under the cap: HPKE adds a KEM output and an
        // AEAD tag, the signature adds ~64 bytes, and protobuf framing a little
        // more. One chat message is far smaller than this margin, so a single
        // over-budget message still seals as its own chunk.
        let budget = dhs::MAX_CHUNK_BYTES.saturating_sub(4096);
        let read_up_to_seq = match sources.first() {
            Some(source) => self.store().read_mark_seq(source.chat)?,
            None => 0,
        };
        // The read marks ride in every chunk; applying them is idempotent.
        let budget = budget.saturating_sub(
            channel_reads
                .iter()
                .map(|mark| mark.encoded_len() + 4)
                .sum::<usize>(),
        );
        // The profiles ride in the first chunk only; its budget leaves room.
        let mut first_budget =
            budget.saturating_sub(profiles.iter().map(|p| p.encoded_len() + 4).sum::<usize>());
        let mut profiles = Some(profiles);
        let mut seal = |messages: Vec<pb::HistoryMessage>| {
            self.seal_chunk(
                pb::HistoryPayload {
                    group_id: req.group_id.clone(),
                    messages,
                    read_up_to_seq,
                    channel_reads: channel_reads.to_vec(),
                    profiles: profiles.take().unwrap_or_default(),
                },
                &req.recipient_hpke_key,
                &req.request_id,
            )
        };

        let mut chunks = Vec::new();
        let mut batch: Vec<pb::HistoryMessage> = Vec::new();
        let mut batch_bytes = 0usize;
        for source in sources {
            let mut after_seq = 0u64;
            loop {
                let page = if recent_limit == FULL_HISTORY {
                    self.store()
                        .history_page_in(source.chat, after_seq, HISTORY_PAGE)?
                } else {
                    let limit = recent_limit.min(dhs::MAX_RECENT_WINDOW) as usize;
                    self.store().history_in(source.chat, limit)?
                };
                let last_page = recent_limit != FULL_HISTORY || page.len() < HISTORY_PAGE;
                if let Some(seq) = page.iter().filter_map(|m| m.server_seq).max() {
                    after_seq = seq;
                }
                for message in build_history_messages(&page, source.channel_id.as_ref()) {
                    let len = message.encoded_len();
                    if !batch.is_empty() && batch_bytes + len > first_budget {
                        chunks.push(seal(std::mem::take(&mut batch))?);
                        batch_bytes = 0;
                        first_budget = budget;
                    }
                    batch_bytes += len;
                    batch.push(message);
                }
                if last_page {
                    break;
                }
            }
            // pet-reactions: Reactions reach a new device.
            let reactions = self.store().accepted_reactions_in(source.chat)?;
            for message in build_history_messages(&reactions, source.channel_id.as_ref()) {
                let len = message.encoded_len();
                if !batch.is_empty() && batch_bytes + len > first_budget {
                    chunks.push(seal(std::mem::take(&mut batch))?);
                    batch_bytes = 0;
                    first_budget = budget;
                }
                batch_bytes += len;
                batch.push(message);
            }
        }
        // Flush the remainder (possibly empty) as the last chunk.
        chunks.push(seal(batch)?);
        Ok(chunks)
    }

    /// Seals and signs one chunk's [`pb::HistoryPayload`], returning the encoded
    /// [`pb::SealedBundle`] bytes for a `HistoryBundle.sealed`.
    fn seal_chunk(
        &self,
        payload: pb::HistoryPayload,
        recipient_key: &[u8],
        request_id: &[u8],
    ) -> Result<Vec<u8>, EngineError> {
        use openmls_traits::signatures::Signer as _;

        let group_id = payload.group_id.as_slice();
        let plaintext = payload.encode_to_vec();
        let ciphertext = self
            .store()
            .mls()
            .crypto()
            .hpke_seal(
                CIPHERSUITE.hpke_config(),
                recipient_key,
                dhs::HPKE_INFO,
                request_id,
                &plaintext,
            )
            .map_err(|e| crate::mls::MlsError::new("sealing a history bundle", e))?;
        let kem_output = ciphertext.kem_output.as_slice().to_vec();
        let ciphertext = ciphertext.ciphertext.as_slice().to_vec();
        let transcript = dhs::sealed_bundle_transcript(
            &kem_output,
            &ciphertext,
            request_id,
            recipient_key,
            group_id,
        );
        let signature = self
            .keys
            .mls_signer()
            .sign(&transcript)
            .map_err(|e| crate::mls::MlsError::new("signing a history bundle", e))?;
        Ok(pb::SealedBundle {
            kem_output,
            ciphertext,
            sender_signature: signature,
        }
        .encode_to_vec())
    }
}

/// One chat a source walks for a backfill: the group's own chat
/// (`channel_id: None`) or one channel of the channels group (design B9).
struct HistorySource {
    chat: i64,
    channel_id: Option<[u8; 16]>,
}

/// Builds the `HistoryMessage` window from stored messages: only those the server
/// has accepted (they have a `server_seq`) and whose content decodes, each with
/// the sender and timing metadata the joiner needs to order and de-duplicate,
/// tagged with `channel_id` when they are posts of that channel.
fn build_history_messages(
    stored: &[StoredMessage],
    channel_id: Option<&[u8; 16]>,
) -> Vec<pb::HistoryMessage> {
    let mut out = Vec::with_capacity(stored.len());
    for message in stored {
        let Some(server_seq) = message.server_seq else {
            continue;
        };
        let Some(user) = UserId::parse(&message.sender_user) else {
            continue;
        };
        let Ok(content) = pb::Content::decode(message.content.as_slice()) else {
            continue;
        };
        out.push(pb::HistoryMessage {
            server_seq,
            sender: Some(crate::membership::device_ref(&user, &message.sender_device)),
            msg_id: message.msg_id.to_vec(),
            accepted_at: message.accepted_at.map(certificate::timestamp),
            content: Some(content),
            channel_id: channel_id.map(|id| id.to_vec()).unwrap_or_default(),
        });
    }
    out
}

/// A short, log-safe tag for a group id (the first bytes, hex). Group ids are not
/// secret, but logging the whole thing is noise.
fn hex16(group_id: &[u8]) -> String {
    group_id
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A fresh random `request_id`.
fn random_request_id() -> Result<[u8; dhs::REQUEST_ID_LEN], EngineError> {
    let mut id = [0u8; dhs::REQUEST_ID_LEN];
    getrandom::fill(&mut id).map_err(|e| crate::mls::MlsError::new("request id randomness", e))?;
    Ok(id)
}
