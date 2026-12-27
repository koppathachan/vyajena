//! game-exit: what the app calls to end or clear a game on this device
//! (change `clear-stuck-games`).

use crate::client::{Client, ClientError};
use crate::engine::step::game_exit::{ClearedAs, GameExit, pipopipette_exit, vyrds_exit};
use crate::events::{ChatId, Event};
use crate::games::content::{DecodedGameEvent, GameAction, GameKind};

impl Client {
    /// channels: Leaving a channel resigns its games. Queues this user's
    /// `GameResign` for the Pipopipette game `game_id` of `chat`, also for one
    /// whose own start or join is still sending, and clears the game here.
    pub(crate) fn leave_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        self.send_game_action(chat, game_id, GameAction::Resign)?;
        self.shared
            .store
            .set_game_exit(chat.0, &game_id, ClearedAs::Left)?;
        Ok(())
    }

    /// Whether this user's own `GameJoin` of `(chat, game_id)` is on its way:
    /// they take a seat the seats do not show yet.
    fn own_join_sending(&self, chat: ChatId, game_id: [u8; 16]) -> Result<bool, ClientError> {
        Ok(self
            .shared
            .store
            .outgoing_in_flight()?
            .iter()
            .any(|message| {
                message.chat == chat.0
                    && matches!(
                        crate::messaging::decode(&message.content).body,
                        crate::messaging::Decoded::GameEvent(event)
                            if event.game_id == game_id
                                && matches!(event.action, GameAction::Join)
                    )
            }))
    }

    /// game-exit: Every game has a way out on this device. Takes the game
    /// `game_id` of `chat`, of either kind, by its one way out
    /// ([`GameExit`]). The game is cleared on this device in any case, with no
    /// connection; what tells the others is queued when it can be. Does nothing
    /// for a game that needs no way out.
    pub fn exit_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        let own = self.own_user()?;
        let store = &self.shared.store;
        let (kind, exit) = if let Some(seats) = store.vyrds_seats(chat.0, &game_id)? {
            let facts = store.vyrds_facts(chat.0, &game_id)?;
            (GameKind::Vyrds, vyrds_exit(&own, &seats, facts))
        } else if let Some(game) = store.game(chat.0, &game_id)? {
            let cleared = store.game_exit(chat.0, &game_id)?.map(|row| row.cleared);
            (
                GameKind::Pipopipette,
                pipopipette_exit(&own, &game, cleared),
            )
        } else {
            return Err(ClientError::InvalidGame("no such game"));
        };
        let exit = if exit == GameExit::Hide && self.own_join_sending(chat, game_id)? {
            GameExit::Leave
        } else {
            exit
        };
        let cleared = match (exit, kind) {
            (GameExit::None, _) => return Ok(()),
            (GameExit::Hide, _) => ClearedAs::Hidden,
            (GameExit::Resign, _) | (_, GameKind::Pipopipette) => ClearedAs::Left,
            (_, GameKind::Vyrds) => ClearedAs::LeftUnopened,
        };
        // The `GameResign` is queued before the game is cleared, so that a crash
        // in between never clears a game the others are not told about. A sealed
        // resignation is owed from the clearing on.
        let told = match (exit, kind) {
            (GameExit::Hide, _) | (GameExit::Resign, GameKind::Vyrds) => Ok(()),
            _ => self
                .queue_game(
                    chat,
                    &DecodedGameEvent {
                        game_id,
                        kind,
                        action: GameAction::Resign,
                    },
                )
                .map(|_| ()),
        };
        store.set_game_exit(chat.0, &game_id, cleared)?;
        let told = match (exit, kind) {
            (GameExit::Resign, GameKind::Vyrds) => self.resign_vyrds_if_due(chat, &game_id),
            _ => told,
        };
        if let Err(error) = told {
            tracing::warn!(chat = chat.0, %error, "a game was cleared on this device only");
        }
        self.shared
            .events
            .emit(Event::GameChanged { chat, game_id });
        self.shared.events.emit(Event::ChatsChanged);
        Ok(())
    }
}
