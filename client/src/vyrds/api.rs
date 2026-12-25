//! vyrds-games: what the app calls for Vyrds seats: which games the server
//! offers, and starting, joining, beginning and declining a game with the
//! game events (vyrds-games: Seats are filled with the game events).

use protocol::vyrds_games::{
    GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS, VyrdsStart, offered_game_kinds, start_is_valid,
};

use super::seats::VyrdsSeatsView;
use crate::client::{Client, ClientError};
use crate::engine::step::switches::GameSwitch;
use crate::engine::step::vyrds as rule;
use crate::events::{ChatId, UserId};
use crate::games::content::{DecodedGameEvent, GameAction, GameKind};
use crate::mls::MlsError;

impl Client {
    /// vyrds-games: Vyrds is offered only when the referee plays it. Whether
    /// the server offers `game`: it names a referee and lists the game's kind;
    /// a referee with an empty list plays Pipopipette alone.
    pub fn game_offered(&self, game: GameSwitch) -> Result<bool, ClientError> {
        let listed = self.shared.store.offered_game_kinds()?;
        let kinds = offered_game_kinds(self.offered_referee()?.is_some(), &listed);
        let kind = match game {
            GameSwitch::Pipopipette => GAME_KIND_PIPOPIPETTE,
            GameSwitch::Vyrds => GAME_KIND_VYRDS,
        };
        Ok(kinds.contains(&kind))
    }

    /// Starts a Vyrds game in `chat` naming `invitees`, one to three members
    /// other than this user, with no open seat. Refused while this user has
    /// Vyrds off, while the server's referee does not play it, and in a
    /// channel, whose games have open seats only. Returns the new game id.
    pub fn start_vyrds_game(
        &self,
        chat: ChatId,
        invitees: &[UserId],
    ) -> Result<[u8; 16], ClientError> {
        let me = self.own_user()?;
        if !self.game_offered(GameSwitch::Vyrds)? {
            return Err(ClientError::InvalidGame(
                "the server's referee does not play Vyrds",
            ));
        }
        if self.shared.store.channel_by_chat(chat.0)?.is_some() {
            return Err(ClientError::InvalidGame(
                "a game in a channel has open seats only",
            ));
        }
        let mut players = vec![me.clone()];
        for user in invitees {
            if !players.contains(user) {
                players.push(user.clone());
            }
        }
        let start = VyrdsStart {
            players: &players,
            open_seats: 0,
            box_rows: 0,
            box_cols: 0,
            move_timeout_ms: 0,
        };
        if !start_is_valid(&me, &start) {
            return Err(ClientError::InvalidGame(
                "a Vyrds game has two to four named players",
            ));
        }
        let mut game_id = [0u8; 16];
        getrandom::fill(&mut game_id)
            .map_err(|e| ClientError::Mls(MlsError::new("randomness", e)))?;
        self.queue_game(
            chat,
            &DecodedGameEvent {
                game_id,
                kind: GameKind::Vyrds,
                action: GameAction::Start {
                    box_rows: 0,
                    box_cols: 0,
                    players,
                    open_seats: 0,
                    move_timeout_ms: 0,
                },
            },
        )?;
        Ok(game_id)
    }

    /// Takes this user's seat in the Vyrds game `game_id` of `chat`.
    pub fn join_vyrds_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        let me = self.own_user()?;
        let seats = self.vyrds_seats_of(chat, game_id)?;
        if !seats.can_join(&me) {
            return Err(ClientError::InvalidGame("no seat to take in this game"));
        }
        self.send_vyrds_seat_action(chat, game_id, GameAction::Join)
    }

    /// Begins the Vyrds game `game_id` of `chat` early: the starter, once at
    /// least two players have joined.
    pub fn begin_vyrds_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        let me = self.own_user()?;
        let seats = self.vyrds_seats_of(chat, game_id)?;
        if !seats.can_begin(&me) {
            return Err(ClientError::InvalidGame("the game cannot begin yet"));
        }
        self.send_vyrds_seat_action(chat, game_id, GameAction::Begin)
    }

    /// Declines the Vyrds game `game_id` of `chat` while its seats fill: an
    /// invitee leaves the seats, the starter cancels the game. Once the game
    /// is active a resignation is a move, sealed to the referee.
    pub fn decline_vyrds_game(&self, chat: ChatId, game_id: [u8; 16]) -> Result<(), ClientError> {
        let me = self.own_user()?;
        let seats = self.vyrds_seats_of(chat, game_id)?;
        if !rule::can_decline(&me, &seats) {
            return Err(ClientError::InvalidGame("the game is no longer waiting"));
        }
        self.send_vyrds_seat_action(chat, game_id, GameAction::Resign)
    }

    /// The seats of the Vyrds game `game_id` of `chat`, or `None` when no such
    /// game is known.
    pub fn vyrds_game(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
    ) -> Result<Option<VyrdsSeatsView>, ClientError> {
        let me = self.own_user()?;
        Ok(self
            .shared
            .store
            .vyrds_seats(chat.0, &game_id)?
            .map(|seats| VyrdsSeatsView::from_seats(game_id, &seats, &me)))
    }

    /// The Vyrds games of `chat`, oldest first.
    pub fn vyrds_games(&self, chat: ChatId) -> Result<Vec<VyrdsSeatsView>, ClientError> {
        let me = self.own_user()?;
        let store = &self.shared.store;
        let mut games = Vec::new();
        for game_id in store.vyrds_games_in_chat(chat.0)? {
            if let Some(seats) = store.vyrds_seats(chat.0, &game_id)? {
                games.push(VyrdsSeatsView::from_seats(game_id, &seats, &me));
            }
        }
        Ok(games)
    }

    fn vyrds_seats_of(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
    ) -> Result<protocol::vyrds_games::Seats<UserId>, ClientError> {
        self.shared
            .store
            .vyrds_seats(chat.0, &game_id)?
            .ok_or(ClientError::InvalidGame("no such Vyrds game"))
    }

    fn send_vyrds_seat_action(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        action: GameAction,
    ) -> Result<(), ClientError> {
        self.queue_game(
            chat,
            &DecodedGameEvent {
                game_id,
                kind: GameKind::Vyrds,
                action,
            },
        )?;
        Ok(())
    }
}
