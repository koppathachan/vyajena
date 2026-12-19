//! no-games: what this device does about users who turned games off (change
//! `no-games-switch`): declining invites and staying silent while its own user
//! has games off, and, on an admin device, removing opted-out members from the
//! game groups it administers.

use std::time::SystemTime;

use super::{Engine, EngineError, Job};
use crate::events::{ChatId, Event, UserId};
use crate::games::content::{DecodedGameEvent, GameAction};
use crate::games::opt_out;
use crate::store::{MAIN_CHAT, OutgoingMessage, StoredMessage};

impl Engine {
    /// When this device's user turned games off, if they did.
    fn own_games_off_at(&self) -> Result<Option<i64>, EngineError> {
        let profile = self.store().profile(&self.user().to_string())?;
        Ok(profile
            .filter(|p| p.games_off == Some(true))
            .map(|p| p.games_off_at.unwrap_or(0)))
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
        Ok(in_game_group && crate::clock::unix_millis(message.created_at) > off_at)
    }

    /// Acts on every games-off setting this device holds: declines the own
    /// user's open invites while their games are off, and removes opted-out
    /// members from the game groups this device administers.
    pub(super) fn games_off_pass(&mut self) -> Result<(), EngineError> {
        if self.own_games_off_at()?.is_some() {
            self.decline_invites()?;
        }
        self.remove_opted_out()
    }

    /// no-games: An opted-out device declines invites. One `GameResign` per
    /// game that names this user and that they have neither joined nor
    /// declined; none into a game group, where the device stays silent.
    fn decline_invites(&mut self) -> Result<(), EngineError> {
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
                    self.queue_resign(chat, game_id, now)?;
                }
            }
        }
        Ok(())
    }

    fn queue_resign(
        &self,
        chat: i64,
        game_id: [u8; 16],
        now: SystemTime,
    ) -> Result<(), EngineError> {
        let event = DecodedGameEvent {
            game_id,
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
        self.store().insert_outgoing_in(
            chat,
            &OutgoingMessage {
                msg_id: super::random_msg_id()?,
                sender_user: &user,
                sender_device: self.account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        tracing::info!(chat, "declined a game invite: games are off");
        Ok(())
    }

    /// no-games: Admin devices remove opted-out members from game groups. For
    /// each open game group this user administers, a Remove of every member
    /// whose profile has games off, once per member while it is pending; the
    /// reason shows on this device only.
    fn remove_opted_out(&mut self) -> Result<(), EngineError> {
        let own = self.user();
        let mut removing = std::collections::BTreeSet::new();
        for row in self.store().dms()? {
            if !row.game || !row.joined || row.closed_at.is_some() || !self.admin_in(&row.group_id)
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
                removing.insert(key.clone());
                if self.games_off_removing.contains(&key) {
                    continue;
                }
                tracing::info!(chat = row.chat, "removing a member who turned games off");
                self.push_job(Job::RemoveFromGroup {
                    group_id: row.group_id.clone(),
                    user: user.clone(),
                    reply: None,
                    after: None,
                });
                self.emit(Event::GamesOffRemoved {
                    chat: ChatId(row.chat),
                    user,
                });
            }
        }
        self.games_off_removing = removing;
        Ok(())
    }
}
