//! vyrds-games: what this device does on its own about Vyrds games (change
//! `vyrds-games`): declining invites while its user has Vyrds off, and posting
//! its device key in the game groups where its user plays.

use super::step::switches::GameSwitch;
use super::step::vyrds as rule;
use super::{Engine, EngineError};
use crate::games::content::GameKind;
use crate::store::MAIN_CHAT;

impl Engine {
    /// Acts on every Vyrds game this device holds. vyrds-games: Only Vyrds
    /// players are offered and invited: one `GameResign` per game that names
    /// this user while they have Vyrds off. vyrds-games: A device announces its
    /// Vyrds key: the key goes into the game group of each chat where the user
    /// takes part in a Vyrds game, when it is due there.
    pub(super) fn vyrds_pass(&mut self) -> Result<(), EngineError> {
        let own = self.user();
        let settings = self.own_game_settings()?;
        let plays = settings.plays(GameSwitch::Vyrds);
        let now = self.now();
        let mut chats = vec![MAIN_CHAT];
        for row in self.store().dms()? {
            if !row.game && !row.channels_group && row.closed_at.is_none() {
                chats.push(row.chat);
            }
        }
        for chat in chats {
            let mut takes_part = false;
            for game_id in self.store().vyrds_games_in_chat(chat)? {
                let Some(seats) = self.store().vyrds_seats(chat, &game_id)? else {
                    continue;
                };
                let sending = self.store().own_game_resign_sending(chat, &game_id)?;
                if rule::declines(plays, &own, &seats, sending) {
                    let via_game_group =
                        !settings.games_off && self.store().is_hidden_game(chat, &game_id)?;
                    self.queue_resign(chat, game_id, GameKind::Vyrds, via_game_group, now)?;
                }
                takes_part |= rule::takes_part(&own, &seats);
            }
            if takes_part && plays {
                self.post_vyrds_key(chat);
            }
        }
        Ok(())
    }

    /// Posts this device's Vyrds key in the hidden game group of `chat`, if
    /// this device is in one and the key is due there.
    fn post_vyrds_key(&self, chat: i64) {
        let posted = (|| -> Result<bool, crate::ClientError> {
            let store = self.store();
            let parent = if chat == MAIN_CHAT {
                store.group()?.map(|group| group.group_id)
            } else {
                store.dm_by_chat(chat)?.map(|row| row.group_id)
            };
            let Some(game_group) = parent
                .map(|parent| store.game_group_of_parent(&parent))
                .transpose()?
                .flatten()
            else {
                return Ok(false);
            };
            if !store
                .dm_by_group(&game_group)?
                .is_some_and(|row| row.joined)
            {
                return Ok(false);
            }
            crate::vyrds::device_key::post_if_due(
                &self.shared,
                &self.account,
                &game_group,
                self.now(),
            )
        })();
        if let Err(error) = posted {
            tracing::warn!(%error, "posting the Vyrds device key failed");
        }
    }
}
