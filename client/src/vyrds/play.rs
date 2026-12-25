//! vyrds-games: Moves go sealed to the referee. Queues one request (a move or
//! a sync request) of this device as a `VyrdsToReferee` into the game group,
//! sealed to the key of the referee's accepted hello, and records it as
//! waiting for the referee's answer.

use std::time::SystemTime;

use super::seal::{Ask, Party, Request, seal_request};
use crate::ClientError;
use crate::engine::Shared;
use crate::events::UserId;
use crate::game_push::RefereeKey;
use crate::games::content::GAME_ID_LEN;
use crate::store::{AccountRow, OutgoingMessage, VyrdsRequestRow};

/// Where a request goes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Game<'a> {
    /// The chat the game is in.
    pub(crate) chat: i64,
    /// The chat's hidden game group.
    pub(crate) group_id: &'a [u8],
    /// The game.
    pub(crate) game_id: &'a [u8; GAME_ID_LEN],
}

/// Queues `ask` for `game`, made while the game had `move_number` accepted
/// moves. Returns false, queuing nothing, while the group's referee has not
/// announced its key.
pub(crate) fn queue_request(
    shared: &Shared,
    account: &AccountRow,
    game: Game<'_>,
    move_number: u32,
    ask: Ask,
    now: SystemTime,
) -> Result<bool, ClientError> {
    let store = &shared.store;
    let Some((public_key, key_id)) = store
        .game_push_group(game.group_id)?
        .and_then(|row| row.hello)
    else {
        return Ok(false);
    };
    let failed = |e: super::seal::VyrdsSealError| ClientError::Vyrds(e.to_string());
    let is_move = matches!(ask, Ask::Move(_));
    let user = UserId::new(account.username.clone(), account.server_id.clone());
    let request = Request::new(game.game_id, move_number, ask).map_err(failed)?;
    let sealed = seal_request(
        &RefereeKey { public_key, key_id },
        &Party {
            group_id: game.group_id,
            user: &user,
            device: &account.device_id,
        },
        &request,
    )
    .map_err(failed)?;
    let content = crate::messaging::encode_vyrds_to_referee(&sealed, now)
        .map_err(|e| ClientError::Vyrds(e.to_string()))?;
    let mut msg_id = [0u8; 16];
    getrandom::fill(&mut msg_id).map_err(|e| ClientError::Vyrds(e.to_string()))?;
    let group_chat = store.chat_of(game.group_id)?;
    let user = user.to_string();
    store.transaction(|| -> Result<(), crate::store::StoreError> {
        store.insert_outgoing_in(
            group_chat,
            &OutgoingMessage {
                msg_id,
                sender_user: &user,
                sender_device: account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        if is_move {
            store.clear_vyrds_refusal(game.chat, game.game_id)?;
        }
        store.add_vyrds_request(
            game.chat,
            game.game_id,
            &VyrdsRequestRow {
                request_id: request.request_id.clone(),
                move_number,
                is_move,
            },
        )
    })?;
    tracing::info!(chat = game.chat, is_move, "queued a Vyrds request");
    Ok(true)
}
