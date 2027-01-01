//! Sending application messages with status (client-runtime: Send status;
//! Local message store; client-core task 6.2), and telling the UI what was
//! received (client-runtime: Events in order; task 6.3).
//!
//! Own messages are stored with their plaintext as `sending` before
//! anything is sent ([`crate::Client::send_text`] and friends). The engine
//! sends every stored `sending` message in the order it was written:
//!
//! - one that was sent before (its ciphertext and epoch are stored) goes out
//!   again byte for byte, so after a reconnect or a crash the server's dedup
//!   answers with the original result (message-delivery: Idempotent sends);
//! - one never sent, or rejected with `STALE_EPOCH` (which leaves no dedup
//!   record), is encrypted in the group's current epoch with the same
//!   `msg_id`, and its ciphertext stored in the same transaction.
//!
//! Nothing is sent while an own commit waits for its result or envelopes are
//! held (it would be in the old epoch), while the group is behind the epoch
//! the server last named, or while this device is stalled. OpenMLS encrypts
//! nothing while proposals are pending (the server's inactivity Removes): then
//! this device commits them first, which commit authority allows any member.

use std::sync::Arc;

use super::{Engine, EngineError, Job};
use crate::events::{Event, Message, MessageId, SendStatus};
use crate::messaging::{Decoded, Received};
use crate::mls::{MlsError, group as mls_group};
use crate::pb;
use crate::pb::client_frame::Frame as Out;
use crate::pb::envelope::Kind;
use crate::store::{OutgoingMessage, StoredMessage};
use openmls_traits::OpenMlsProvider as _;

impl Engine {
    /// Whether `message` is from a user this device has blocked (moderation: A
    /// blocked user is hidden, change `report-and-block`). Own messages are
    /// never suppressed; the sender read here is the envelope's authenticated
    /// `UserId`, never message text.
    fn sender_blocked(&self, message: &Message) -> bool {
        !message.own_user
            && self
                .store()
                .is_user_blocked(&message.sender.to_string())
                .unwrap_or(false)
    }

    /// Emits what receiving an application message produced.
    pub(super) fn emit_received(&self, received: Received) {
        // read-state-sync: a mark from another own device that arrived before
        // this message covers it now, so it arrives read.
        let read_elsewhere = match &received {
            Received::Message(message) => self
                .apply_mark_ahead(message.chat.0)
                .then_some(message.chat),
            _ => None,
        };
        match received {
            // A blocked sender's message is still stored (accepted means
            // durable), but omitted from the emitted history, so the app shows
            // nothing and raises no notification for it (moderation: A blocked
            // user is hidden).
            Received::Message(message) if self.sender_blocked(&message) => {}
            Received::Message(message) => self.emit(Event::Message(message)),
            Received::Profile { user, profile } => self.emit(Event::ProfileChanged {
                user,
                display_name: profile.display_name,
                about: profile.about,
            }),
            Received::Reaction { chat } => self.emit(Event::ReactionsChanged { chat }),
            Received::ChatRenamed => self.emit(Event::ChatsChanged),
            Received::ChannelsChanged { archived } => self.emit_archived(&archived),
            Received::GamePushChanged => {
                self.mark_game_push_dirty();
                self.emit(Event::ChatsChanged);
            }
            Received::GameUpdated {
                chat,
                game_id,
                result,
            } => {
                if let Some(message) = result.filter(|message| !self.sender_blocked(message)) {
                    self.emit(Event::Message(*message));
                }
                self.emit(Event::GameChanged { chat, game_id })
            }
            Received::Unreadable {
                sender,
                accepted_at,
                chat,
            } => self.emit(Event::Unreadable {
                sender,
                accepted_at,
                chat,
            }),
            Received::GameGroupRequest { .. }
            | Received::VyrdsAnswer { .. }
            | Received::Nothing => {}
            Received::GameGroupLinked { games } => {
                for game in games {
                    self.emit_received(game);
                }
                self.emit(Event::ChatsChanged);
            }
        }
        if let Some(chat) = read_elsewhere {
            self.emit(Event::ChatRead { chat });
            self.emit(Event::ChatsChanged);
        }
    }

    /// channels: Archiving a channel voids its unfinished games. Tells the app
    /// that the channels changed, and the games of those in `archived`.
    fn emit_archived(&self, archived: &[i64]) {
        for chat in archived {
            if let Err(error) = self.emit_games_changed(*chat) {
                tracing::warn!(%error, "cannot list an archived channel's games");
            }
        }
        self.emit(Event::ChatsChanged);
    }

    /// multi-group: queues the named group `group_id`'s current name as a
    /// `GroupSettings` in its chat (an admin device after devices were added to
    /// it); nothing for the lobby or when no name is set.
    pub(super) fn resend_named_name(&self, group_id: &[u8]) -> Result<(), EngineError> {
        let Some(row) = self.store().dm_by_group(group_id)? else {
            return Ok(());
        };
        let Some(name) = row.name.filter(|_| row.named) else {
            return Ok(());
        };
        let now = self.now();
        let content = match crate::messaging::encode_group_settings(Some(&name), now) {
            Ok(content) => content,
            Err(error) => {
                tracing::warn!(%error, "cannot re-send the group's name");
                return Ok(());
            }
        };
        let user = self.user().to_string();
        self.store().insert_outgoing_in(
            row.chat,
            &OutgoingMessage {
                msg_id: super::random_msg_id()?,
                sender_user: &user,
                sender_device: self.account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        Ok(())
    }

    /// channels: The channel directory. Queues the whole directory as a silent
    /// `ChannelDirectory` in the channels group's hidden chat; nothing for
    /// another group. Callers check this device is an admin of the group: the
    /// group is out of `self.groups` while a received commit's effects run, so
    /// it cannot be checked here.
    pub(super) fn resend_channel_directory(&self, group_id: &[u8]) -> Result<(), EngineError> {
        if !self.store().is_channels_group(group_id)? {
            return Ok(());
        }
        let Some(row) = self.store().dm_by_group(group_id)? else {
            return Ok(());
        };
        let entries: Vec<crate::store::DirectoryEntry> = self
            .store()
            .channels()?
            .into_iter()
            .filter_map(|c| {
                Some(crate::store::DirectoryEntry {
                    channel_id: c.channel_id,
                    name: c.name?,
                    archived: c.archived_at.is_some(),
                })
            })
            .collect();
        if entries.is_empty() {
            return Ok(());
        }
        let now = self.now();
        let content = match crate::messaging::encode_channel_directory(&entries, now) {
            Ok(content) => content,
            Err(error) => {
                tracing::warn!(%error, "cannot encode the channel directory");
                return Ok(());
            }
        };
        let user = self.user().to_string();
        self.store().insert_outgoing_in(
            row.chat,
            &OutgoingMessage {
                msg_id: super::random_msg_id()?,
                sender_user: &user,
                sender_device: self.account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        Ok(())
    }

    /// qa-fixes D2: a commit added devices, which never saw the profiles
    /// (they travel only when they change). Every device queues its own user's
    /// `Profile` if one is set (name, about or pet: activity-pet, One pet on every
    /// device). They go out through the outbox like any own
    /// message; receivers ignore an equal value. (The lobby has no settings
    /// to re-send: its name is fixed.)
    pub(super) fn resend_state(&self) -> Result<(), EngineError> {
        let now = self.now();
        let mut contents = Vec::new();
        if let Some(profile) = self.store().profile(&self.user().to_string())?
            && (profile.display_name.is_some()
                || profile.about.is_some()
                || profile.pet.is_some()
                || profile.games_off.is_some()
                || profile.vyrds_on.is_some()
                || profile.pipopipette_off.is_some())
        {
            match crate::messaging::encode_profile(&profile, now) {
                Ok(content) => contents.push(content),
                Err(error) => tracing::warn!(%error, "cannot re-send the profile"),
            }
        }
        let user = self.user().to_string();
        for content in contents {
            let msg_id = super::random_msg_id()?;
            let id = self.store().insert_outgoing(&OutgoingMessage {
                msg_id,
                sender_user: &user,
                sender_device: self.account.device_id,
                content: &content,
                created_at: now,
            })?;
            tracing::debug!(id = id.0, "queued a re-send of the group state");
        }
        Ok(())
    }

    /// Sends the stored own messages that are not in flight, oldest first,
    /// each in its chat's group (change `dms`). A chat that cannot send now
    /// holds its later messages, so their order stays; other chats go on.
    pub(super) async fn flush_outbox(&mut self) -> Result<(), EngineError> {
        if !self.step.idle() {
            return Ok(());
        }
        self.load_missing()?;
        let waiting: Vec<StoredMessage> = self
            .store()
            .outgoing_in_flight()?
            .into_iter()
            .filter(|m| !self.step.apps_in_flight.contains_key(&m.msg_id))
            .collect();
        let mut held = std::collections::BTreeSet::new();
        for message in waiting {
            // channels: Archiving a channel voids its unfinished games. A game
            // event still queued for it is never sent.
            if message.via_game_group
                && message.sent_epoch.is_none()
                && self
                    .store()
                    .channel_by_chat(message.chat)?
                    .is_some_and(|channel| channel.archived_at.is_some())
            {
                self.fail(message.id, "the channel was archived")?;
                self.store().drop_failed_via_game_group(message.chat)?;
                continue;
            }
            // hidden-game-groups: a chat's games wait for its hidden game group
            // apart from the chat's own messages.
            let lane = (message.chat, message.via_game_group);
            if held.contains(&lane) {
                continue;
            }
            let Some(group_id) = self.send_group_of(&message)? else {
                held.insert(lane);
                continue;
            };
            // no-games: An opted-out device stays silent in a game group.
            if message.sent_epoch.is_none() && self.games_off_blocks(&message)? {
                self.fail(message.id, "games are off")?;
                continue;
            }
            // A queued image: its blob goes up first, in a task of its own, and
            // nothing of its chat goes out until the server has it.
            if self.store().is_blob_pending(message.id)? {
                held.insert(lane);
                self.start_upload(&message, group_id)?;
                continue;
            }
            let Some(group) = self.group_ref(&group_id) else {
                held.insert(lane);
                continue;
            };
            let epoch = group.epoch().as_u64();
            // channels: Channel posts carry the channel id, inside the
            // encrypted content and in clear on the envelope; a channel's game
            // event carries it only inside (Games in a channel).
            let channel = self
                .store()
                .channel_by_chat(message.chat)?
                .map(|c| c.channel_id);
            let (sent_epoch, ciphertext) = match (message.sent_epoch, message.ciphertext.clone()) {
                (Some(sent_epoch), Some(ciphertext)) => (sent_epoch, ciphertext),
                _ => {
                    // After STALE_EPOCH, wait for the commits that moved the
                    // group on; keep the order of own messages.
                    if epoch < self.step.server_epochs.get(&group_id).copied().unwrap_or(0) {
                        held.insert(lane);
                        continue;
                    }
                    if group.pending_proposals().next().is_some() {
                        self.push_job(Job::CommitServerRemoves {
                            group_id: group_id.clone(),
                        });
                        held.insert(lane);
                        continue;
                    }
                    // client-runtime: Send status. A group this device cannot
                    // encrypt in holds only its own chat; the others go on.
                    match self.encrypt(&message, &group_id, epoch, channel.as_ref()) {
                        Ok(Some(ciphertext)) => (epoch, ciphertext),
                        Ok(None) => continue,
                        Err(EngineError::Mls(error)) => {
                            held.insert(lane);
                            self.step.mark_wedged(
                                &group_id,
                                format!("cannot encrypt at epoch {epoch}: {error}"),
                            );
                            continue;
                        }
                        Err(other) => return Err(other),
                    }
                }
            };
            let envelope = pb::Envelope {
                msg_id: message.msg_id.to_vec(),
                group_id,
                epoch: sent_epoch,
                kind: Kind::Application as i32,
                ciphertext,
                // message-deletion: a Delete carries its server-visible target,
                // so the server retracts the target's undelivered copies.
                deletes: crate::messaging::delete_target(&message.content),
                // push-silent-app-envelopes: mark a profile/group-settings/delete
                // envelope silent, so the server fires no visible wake push for a
                // device whose only backlog is content the receiver applies
                // silently.
                silent: crate::messaging::is_silent_content(&message.content),
                channel_id: channel
                    .filter(|_| {
                        // pet-reactions: Reactions are quiet. The server never
                        // learns which channel a reaction is in.
                        !message.via_game_group && !crate::messaging::is_reaction(&message.content)
                    })
                    .map(|id| id.to_vec())
                    .unwrap_or_default(),
                ..Default::default()
            };
            self.send(Out::Envelope(envelope)).await?;
            tracing::debug!(id = message.id.0, epoch = sent_epoch, "sent an own message");
            self.step.apps_in_flight.insert(message.msg_id, message.id);
        }
        Ok(())
    }

    /// The group the own message `message` can go out in now: its chat's
    /// group, or for a game event sent through the chat's hidden game group
    /// that group, once it is linked and its own settings went out first
    /// (hidden-game-groups: Games in a chat are played in its hidden game
    /// group).
    pub(super) fn send_group_of(
        &self,
        message: &StoredMessage,
    ) -> Result<Option<Vec<u8>>, EngineError> {
        if !message.via_game_group {
            return self.sendable_group(message.chat);
        }
        let parent = if message.chat == crate::store::MAIN_CHAT {
            self.main_id()
        } else {
            self.store()
                .dm_by_chat(message.chat)?
                .map(|row| row.group_id)
        };
        let Some(parent) = parent else {
            return Ok(None);
        };
        let Some(game_group) = self.store().game_group_of_parent(&parent)? else {
            return Ok(None);
        };
        let Some(row) = self.store().dm_by_group(&game_group)? else {
            return Ok(None);
        };
        if self.store().has_unsent_in(row.chat)?
            || !self.game_start_ready(message, &parent, &game_group)
        {
            return Ok(None);
        }
        self.sendable_group(row.chat)
    }

    /// Whether `group_id` has other people, and all of them are away: nobody
    /// could ever read a message sent now, so it waits for one of them
    /// (self-rejoin: A device returns without help). A game group is never held
    /// back: its referee is there.
    fn everyone_away(&self, group_id: &[u8]) -> bool {
        let Some(group) = self.group_ref(group_id) else {
            return false;
        };
        let own = self.user();
        !crate::mls::group::is_game(group.extensions())
            && !crate::membership::pause::away_users(group).is_empty()
            && crate::mls::verify::members(group)
                .iter()
                .all(|(_, claim)| *claim.user() == own)
    }

    /// The group an own message in `chat` can go out in now: the main group
    /// unless this device stalled; a DM once it is joined, open, not
    /// stalled, and one of the peer's devices is in it (app-ui: Open a DM,
    /// "sent once Bob's phone is added").
    fn sendable_group(&self, chat: i64) -> Result<Option<Vec<u8>>, EngineError> {
        if chat == crate::store::MAIN_CHAT {
            let Some(row) = self.store().group()? else {
                return Ok(None);
            };
            // A wedged group, or one this device was paused in, waits for its
            // return (group-membership: Orphaned device self-recovery).
            return Ok((row.stalled.is_none()
                && !self.step.wedged.contains_key(&row.group_id)
                && !self.paused_here(&row.group_id)
                && !self.everyone_away(&row.group_id))
            .then_some(row.group_id));
        }
        let Some(dm) = self.store().dm_by_chat(chat)? else {
            return Ok(None);
        };
        if !dm.joined
            || dm.closed_at.is_some()
            || dm.state.stalled.is_some()
            || self.step.wedged.contains_key(&dm.group_id)
            || self.paused_here(&dm.group_id)
            || self.everyone_away(&dm.group_id)
        {
            return Ok(None);
        }
        if dm.named {
            // multi-group: a named group sends once someone else is in it.
            let others = self
                .side_group(&dm.group_id)
                .is_some_and(|g| g.members().count() > 1);
            return Ok(others.then_some(dm.group_id));
        }
        let Some(peer) = crate::messaging::parse_user(&dm.peer) else {
            return Ok(None);
        };
        let has_peer = self
            .side_group(&dm.group_id)
            .is_some_and(|g| !crate::membership::leaves_of_user(g, &peer).is_empty());
        Ok(has_peer.then_some(dm.group_id))
    }

    /// Encrypts `message` in the current epoch of `group_id` and stores the
    /// ciphertext with it, in one transaction. `None` if it is too large to
    /// send: it is marked failed (message-content: Text only).
    fn encrypt(
        &mut self,
        message: &StoredMessage,
        group_id: &[u8],
        epoch: u64,
        channel: Option<&[u8; 16]>,
    ) -> Result<Option<Vec<u8>>, EngineError> {
        let store = Arc::clone(&self.shared.store);
        let content = match channel {
            Some(channel) => crate::messaging::with_channel_id(&message.content, channel),
            None => message.content.clone(),
        };
        let signer = self.keys.mls_signer();
        let Some(group) = self.groups.get_mut(group_id) else {
            return Ok(None);
        };
        let cap = protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;
        // message-padding: Application messages are padded to buckets. A
        // content no bucket holds is sent unpadded and fails the cap below.
        let padding = protocol::message_padding::application_bucket(content.len()).unwrap_or(0);
        let encrypted = store.transaction(|| -> Result<Vec<u8>, EngineError> {
            group
                .set_configuration(
                    store.mls().storage(),
                    &mls_group::join_config_padded(padding),
                )
                .map_err(|e| MlsError::new("setting the padding", e))?;
            let out = group
                .create_message(store.mls(), &signer, &content)
                .map_err(|e| MlsError::new("encrypting a message", e))?;
            let bytes = mls_group::wire(&out)?;
            if bytes.len() <= cap {
                store.record_sent(message.id, epoch, &bytes)?;
            }
            Ok(bytes)
        });
        let bytes = match encrypted {
            Ok(bytes) => bytes,
            Err(error) => {
                self.reload_group_in(group_id);
                return Err(error);
            }
        };
        if bytes.len() > cap {
            tracing::warn!(
                id = message.id.0,
                size = bytes.len(),
                "an own message is too large"
            );
            self.fail(message.id, "the message is too long")?;
            return Ok(None);
        }
        Ok(Some(bytes))
    }

    pub(super) fn fail(&self, id: MessageId, reason: &str) -> Result<(), EngineError> {
        self.store().mark_failed(id, reason)?;
        self.emit(Event::SendStatus {
            id,
            status: SendStatus::Failed {
                reason: reason.to_owned(),
            },
        });
        let Some(stored) = self.store().message(id)? else {
            return Ok(());
        };
        match crate::messaging::decode(&stored.content).body {
            // la-pipopipette: One move in flight per game. A failed game event
            // no longer holds the board, so the open board re-reads it.
            Decoded::GameEvent(ev) => self.emit(Event::GameChanged {
                chat: crate::events::ChatId(stored.chat),
                game_id: ev.game_id,
            }),
            // game-push: Devices register sealed to the referee. A registration
            // that never went out counts as not sent, so it is due again.
            Decoded::SealedToReferee(_) => {
                if let Some(row) = self.store().dm_by_chat(stored.chat)? {
                    self.store().set_game_push_sent(&row.group_id, None)?;
                    self.mark_game_push_dirty();
                    tracing::info!(chat = stored.chat, "a game push registration failed");
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The result for an own application message, if `result` is one.
    pub(super) fn on_app_result(&mut self, result: &pb::SendResult) -> Result<bool, EngineError> {
        let Ok(msg_id) = <[u8; 16]>::try_from(result.msg_id.as_slice()) else {
            return Ok(false);
        };
        let Some(id) = self.step.apps_in_flight.remove(&msg_id) else {
            return Ok(false);
        };
        // delete-unsent: the user may have cleared this message while its
        // envelope was in flight; its row is gone, so there is nothing to
        // record (accept or reject). It was never shown as delivered.
        if self.store().message(id)?.is_none() {
            return Ok(true);
        }
        match &result.result {
            Some(pb::send_result::Result::Accepted(accepted)) => {
                let at = accepted
                    .accepted_at
                    .as_ref()
                    .map(crate::identity::certificate::from_timestamp)
                    .unwrap_or_else(|| self.now());
                self.store().mark_accepted(id, accepted.server_seq, at)?;
                tracing::debug!(
                    id = id.0,
                    server_seq = accepted.server_seq,
                    "own message accepted"
                );
                self.emit(Event::SendStatus {
                    id,
                    status: SendStatus::Accepted,
                });
                self.apply_own(id)?;
            }
            Some(pb::send_result::Result::Rejected(rejected)) => {
                let reason = pb::RejectionReason::try_from(rejected.reason)
                    .unwrap_or(pb::RejectionReason::Unspecified);
                if reason == pb::RejectionReason::StaleEpoch {
                    // client-runtime: Send status. Catch up, then encrypt
                    // again with the same msg_id.
                    tracing::info!(
                        id = id.0,
                        current_epoch = rejected.current_epoch,
                        "own message was stale; resending after catching up"
                    );
                    self.store().clear_sent(id)?;
                    let group = match self.store().message(id)? {
                        Some(message) => self.send_group_of(&message)?,
                        None => self.sendable_group(crate::store::MAIN_CHAT)?,
                    };
                    if let Some(group_id) = group {
                        let hint = self.step.server_epochs.entry(group_id).or_default();
                        *hint = (*hint).max(rejected.current_epoch);
                    }
                } else {
                    tracing::warn!(
                        id = id.0,
                        reason = reason.as_str_name(),
                        "own message rejected"
                    );
                    self.fail(id, reason.as_str_name())?;
                }
            }
            None => {}
        }
        Ok(true)
    }

    /// An own profile, group settings or delete the server accepted applies
    /// here too (the user's other devices apply it when they receive it).
    fn apply_own(&mut self, id: MessageId) -> Result<(), EngineError> {
        let Some(stored) = self.store().message(id)? else {
            return Ok(());
        };
        let now = self.now();
        match crate::messaging::decode(&stored.content).body {
            Decoded::Delete(del) => self.apply_own_delete(&stored, del)?,
            // Every own profile setter stores its row before sending, so a
            // stored row is at least as new as the one accepted here: applying
            // an older accepted one would undo a change made since.
            Decoded::Profile(profile) => {
                let user = self.user();
                if self.store().profile(&user.to_string())?.is_none() {
                    self.store().set_profile(&user.to_string(), &profile, now)?;
                    if profile.games_off.is_some() || profile.pipopipette_off.is_some() {
                        self.games_off_pass()?;
                    }
                    self.emit(Event::ProfileChanged {
                        user,
                        display_name: profile.display_name,
                        about: profile.about,
                    });
                }
            }
            Decoded::GroupSettings {
                name: Some(name), ..
            } => {
                // multi-group: a named group's name applies here too; the
                // lobby's name is fixed.
                if stored.chat != crate::store::MAIN_CHAT
                    && let Some(group_id) =
                        self.store().dm_by_chat(stored.chat)?.map(|g| g.group_id)
                    && self.admin_in(&group_id)
                    && self.store().set_named_name(&group_id, &name)?
                {
                    self.emit(Event::ChatsChanged);
                }
            }
            Decoded::ChannelDirectory(entries) => {
                if let Some(seq) = stored.server_seq {
                    let archived = self.store().mark_channels_archived(&entries, seq)?;
                    if !archived.is_empty() {
                        self.emit_archived(&archived);
                    }
                }
            }
            Decoded::GameEvent(ev) => {
                // la-pipopipette: this device's own accepted game event folds in
                // locally too, at the server_seq the server assigned it, so the
                // sender's board matches every peer's. The GameStart tile shows
                // from the message list; join/move/resign refresh the open card.
                if let Some(seq) = stored.server_seq {
                    let accepted_at_ms =
                        crate::clock::unix_millis(stored.accepted_at.unwrap_or_else(|| self.now()));
                    self.store().record_game_event(
                        stored.chat,
                        seq,
                        &self.user().to_string(),
                        accepted_at_ms,
                        &ev,
                    )?;
                    // The event that finished the game re-posts the card as
                    // its result (la-pipopipette: A finished game re-posts its
                    // result card), so the chat view reloads to show it.
                    if let Some(
                        message @ crate::events::Message {
                            body: crate::events::MessageBody::Game { result: true, .. },
                            ..
                        },
                    ) = crate::messaging::to_message(self.store(), &stored, &self.user())
                    {
                        self.emit(Event::Message(message));
                    }
                    self.emit(Event::GameChanged {
                        chat: crate::events::ChatId(stored.chat),
                        game_id: ev.game_id,
                    });
                    // vyrds-games: A device announces its Vyrds key. An own
                    // start in a chat that had no game group yet: the key
                    // follows it.
                    if ev.kind == crate::games::GameKind::Vyrds {
                        self.vyrds_pass()?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// message-deletion: applies this device's own accepted delete — marks the
    /// target a tombstone (dropping its plaintext everywhere, DMs included, so
    /// there is nothing to reveal), emits the tombstone, erases any decrypted
    /// media copy from the cache, and purges the blob of a deleted media message
    /// at once with `Blobs.DeleteBlob` (Deleting media and replies).
    fn apply_own_delete(
        &mut self,
        stored: &StoredMessage,
        del: crate::messaging::DeleteContent,
    ) -> Result<(), EngineError> {
        let is_group = if stored.chat == crate::store::MAIN_CHAT {
            true
        } else {
            self.store()
                .dm_by_chat(stored.chat)?
                .map(|dm| dm.named)
                .unwrap_or(false)
        };
        let by_admin = is_group
            && (del.target_user != self.user() || del.target_device != self.account.device_id);
        // Capture the target's blob before its plaintext is replaced.
        let target_blob = match self
            .store()
            .chat_message_by_ref(&del.target_device, &del.target_msg_id)?
        {
            Some(target_id) => self
                .store()
                .message(target_id)?
                .and_then(|m| crate::messaging::blob_of(&m.content)),
            None => None,
        };
        let tombstone_id = match self.store().mark_deleted_by_ref(
            &del.target_device,
            &del.target_msg_id,
            by_admin,
            &stored.content,
        )? {
            Some(target_id) => {
                self.store().hide_message(stored.id)?;
                target_id
            }
            None => {
                self.store().mark_delete_tombstone(stored.id, by_admin)?;
                stored.id
            }
        };
        let own_user = self.user();
        if let Some(message) = self
            .store()
            .message(tombstone_id)?
            .and_then(|stored| crate::messaging::to_message(self.store(), &stored, &own_user))
            && !self.sender_blocked(&message)
        {
            self.emit(Event::Message(message));
        }
        // message-deletion: Deleting media and replies. Purge the one stored
        // blob at once; a no-op when it already expired.
        if let Some(blob_id) = &target_blob {
            // client-runtime: Deleted media is wiped from the cache. Erase this
            // device's own decrypted copy everywhere, DMs included.
            self.wipe_cached_media(self.store(), blob_id)?;
            if let Some(group_id) = self.group_id_of_chat(stored.chat)? {
                self.push_job(Job::PurgeBlob {
                    group_id,
                    blob_id: blob_id.clone(),
                });
            }
        }
        Ok(())
    }

    /// The group id of chat `chat`: the main group, or a DM/named group's.
    fn group_id_of_chat(&self, chat: i64) -> Result<Option<Vec<u8>>, EngineError> {
        if chat == crate::store::MAIN_CHAT {
            Ok(self.store().group()?.map(|row| row.group_id))
        } else {
            Ok(self.store().dm_by_chat(chat)?.map(|dm| dm.group_id))
        }
    }
}
