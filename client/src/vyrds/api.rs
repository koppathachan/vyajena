//! vyrds-games: what the app calls for Vyrds: which games the server offers;
//! starting, joining, beginning and declining a game with the game events
//! (vyrds-games: Seats are filled with the game events); the game as the
//! referee describes it, and moves and sync requests sealed to the referee.
//! And what the referee daemon calls on its own core: its inbox and its
//! answers.

use protocol::vyrds_games::{
    GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS, SeatPhase, VyrdsStart, offered_game_kinds,
    start_is_valid,
};

use super::seal::{Ask, FromReferee};
use super::seats::VyrdsSeatsView;
use super::table::VyrdsTableView;
use crate::client::{Client, ClientError};
use crate::engine::step::switches::GameSwitch;
use crate::engine::step::vyrds as rule;
use crate::events::{ChatId, UserId};
use crate::games::content::{DecodedGameEvent, GameAction, GameKind};
use crate::mls::MlsError;
use crate::store::VyrdsInboxItem;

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

    /// vyrds-games: The referee is the judge of a Vyrds game. The game
    /// `game_id` of `chat` as the referee last described it to this device:
    /// the device's own view when it holds a current one, otherwise the table
    /// with no rack. `None` when no such game is known.
    pub fn vyrds_table(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
    ) -> Result<Option<VyrdsTableView>, ClientError> {
        let store = &self.shared.store;
        if store.vyrds_seats(chat.0, &game_id)?.is_none() {
            return Ok(None);
        }
        Ok(Some(VyrdsTableView::new(
            store.vyrds_table(chat.0, &game_id)?,
            &store.vyrds_requests(chat.0, &game_id)?,
        )))
    }

    /// What `vyrds_move`, a `vyrds.v1` placement, would score on the game as
    /// this device last saw it: the bytes of a `vyrds.v1` move preview, for
    /// the board to show before the move is sent. The referee still judges the
    /// move; the words are checked only there. `None` when the device holds no
    /// view or no ruleset of the game yet.
    pub fn vyrds_preview(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        vyrds_move: &[u8],
    ) -> Result<Option<Vec<u8>>, ClientError> {
        let Some(table) = self.shared.store.vyrds_table(chat.0, &game_id)? else {
            return Ok(None);
        };
        Ok(super::view::preview(
            &game_id,
            table.newest_view(),
            &table.ruleset,
            vyrds_move,
        ))
    }

    /// vyrds-games: Turning Vyrds off resigns unfinished games. The Vyrds
    /// games this user takes part in that have not ended, across every
    /// conversation, oldest first per chat: the ones turning Vyrds off
    /// resigns.
    pub fn unfinished_vyrds_games(&self) -> Result<Vec<(ChatId, [u8; 16])>, ClientError> {
        let own = self.own_user()?;
        let store = &self.shared.store;
        let mut chats = vec![ChatId::MAIN];
        for dm in store.dms()? {
            if !dm.game && !dm.channels_group && dm.closed_at.is_none() {
                chats.push(ChatId(dm.chat));
            }
        }
        let mut games = Vec::new();
        for chat in chats {
            for game_id in store.vyrds_games_in_chat(chat.0)? {
                let Some(seats) = store.vyrds_seats(chat.0, &game_id)? else {
                    continue;
                };
                let ended = store
                    .vyrds_table(chat.0, &game_id)?
                    .is_some_and(|table| super::view::has_ended(table.newest_view()));
                if rule::unfinished(&own, &seats, ended) {
                    games.push((chat, game_id));
                }
            }
        }
        Ok(games)
    }

    /// vyrds-games: Turning Vyrds off resigns unfinished games. Whether every
    /// game in `games` can be left now: a game that is played needs the
    /// referee's key to seal the resignation to. Checked before anything is
    /// sent, so that turning Vyrds off sends every resignation or nothing.
    pub(crate) fn can_leave_vyrds_games(
        &self,
        games: &[(ChatId, [u8; 16])],
    ) -> Result<bool, ClientError> {
        for (chat, game_id) in games {
            let played = self.vyrds_seats_of(*chat, *game_id)?.phase() == SeatPhase::Active;
            if played && !self.vyrds_referee_ready(*chat)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// vyrds-games: Turning Vyrds off resigns unfinished games. Leaves one
    /// unfinished game: while its seats fill, a `GameResign` (the starter
    /// cancels, an invitee leaves); once it is played, a resignation sealed to
    /// the referee, whoever's turn it is and whatever else waits.
    pub(crate) fn leave_vyrds_game(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
    ) -> Result<(), ClientError> {
        let seats = self.vyrds_seats_of(chat, game_id)?;
        if seats.phase() == SeatPhase::Waiting {
            return self.send_vyrds_seat_action(chat, game_id, GameAction::Resign);
        }
        let move_number = self
            .shared
            .store
            .vyrds_table(chat.0, &game_id)?
            .map_or(0, |table| table.move_number);
        let queued = self.queue_vyrds_request(
            chat,
            &game_id,
            move_number,
            Ask::Move(super::view::resignation()),
        )?;
        if queued {
            Ok(())
        } else {
            Err(ClientError::InvalidGame("the referee is not ready"))
        }
    }

    /// vyrds-games: Moves go sealed to the referee; The game waits for the
    /// referee. Sends `vyrds_move`, a `vyrds.v1` move (a placement, an
    /// exchange, a pass or a resignation), sealed to the referee. The move
    /// counts only once the referee answers; until then no second move is
    /// sent.
    pub fn send_vyrds_move(
        &self,
        chat: ChatId,
        game_id: [u8; 16],
        vyrds_move: &[u8],
    ) -> Result<(), ClientError> {
        if !self.plays(GameSwitch::Vyrds)? {
            return Err(ClientError::GamesOff);
        }
        let me = self.own_user()?;
        let seats = self.vyrds_seats_of(chat, game_id)?;
        let store = &self.shared.store;
        let table = store.vyrds_table(chat.0, &game_id)?.unwrap_or_default();
        let move_waiting = store
            .vyrds_requests(chat.0, &game_id)?
            .iter()
            .any(|request| request.is_move);
        rule::may_send_move(
            seats.phase() == SeatPhase::Active && seats.is_player(&me),
            table.own_is_current(),
            move_waiting,
        )
        .map_err(|refusal| {
            ClientError::InvalidGame(match refusal {
                rule::MoveRefusal::NotSeated => "you hold no seat in an active game",
                rule::MoveRefusal::MoveWaiting => "a move is waiting for the referee",
                rule::MoveRefusal::NoView => "the referee has not sent your tiles yet",
            })
        })?;
        let sent = self.queue_vyrds_request(
            chat,
            &game_id,
            table.move_number,
            Ask::Move(vyrds_move.to_vec()),
        )?;
        if !sent {
            return Err(ClientError::InvalidGame("the referee is not ready yet"));
        }
        Ok(())
    }

    /// vyrds-games: A late device gets its view by asking. Asks the referee
    /// for this device's view of the game: its own view when its user holds a
    /// seat, the table with no rack otherwise. Returns false, sending nothing,
    /// while an earlier sync request waits or the referee is not ready.
    pub fn request_vyrds_sync(&self, chat: ChatId, game_id: [u8; 16]) -> Result<bool, ClientError> {
        if !self.plays(GameSwitch::Vyrds)? {
            return Err(ClientError::GamesOff);
        }
        let seats = self.vyrds_seats_of(chat, game_id)?;
        if seats.phase() != SeatPhase::Active {
            return Err(ClientError::InvalidGame("the game is not being played"));
        }
        let store = &self.shared.store;
        if store
            .vyrds_requests(chat.0, &game_id)?
            .iter()
            .any(|request| !request.is_move)
        {
            return Ok(false);
        }
        let move_number = store
            .vyrds_table(chat.0, &game_id)?
            .map_or(0, |table| table.move_number);
        self.queue_vyrds_request(chat, &game_id, move_number, Ask::Sync)
    }

    /// vyrds-games: Moves go sealed to the referee. Whether the referee of
    /// `chat`'s hidden game group has announced its key, so that this device
    /// can post its own key and send requests there.
    pub fn vyrds_referee_ready(&self, chat: ChatId) -> Result<bool, ClientError> {
        let store = &self.shared.store;
        let Some(group_id) = store.joined_game_group_of_chat(chat.0)? else {
            return Ok(false);
        };
        Ok(store
            .game_push_group(&group_id)?
            .is_some_and(|row| row.hello.is_some()))
    }

    fn queue_vyrds_request(
        &self,
        chat: ChatId,
        game_id: &[u8; 16],
        move_number: u32,
        ask: Ask,
    ) -> Result<bool, ClientError> {
        let Some(group_id) = self.shared.store.joined_game_group_of_chat(chat.0)? else {
            return Ok(false);
        };
        let account = self.account()?;
        let now = self.now();
        super::device_key::post_if_due(&self.shared, &account, &group_id, now)?;
        let sent = super::play::queue_request(
            &self.shared,
            &account,
            super::play::Game {
                chat: chat.0,
                group_id: &group_id,
                game_id,
            },
            move_number,
            ask,
            now,
        )?;
        if sent {
            self.wake_outbox();
        }
        Ok(sent)
    }

    /// game-referee: on a referee's own core, the oldest `limit` Vyrds device
    /// keys and sealed requests sent to it, each with its MLS sender, for its
    /// daemon; [`Client::take_vyrds_inbox`] removes them once handled.
    pub fn vyrds_inbox(&self, limit: usize) -> Result<Vec<VyrdsInboxItem>, ClientError> {
        Ok(self.shared.store.vyrds_inbox(limit)?)
    }

    /// game-referee: on a referee's own core, the oldest `limit` Vyrds device
    /// keys sent to it, without the sealed requests between them. A daemon
    /// takes the keys first: a device's newest key is then the one a later
    /// answer is sealed to. [`Client::drop_vyrds_inbox`] removes them.
    pub fn vyrds_key_inbox(&self, limit: usize) -> Result<Vec<VyrdsInboxItem>, ClientError> {
        Ok(self.shared.store.vyrds_key_inbox(limit)?)
    }

    /// Removes the Vyrds inbox rows `ids`, and no other.
    pub fn drop_vyrds_inbox(&self, ids: &[i64]) -> Result<(), ClientError> {
        Ok(self.shared.store.drop_vyrds_inbox(ids)?)
    }

    /// Removes the Vyrds inbox rows up to and including `id`.
    pub fn take_vyrds_inbox(&self, id: i64) -> Result<(), ClientError> {
        Ok(self.shared.store.take_vyrds_inbox(id)?)
    }

    /// game-referee: on a referee's own core, sends `answer` as a
    /// `VyrdsFromReferee` into the game group `chat`, only if this user is the
    /// group's referee. Returns whether it was queued.
    pub fn send_vyrds_answer(
        &self,
        chat: ChatId,
        answer: &FromReferee,
    ) -> Result<bool, ClientError> {
        let row = self.named_group(chat)?;
        let own = self.own_user()?;
        if !row.game || row.closed_at.is_some() || self.group_referee(chat)? != Some(own) {
            return Ok(false);
        }
        let content = crate::messaging::encode_vyrds_from_referee(answer, self.now())
            .map_err(|e| ClientError::Vyrds(e.to_string()))?;
        self.queue_content(chat.0, &content)?;
        Ok(true)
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
