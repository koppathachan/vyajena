//! no-games: what this device does about users who turned games off (change
//! `no-games-switch`): declining invites and staying silent while its own user
//! has games off, and, on an admin device, removing opted-out members from the
//! game groups it administers.

use std::time::SystemTime;

use protocol::hidden_game_groups::SyncAction;

use super::step::switches::{GameSettings, GameSwitch};
use super::{Engine, EngineError, Job};
use crate::events::{ChatId, Event, UserId};
use crate::games::content::{DecodedGameEvent, GameAction, GameKind};
use crate::games::opt_out;
use crate::store::{MAIN_CHAT, OutgoingMessage, StoredMessage};

impl Engine {
    /// When this device's user turned games off, if they did.
    pub(super) fn own_games_off_at(&self) -> Result<Option<i64>, EngineError> {
        let profile = self.store().profile(&self.user().to_string())?;
        Ok(profile
            .filter(|p| p.games_off == Some(true))
            .map(|p| p.games_off_at.unwrap_or(0)))
    }

    /// The game settings of this device's user (no-games: Each game has its
    /// own switch).
    pub(super) fn own_game_settings(&self) -> Result<GameSettings, EngineError> {
        let profile = self.store().profile(&self.user().to_string())?;
        Ok(profile.map_or_else(GameSettings::default, |p| {
            GameSettings::from_profile(p.games_off, p.pipopipette_off, p.vyrds_on)
        }))
    }

    /// Whether the outbox holds back `message` (no-games: An opted-out device
    /// stays silent in a game group): its user has games off, it goes into a
    /// game group, and it was queued after games went off. A resign queued
    /// while turning games off goes out before the `Profile`.
    pub(super) fn games_off_blocks(&self, message: &StoredMessage) -> Result<bool, EngineError> {
        let Some(off_at) = self.own_games_off_at()? else {
            return Ok(false);
        };
        if message.chat == MAIN_CHAT {
            return Ok(false);
        }
        let in_game_group = self
            .store()
            .dm_by_chat(message.chat)?
            .is_some_and(|row| row.game);
        // game-exit: A played game can be left while the referee is away. A
        // device with every game off seals nothing to the referee but that.
        if matches!(
            crate::messaging::decode(&message.content).body,
            crate::messaging::Decoded::VyrdsToReferee(_)
        ) {
            return Ok(false);
        }
        Ok(in_game_group && crate::clock::unix_millis(message.created_at) > off_at)
    }

    /// Acts on every game setting this device holds: declines the own user's
    /// open invites while they do not play Pipopipette, and removes the members
    /// who have every game off from the game groups this device administers.
    /// The hidden game groups are kept in sync here too (hidden-game-groups:
    /// The games switch is the only consent), and the chats whose queued games
    /// wait for one get it.
    pub(super) fn games_off_pass(&mut self) -> Result<(), EngineError> {
        self.retry_game_group_links()?;
        let settings = self.own_game_settings()?;
        if !settings.plays(GameSwitch::Pipopipette) {
            self.decline_invites(settings)?;
        }
        if !settings.games_off {
            self.resign_left_games()?;
        }
        self.vyrds_pass()?;
        self.remove_opted_out()?;
        self.game_sync_pass()?;
        self.ensure_game_groups()
    }

    /// no-games: An opted-out device declines invites. One `GameResign` per
    /// game that names this user and that they have neither joined nor
    /// declined. With every game off none goes into a game group, where the
    /// device stays silent; with Pipopipette alone off (no-games: Each game has
    /// its own switch) the device is still in the hidden game groups, and a
    /// game played there is declined there. Every game the store folds is a
    /// Pipopipette game.
    fn decline_invites(&mut self, settings: GameSettings) -> Result<(), EngineError> {
        let own = self.user();
        let mut chats = vec![MAIN_CHAT];
        for row in self.store().dms()? {
            if !row.game && !row.channels_group && row.closed_at.is_none() {
                chats.push(row.chat);
            }
        }
        for channel in self.store().channels()? {
            chats.push(channel.chat);
        }
        let now = self.now();
        for chat in chats {
            for game_id in self.store().games_in_chat(chat)? {
                let Some(game) = self.store().game(chat, &game_id)? else {
                    continue;
                };
                let sending = self.store().own_game_resign_sending(chat, &game_id)?;
                if opt_out::declines(true, &own, &game, sending) {
                    let via_game_group =
                        !settings.games_off && self.store().is_hidden_game(chat, &game_id)?;
                    self.queue_resign(chat, game_id, GameKind::Pipopipette, via_game_group, now)?;
                }
            }
        }
        Ok(())
    }

    /// game-exit: Every game has a way out on this device. The rules ignore the
    /// `GameResign` of a member who claimed an open seat while the game still
    /// waits, so one is sent again when a Pipopipette game the user left is
    /// played with them in it.
    fn resign_left_games(&mut self) -> Result<(), EngineError> {
        let own = self.user();
        let now = self.now();
        for (chat, game_id) in self.store().games_left()? {
            let Some(game) = self.store().game(chat, &game_id)? else {
                continue;
            };
            let sending = self.store().own_game_resign_sending(chat, &game_id)?;
            if super::step::game_exit::left_game_resigns(&own, &game, sending) {
                self.queue_resign(chat, game_id, GameKind::Pipopipette, true, now)?;
            }
        }
        Ok(())
    }

    pub(super) fn queue_resign(
        &self,
        chat: i64,
        game_id: [u8; 16],
        kind: GameKind,
        via_game_group: bool,
        now: SystemTime,
    ) -> Result<(), EngineError> {
        let event = DecodedGameEvent {
            game_id,
            kind,
            action: GameAction::Resign,
        };
        let content = match crate::messaging::encode_game(&event, now) {
            Ok(content) => content,
            Err(error) => {
                tracing::warn!(%error, "cannot decline a game");
                return Ok(());
            }
        };
        let user = self.user().to_string();
        let message = OutgoingMessage {
            msg_id: super::random_msg_id()?,
            sender_user: &user,
            sender_device: self.account.device_id,
            content: &content,
            created_at: now,
        };
        if via_game_group {
            self.store()
                .insert_outgoing_via_game_group(chat, &message)?;
        } else {
            self.store().insert_outgoing_in(chat, &message)?;
        }
        tracing::info!(
            chat,
            via_game_group,
            "queued a resign for a game this user does not play"
        );
        Ok(())
    }

    /// no-games: Admin devices remove opted-out members from game groups. For
    /// each open game group this user administers, a Remove of every member
    /// whose profile has games off. A Remove that did not land (the member is
    /// still there and none is queued or committing) is queued again after
    /// [`opt_out::REMOVAL_RETRY`]; the notice waits for the merge
    /// ([`Engine::games_off_removed`]).
    pub(super) fn remove_opted_out(&mut self) -> Result<(), EngineError> {
        let own = self.user();
        let now = self.now();
        let mut pending = std::collections::BTreeMap::new();
        for row in self.store().dms()? {
            // A linked hidden game group is kept by the sync pass instead.
            if !row.game
                || !row.joined
                || row.closed_at.is_some()
                || !self.admin_in(&row.group_id)
                || self.store().game_group_parent(&row.group_id)?.is_some()
            {
                continue;
            }
            let Some(group) = self.side_group(&row.group_id) else {
                continue;
            };
            let mut users: Vec<UserId> = crate::mls::verify::members(group)
                .into_iter()
                .map(|(_, claim)| claim.user().clone())
                .filter(|user| *user != own)
                .collect();
            users.sort();
            users.dedup();
            for user in users {
                let off = self
                    .store()
                    .profile(&user.to_string())?
                    .and_then(|p| p.games_off)
                    .unwrap_or(false);
                if !off {
                    continue;
                }
                let key = (row.group_id.clone(), user.to_string());
                let queued_at = self.games_off_removing.get(&key).copied();
                let busy = self.games_off_remove_busy(&row.group_id, &user);
                let since = queued_at.map(|at| now.duration_since(at).unwrap_or_default());
                if opt_out::removal_due(busy, since) {
                    tracing::info!(chat = row.chat, "removing a member who turned games off");
                    self.push_job(Job::RemoveFromGroup {
                        group_id: row.group_id.clone(),
                        user,
                        reply: None,
                        after: None,
                    });
                    pending.insert(key, now);
                } else if let Some(at) = queued_at {
                    pending.insert(key, at);
                }
            }
        }
        self.games_off_removing = pending;
        Ok(())
    }

    /// Whether a Remove of `user` from `group_id` is queued or committing.
    fn games_off_remove_busy(&self, group_id: &[u8], user: &UserId) -> bool {
        let removes = |job: &Job| {
            matches!(job, Job::RemoveFromGroup { group_id: g, user: u, .. }
                if g.as_slice() == group_id && u == user)
        };
        self.jobs.iter().any(removes)
            || self
                .step
                .own_commit
                .as_ref()
                .is_some_and(|own| removes(&own.job))
    }

    /// Whether a Remove queued for an opted-out member may be due again: one
    /// is pending and none of the pending ones is queued or committing. Cheap
    /// enough for every tick.
    pub(super) fn games_off_retry_due(&self) -> bool {
        let now = self.now();
        self.games_off_removing
            .iter()
            .any(|((group_id, user), at)| {
                let since = now.duration_since(*at).unwrap_or_default();
                UserId::parse(user).is_some_and(|user| {
                    opt_out::removal_due(self.games_off_remove_busy(group_id, &user), Some(since))
                })
            })
    }

    /// After this device's own commit in `group_id` merged: each opted-out
    /// member it removed is reported once, on this device only, now that the
    /// Remove has landed. A removal from a hidden game group by the sync pass
    /// is reported under the group's chat.
    pub(super) fn games_off_removed(&mut self, group_id: &[u8], removed: &[UserId]) {
        let Ok(Some(row)) = self.store().dm_by_group(group_id) else {
            return;
        };
        let parent_chat = self.parent_facts(group_id).map(|facts| facts.chat);
        for user in removed {
            let key = (group_id.to_vec(), user.to_string());
            let synced = self
                .game_sync_pending
                .remove(&(group_id.to_vec(), SyncAction::Remove(user.to_string())))
                .is_some();
            let chat = if self.games_off_removing.remove(&key).is_some() {
                Some(row.chat)
            } else if synced && self.user_games_off(user) {
                parent_chat
            } else {
                None
            };
            if let Some(chat) = chat {
                self.emit(Event::GamesOffRemoved {
                    chat: ChatId(chat),
                    user: user.clone(),
                });
            }
        }
    }

    /// Whether `user`'s pinned profile has games off.
    pub(super) fn user_games_off(&self, user: &UserId) -> bool {
        self.store()
            .profile(&user.to_string())
            .ok()
            .flatten()
            .and_then(|profile| profile.games_off)
            .unwrap_or(false)
    }
}
