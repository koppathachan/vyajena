//! vyrds-games: what this device does on its own about Vyrds games (change
//! `vyrds-games`): declining invites while its user has Vyrds off, posting its
//! device key in the game groups where its user plays, keeping the referee's
//! answers and asking for its view when it holds none.

use protocol::vyrds_games::SeatPhase;

use super::step::game_exit as exit_rule;
use super::step::switches::GameSwitch;
use super::step::vyrds as rule;
use super::{Engine, EngineError};
use crate::games::content::{GAME_ID_LEN, GameKind};
use crate::store::MAIN_CHAT;
use crate::vyrds::seal::{Ask, FromReferee, Party, open_reply};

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
            let mut seated = Vec::new();
            let mut watched = Vec::new();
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
                if let Err(error) = crate::vyrds::leave::resign_if_due(
                    &self.shared,
                    &self.account,
                    chat,
                    &game_id,
                    now,
                ) {
                    tracing::warn!(chat, %error, "resigning a Vyrds game failed");
                }
                takes_part |= rule::takes_part(&own, &seats);
                if seats.phase() == SeatPhase::Active {
                    if seats.is_player(&own) {
                        seated.push(game_id);
                    } else {
                        watched.push(game_id);
                    }
                }
            }
            if !plays || !(takes_part || !watched.is_empty()) {
                continue;
            }
            let Some(group_id) = self.store().joined_game_group_of_chat(chat)? else {
                continue;
            };
            if takes_part {
                let key_posted_now = self.post_vyrds_key(&group_id);
                for game_id in seated {
                    self.sync_vyrds_view(chat, &group_id, &game_id, key_posted_now);
                }
            }
            for game_id in watched {
                self.sync_watched_table(chat, &group_id, &game_id);
            }
        }
        Ok(())
    }

    /// vyrds-games: The referee is the judge of a Vyrds game. Keeps the answer
    /// the referee of the game group `group_id` sent: the table with no rack,
    /// and this device's own part when one is addressed to it and opens.
    pub(super) fn on_vyrds_answer(
        &mut self,
        group_id: &[u8],
        answer: &FromReferee,
        message: crate::events::MessageId,
        seq: u64,
    ) -> Result<(), EngineError> {
        let Ok(game_id) = <[u8; GAME_ID_LEN]>::try_from(answer.game_id.as_slice()) else {
            return Ok(());
        };
        let Some(chat) = self.parent_facts(group_id).map(|facts| facts.chat) else {
            return Ok(());
        };
        let Some(seats) = self.store().vyrds_seats(chat, &game_id)? else {
            tracing::info!(chat, "dropped a Vyrds answer for an unknown game");
            return Ok(());
        };
        // vyrds-games: The public view carries no rack.
        if !answer.public_view.is_empty()
            && !crate::vyrds::view::public_view_is_clean(&answer.public_view)
        {
            tracing::warn!(
                chat,
                public_view_bytes = answer.public_view.len(),
                "dropped a Vyrds answer whose public view holds a rack or cannot be read"
            );
            return Ok(());
        }
        let own = self.user();
        let device = self.account.device_id;
        let reply = answer
            .sealed
            .iter()
            .find(|part| part.device_id == device)
            .and_then(|part| {
                let key = crate::vyrds::device_key::device_key(self.shared.key_store.as_ref())
                    .map_err(|error| tracing::warn!(%error, "no Vyrds device key"))
                    .ok()?;
                open_reply(
                    &key.private_key,
                    &Party {
                        group_id,
                        user: &own,
                        device: &device,
                    },
                    &game_id,
                    part,
                )
                .map_err(|error| tracing::info!(chat, %error, "a Vyrds part did not open"))
                .ok()
            });
        let stored = self.store().vyrds_table(chat, &game_id)?;
        let Some(mut table) = rule::merge_answer(
            stored.as_ref(),
            answer.move_number,
            &answer.public_view,
            reply.as_ref().map(|reply| rule::OwnPart {
                view: &reply.view,
                refusal: &reply.refusal,
                ruleset: &reply.ruleset,
            }),
        ) else {
            tracing::info!(chat, "dropped an old Vyrds answer");
            return Ok(());
        };
        table.take_public_ruleset(&answer.ruleset);
        let answered = reply
            .as_ref()
            .map_or(&[][..], |reply| reply.request_id.as_slice());
        let watcher_answered =
            rule::watcher_sync_answered(seats.is_player(&own), !answer.public_view.is_empty());
        let plays = self.own_game_settings()?.plays(GameSwitch::Vyrds);
        let store = self.store();
        store.transaction(|| -> Result<(), crate::store::StoreError> {
            store.set_vyrds_table(chat, &game_id, &table)?;
            // game-exit: An answer of the referee beats a cancel.
            if let Some(row) = store.game_exit(chat, &game_id)? {
                match exit_rule::cleared_after_answer(row.cleared, table.move_number, plays) {
                    Some(cleared) => store.set_game_exit(chat, &game_id, cleared)?,
                    None => {
                        store.drop_game_exit(chat, &game_id)?;
                    }
                }
            }
            if watcher_answered {
                store.settle_vyrds_syncs(chat, &game_id)?;
            }
            store.settle_vyrds_requests(chat, &game_id, answered, table.move_number)
        })?;
        tracing::info!(
            chat,
            move_number = table.move_number,
            public_view_bytes = answer.public_view.len(),
            own_part = reply.is_some(),
            "kept a Vyrds answer"
        );
        // vyrds-games: A Vyrds game shows like any game and opens its own
        // board. The answer that ends the game is where its result stands.
        if crate::vyrds::view::has_ended(table.newest_view())
            && store.place_vyrds_result(chat, &game_id, seq, message)?
            && let Some(result) = store
                .message(message)?
                .and_then(|stored| crate::messaging::to_message(store, &stored, &own))
        {
            self.emit(crate::Event::Message(result));
        }
        self.emit(crate::Event::GameChanged {
            chat: crate::ChatId(chat),
            game_id,
        });
        Ok(())
    }

    /// Posts this device's Vyrds key in the game group `group_id` when it is
    /// due there. Returns whether it was posted now.
    fn post_vyrds_key(&self, group_id: &[u8]) -> bool {
        crate::vyrds::device_key::post_if_due(&self.shared, &self.account, group_id, self.now())
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "posting the Vyrds device key failed");
                false
            })
    }

    /// vyrds-games: A late device gets its view by asking. Sends a sync
    /// request for the game `game_id` of `chat` when one is due.
    fn sync_vyrds_view(
        &self,
        chat: i64,
        group_id: &[u8],
        game_id: &[u8; GAME_ID_LEN],
        key_posted_now: bool,
    ) {
        let sent = (|| -> Result<bool, crate::ClientError> {
            let store = self.store();
            let table = store.vyrds_table(chat, game_id)?;
            let facts = rule::SyncFacts {
                plays: true,
                seated: true,
                own_current: table
                    .as_ref()
                    .is_some_and(|table| table.own_is_current() && !table.is_outdated()),
                sync_waiting: store
                    .vyrds_requests(chat, game_id)?
                    .iter()
                    .any(|request| !request.is_move),
                key_posted_now,
                referee_answered: table.is_some(),
            };
            if !rule::sync_due(facts) {
                return Ok(false);
            }
            crate::vyrds::play::queue_request(
                &self.shared,
                &self.account,
                crate::vyrds::play::Game {
                    chat,
                    group_id,
                    game_id,
                },
                table.map_or(0, |table| table.move_number),
                Ask::Sync,
                self.now(),
            )
        })();
        if let Err(error) = sent {
            tracing::warn!(%error, "asking the referee for the Vyrds view failed");
        }
    }

    /// vyrds-games: A late device gets its view by asking. Asks for the table
    /// and the ruleset of a game this device's user watches, when it holds
    /// neither.
    fn sync_watched_table(&self, chat: i64, group_id: &[u8], game_id: &[u8; GAME_ID_LEN]) {
        let sent = (|| -> Result<bool, crate::ClientError> {
            let store = self.store();
            let table = store.vyrds_table(chat, game_id)?;
            let held = table.as_ref().is_some_and(|table| {
                !table.public_view.is_empty() && !table.ruleset.is_empty() && !table.is_outdated()
            });
            let sync_waiting = store
                .vyrds_requests(chat, game_id)?
                .iter()
                .any(|request| !request.is_move);
            if !rule::watcher_sync_due(true, held, sync_waiting) {
                return Ok(false);
            }
            crate::vyrds::play::queue_request(
                &self.shared,
                &self.account,
                crate::vyrds::play::Game {
                    chat,
                    group_id,
                    game_id,
                },
                table.map_or(0, |table| table.move_number),
                Ask::Sync,
                self.now(),
            )
        })();
        if let Err(error) = sent {
            tracing::warn!(%error, "asking the referee for the Vyrds table failed");
        }
    }
}
