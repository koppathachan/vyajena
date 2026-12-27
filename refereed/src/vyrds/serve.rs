//! vyrds-games: the referee's wiring for Vyrds (change `vyrds-games`).
//!
//! One [`sweep`] after each client event, in every game group that names this
//! referee:
//! 1. store the Vyrds key each device announced, bound to its MLS sender, and
//!    forget the keys of devices that left;
//! 2. open each Vyrds game whose seats are filled and send its first views;
//! 3. open the sealed requests its core received, let the judge decide, store
//!    what was decided and send the answer.
//!
//! It sends nothing into a group but `VyrdsFromReferee`, and logs only a
//! redacted id, a count and the outcome: never a tile, a word, a seed or a
//! key (game-referee: Referee keeps Vyrds games private).

use std::collections::{BTreeSet, HashMap};
use std::time::SystemTime;

use client::store::{VyrdsInboxBody, VyrdsInboxItem};
use client::vyrds::seal::{
    Ask as SealedAsk, Party, Reply, SealedRequest, open_request, seal_reply,
};
use client::vyrds::seats::SeatPhase;
use client::{ChatId, Client, ClientError, UserId};
use protocol::game_push::{FoldedEvent, GameMoment};
use protocol::vyrds_games::{GAME_KIND_VYRDS, VYRDS_DEVICE_KEY_BYTES};
use referee::{
    FinishedGame, Outcome, PlayerResult, Store, StoreError, VyrdsAnswered, VyrdsDeviceKey,
    VyrdsGameRow,
};
use tracing::{info, warn};
use zeroize::Zeroizing;

use super::judge::{self, Answer, Ask, Asked, Drawn, Ending, Game, JudgeError, Moment, Standing};
use super::parts::{addressees, bodies};
use super::rules::Rules;
use crate::game_push::{GamePush, ms, redact};

/// Why a sweep stopped.
#[derive(Debug, thiserror::Error)]
pub enum VyrdsError {
    /// The device core failed.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// The referee store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The system gave no random bytes.
    #[error("no randomness: {0}")]
    Random(String),
}

/// An accepted move, for the push policy (vyrds-games: Vyrds turns alert
/// through the game push).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turned {
    /// The game group.
    pub group_id: Vec<u8>,
    /// The game.
    pub game_id: [u8; 16],
    /// The players, in the order of play.
    pub players: Vec<UserId>,
    /// The player who moved.
    pub mover: UserId,
    /// The game before the move.
    pub before: GameMoment<UserId>,
    /// The game after it.
    pub after: GameMoment<UserId>,
}

/// vyrds-games: Vyrds turns alert through the game push. Pushes for the moves
/// one [`sweep`] accepted. A push that fails is logged: the move stands.
pub async fn push_turns(
    game_push: &mut GamePush,
    store: &Store,
    turned: &[Turned],
    now: SystemTime,
) {
    for turn in turned {
        let event = FoldedEvent {
            before: &turn.before,
            after: &turn.after,
            players: &turn.players,
            mover: &turn.mover,
            is_move: true,
        };
        if let Err(error) = game_push
            .push_turn(store, &turn.group_id, &turn.game_id, &event, now)
            .await
        {
            warn!(game = %redact(&turn.game_id), %error, "a Vyrds turn push failed");
        }
    }
}

/// How many inbox rows one read takes.
const INBOX_BATCH: usize = 100;

/// The game groups this referee serves, by group id.
type Served = HashMap<Vec<u8>, ChatId>;

/// One pass over the game groups naming this referee. `rules` is `None` on a
/// referee that plays no Vyrds: it still keeps device keys, and drops the
/// requests it cannot judge. Returns the moves it accepted.
pub fn sweep(
    client: &Client,
    store: &Store,
    rules: Option<&Rules>,
    now: SystemTime,
) -> Result<Vec<Turned>, VyrdsError> {
    let Some(own) = client.user_id()? else {
        return Ok(Vec::new());
    };
    let mut served = Served::new();
    for chat in client.game_group_chats()? {
        let group_id = client.chat_group_id(chat)?;
        if client.group_referee(chat)?.as_ref() == Some(&own) {
            served.insert(group_id, chat);
        } else {
            store.forget_vyrds_group(&group_id)?;
        }
    }
    take_device_keys(client, store, &served, now)?;
    for (group_id, chat) in &served {
        forget_departed(client, store, group_id, *chat)?;
    }
    let Some(rules) = rules else {
        drop_requests(client)?;
        return Ok(Vec::new());
    };
    for (group_id, chat) in &served {
        open_games(client, store, rules, group_id, *chat, now)?;
    }
    for game_id in store.vyrds_games_not_dealt()? {
        deal(client, store, rules, &served, &game_id)?;
    }
    answer_requests(client, store, rules, &served, now)
}

/// Stores every device key waiting in the core's Vyrds inbox, in the order
/// the keys arrived, so that a device's newest key is the one kept.
fn take_device_keys(
    client: &Client,
    store: &Store,
    served: &Served,
    now: SystemTime,
) -> Result<(), VyrdsError> {
    loop {
        let items = client.vyrds_key_inbox(INBOX_BATCH)?;
        let read = items.len();
        let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
        for item in items {
            keep_device_key(store, item, served, now)?;
        }
        client.drop_vyrds_inbox(&ids)?;
        if read < INBOX_BATCH {
            return Ok(());
        }
    }
}

/// vyrds-games: A device announces its Vyrds key. Stores the key of an inbox
/// item for the device MLS named as its sender; a key from a group this
/// referee does not serve, from an unreadable sender or of the wrong size is
/// left out.
fn keep_device_key(
    store: &Store,
    item: VyrdsInboxItem,
    served: &Served,
    now: SystemTime,
) -> Result<(), VyrdsError> {
    let VyrdsInboxBody::DeviceKey(public_key) = item.body else {
        return Ok(());
    };
    if !served.contains_key(&item.group_id) || public_key.len() != VYRDS_DEVICE_KEY_BYTES {
        return Ok(());
    }
    let Some(user) = UserId::parse(&item.sender_user) else {
        return Ok(());
    };
    info!(device = %redact(&item.sender_device), "stored a Vyrds device key");
    store.put_vyrds_device_key(&VyrdsDeviceKey {
        group_id: item.group_id,
        user: user.to_string(),
        device: item.sender_device,
        public_key,
        updated_at_ms: ms(now),
    })?;
    Ok(())
}

/// The devices that are members of the game group now.
fn members_of(client: &Client, chat: ChatId) -> Result<BTreeSet<(String, Vec<u8>)>, VyrdsError> {
    Ok(client
        .group_members(chat)?
        .into_iter()
        .map(|m| (m.user.to_string(), m.device.to_vec()))
        .collect())
}

/// Forgets the key of every device that is no longer a member of the group.
fn forget_departed(
    client: &Client,
    store: &Store,
    group_id: &[u8],
    chat: ChatId,
) -> Result<(), VyrdsError> {
    let members = members_of(client, chat)?;
    for key in store.vyrds_device_keys_in(group_id)? {
        if !members.contains(&(key.user.clone(), key.device.clone())) {
            store.delete_vyrds_device_key(group_id, &key.user, &key.device)?;
            info!(device = %redact(&key.device), "forgot a departed device's Vyrds key");
        }
    }
    Ok(())
}

/// A referee that plays no Vyrds takes the requests out of its inbox unread.
fn drop_requests(client: &Client) -> Result<(), VyrdsError> {
    loop {
        let items = client.vyrds_inbox(INBOX_BATCH)?;
        let Some(last) = items.last() else {
            return Ok(());
        };
        warn!(
            requests = items.len(),
            "dropped Vyrds requests: this referee has no [vyrds] settings"
        );
        client.take_vyrds_inbox(last.id)?;
    }
}

/// vyrds-games: The referee is the judge of a Vyrds game. Opens every game of
/// the group whose seats are filled and that is not stored yet: draws its
/// seed and one key per seat, and stores it before anything is sent.
fn open_games(
    client: &Client,
    store: &Store,
    rules: &Rules,
    group_id: &[u8],
    chat: ChatId,
    now: SystemTime,
) -> Result<(), VyrdsError> {
    for seats in client.vyrds_games(chat)? {
        if seats.phase != SeatPhase::Active || store.vyrds_game(&seats.game_id)?.is_some() {
            continue;
        }
        let users: Vec<String> = seats.order.iter().map(ToString::to_string).collect();
        let drawn = draw(users.len())?;
        match judge::open(rules, seats.game_id, &users, &drawn) {
            Ok(game) => {
                store.open_vyrds_game(&game.to_row(group_id, ms(now)))?;
                info!(
                    game = %redact(&seats.game_id),
                    players = users.len(),
                    "opened a Vyrds game"
                );
            }
            Err(error) => {
                warn!(game = %redact(&seats.game_id), %error, "a Vyrds game did not open")
            }
        }
    }
    Ok(())
}

fn draw(seats: usize) -> Result<Drawn, VyrdsError> {
    let random = |bytes: &mut [u8; 32]| {
        getrandom::fill(bytes).map_err(|error| VyrdsError::Random(error.to_string()))
    };
    let mut drawn = Drawn {
        join_secret: [0; 32],
        seed: [0; 32],
        seat_keys: vec![[0; 32]; seats],
    };
    random(&mut drawn.join_secret)?;
    random(&mut drawn.seed)?;
    for key in &mut drawn.seat_keys {
        random(key)?;
    }
    Ok(drawn)
}

/// The stored game `game_id` as the judge holds it, when this referee serves
/// its group now.
fn held(
    store: &Store,
    served: &Served,
    game_id: &[u8],
) -> Result<Option<(VyrdsGameRow, ChatId, Game)>, VyrdsError> {
    let Some(row) = store.vyrds_game(game_id)? else {
        return Ok(None);
    };
    let Some(chat) = served.get(&row.group_id).copied() else {
        return Ok(None);
    };
    match Game::from_row(&row) {
        Ok(game) => Ok(Some((row, chat, game))),
        Err(error) => {
            warn!(game = %redact(game_id), %error, "a stored Vyrds game cannot be read");
            Ok(None)
        }
    }
}

/// Sends the first views of a stored game and marks it dealt. A game whose
/// views were queued but not marked is dealt again: the views are the same.
fn deal(
    client: &Client,
    store: &Store,
    rules: &Rules,
    served: &Served,
    game_id: &[u8],
) -> Result<(), VyrdsError> {
    let Some((row, chat, game)) = held(store, served, game_id)? else {
        return Ok(());
    };
    match judge::deal(rules, &game) {
        Ok(answer) => {
            send(client, store, chat, &row.group_id, &game, &answer)?;
            store.set_vyrds_dealt(game_id)?;
        }
        Err(error) => failed(game_id, &error),
    }
    Ok(())
}

fn failed(game_id: &[u8], error: &JudgeError) {
    warn!(game = %redact(game_id), %error, "the Vyrds judge could not decide");
}

/// Reads the core's Vyrds inbox in the order the server gave, answers each
/// request and takes each row once it is handled.
fn answer_requests(
    client: &Client,
    store: &Store,
    rules: &Rules,
    served: &Served,
    now: SystemTime,
) -> Result<Vec<Turned>, VyrdsError> {
    let mut turned = Vec::new();
    loop {
        let items = client.vyrds_inbox(INBOX_BATCH)?;
        let read = items.len();
        for item in items {
            let id = item.id;
            match &item.body {
                VyrdsInboxBody::DeviceKey(_) => keep_device_key(store, item, served, now)?,
                VyrdsInboxBody::Request(sealed) => {
                    turned.extend(answer(client, store, rules, served, &item, sealed, now)?);
                }
            }
            client.take_vyrds_inbox(id)?;
        }
        if read < INBOX_BATCH {
            return Ok(turned);
        }
    }
}

/// vyrds-games: Moves go sealed to the referee. Opens one request, bound to
/// the group and the MLS sender it arrived with, and acts on the judge's
/// verdict. A request that does not open, names an unknown game or comes
/// from a group this referee does not serve is dropped.
fn answer(
    client: &Client,
    store: &Store,
    rules: &Rules,
    served: &Served,
    item: &VyrdsInboxItem,
    sealed: &SealedRequest,
    now: SystemTime,
) -> Result<Option<Turned>, VyrdsError> {
    if !served.contains_key(&item.group_id) {
        return Ok(None);
    }
    let Some(user) = UserId::parse(&item.sender_user) else {
        return Ok(None);
    };
    let Some(key) = store.referee_key(&sealed.key_id)? else {
        info!(device = %redact(&item.sender_device), "a Vyrds request names an unknown key");
        return Ok(None);
    };
    let sender = Party {
        group_id: &item.group_id,
        user: &user,
        device: &item.sender_device,
    };
    let request = match open_request(&key.private_key, &sender, sealed) {
        Ok(request) => request,
        Err(error) => {
            info!(device = %redact(&item.sender_device), %error, "a Vyrds request did not open");
            return Ok(None);
        }
    };
    let Some((row, chat, mut game)) = held(store, served, &request.game_id)? else {
        info!(game = %redact(&request.game_id), "a Vyrds request for a game not held");
        return Ok(None);
    };
    if row.group_id != item.group_id {
        return Ok(None);
    }
    let sender_user = user.to_string();
    note_missing_key(store, item, sealed, &sender_user, &game, now)?;
    let earlier = store
        .vyrds_answered(&row.game_id, &request.request_id)?
        .filter(|answered| answered.user == sender_user)
        .map(|answered| answered.refusal);
    let asked = Asked {
        user: &sender_user,
        device: &item.sender_device,
        request_id: &request.request_id,
        move_number: request.move_number,
        ask: match &request.ask {
            SealedAsk::Sync => Ask::Sync,
            SealedAsk::Move(sent) => Ask::Move(sent),
        },
    };
    let verdict = match judge::judge(rules, &mut game, &asked, earlier.as_deref()) {
        Ok(verdict) => verdict,
        Err(error) => {
            failed(&row.game_id, &error);
            return Ok(None);
        }
    };
    let answered = |refusal: Vec<u8>| VyrdsAnswered {
        request_id: request.request_id.clone(),
        user: sender_user.clone(),
        refusal,
        answered_at_ms: ms(now),
    };
    if let Some(accepted) = &verdict.accepted {
        store.append_vyrds_move(
            &row.game_id,
            verdict.number,
            accepted,
            &answered(Vec::new()),
        )?;
        info!(
            game = %redact(&row.game_id),
            move_number = verdict.number.saturating_add(1),
            ended = !verdict.standings.is_empty(),
            "accepted a Vyrds move"
        );
    } else if let Some(refusal) = &verdict.refusal {
        store.put_vyrds_answered(&row.game_id, &answered(refusal.clone()))?;
        info!(game = %redact(&row.game_id), "refused a Vyrds move");
    }
    if let Some(answer) = &verdict.answer {
        send(client, store, chat, &row.group_id, &game, answer)?;
    }
    if !verdict.standings.is_empty() {
        store.record_finished_game(&finished(&row.game_id, &verdict.standings))?;
    }
    Ok(verdict.turn.and_then(|turn| {
        Some(Turned {
            group_id: row.group_id.clone(),
            game_id: game.id(),
            players: turn
                .players
                .iter()
                .map(|player| UserId::parse(player))
                .collect::<Option<_>>()?,
            mover: UserId::parse(&turn.mover)?,
            before: moment(&turn.before),
            after: moment(&turn.after),
        })
    }))
}

/// vyrds-games: A device announces its Vyrds key. A player's device posts its
/// key before it asks, so an ask under the group's key from a device whose key
/// is not held means the key got lost: noted, for the group to get a fresh
/// referee key (game-push: The referee announces its push key).
fn note_missing_key(
    store: &Store,
    item: &VyrdsInboxItem,
    sealed: &SealedRequest,
    user: &str,
    game: &Game,
    now: SystemTime,
) -> Result<(), VyrdsError> {
    let current = store
        .push_hello(&item.group_id)?
        .is_some_and(|hello| hello.key_id == sealed.key_id);
    if current && game.players().iter().any(|player| player == user) {
        store.note_vyrds_key_missing(&item.group_id, user, &item.sender_device, ms(now))?;
    }
    Ok(())
}

fn moment(at: &Moment) -> GameMoment<UserId> {
    GameMoment {
        on_turn: at.on_turn.as_deref().and_then(UserId::parse),
        finished: at.finished,
    }
}

/// game-referee: Referee keeps Vyrds games private. The result rows of a
/// finished game: a score and an outcome per player, and no tile. A score
/// below zero is stored as zero.
fn finished(game_id: &[u8], standings: &[Standing]) -> FinishedGame {
    FinishedGame {
        game_id: game_id.to_vec(),
        kind: i64::from(GAME_KIND_VYRDS),
        players: standings
            .iter()
            .map(|standing| PlayerResult {
                player: standing.user.clone(),
                score: u32::try_from(standing.score).unwrap_or(0),
                outcome: match standing.ending {
                    Ending::Won => Outcome::Win,
                    Ending::Tied => Outcome::Tie,
                    Ending::Lost => Outcome::Loss,
                },
            })
            .collect(),
    }
}

/// vyrds-games: A rack reaches only its player's devices. Seals each part of
/// `answer` to the devices it is for and sends the answer into the game group
/// as one or more `VyrdsFromReferee` bodies.
fn send(
    client: &Client,
    store: &Store,
    chat: ChatId,
    group_id: &[u8],
    game: &Game,
    answer: &Answer,
) -> Result<(), VyrdsError> {
    let keys = store.vyrds_device_keys_in(group_id)?;
    let members = members_of(client, chat)?;
    let players = game.players();
    let game_id = game.id();
    let mut sealed = Vec::new();
    for part in &answer.parts {
        let Some(user) = UserId::parse(&part.user) else {
            continue;
        };
        let reply = Reply {
            request_id: part.request_id.clone(),
            view: Zeroizing::new(part.view.clone()),
            refusal: part.refusal.clone(),
            ruleset: part.ruleset.clone(),
        };
        for key in addressees(&part.user, &part.to, &players, &keys, &members) {
            let to = Party {
                group_id,
                user: &user,
                device: &key.device,
            };
            match seal_reply(&key.public_key, &to, &game_id, &reply) {
                Ok(part) => sealed.push(part),
                Err(error) => {
                    warn!(device = %redact(&key.device), %error, "sealing a Vyrds part failed");
                }
            }
        }
    }
    let parts = sealed.len();
    let sent = bodies(
        &game_id,
        answer.move_number,
        answer.public_view.clone(),
        answer.ruleset.clone(),
        sealed,
    );
    for body in &sent {
        if !client.send_vyrds_answer(chat, body)? {
            warn!(game = %redact(&game_id), "a Vyrds answer was not sent: not the group's referee");
            return Ok(());
        }
    }
    info!(
        game = %redact(&game_id),
        move_number = answer.move_number,
        parts,
        bodies = sent.len(),
        "sent a Vyrds answer"
    );
    Ok(())
}
