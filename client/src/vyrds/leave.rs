//! game-exit: A played game can be left while the referee is away. The sealed
//! resignation a device owes the referee for a Vyrds game its user left.

use std::time::SystemTime;

use super::play::{Game, queue_request};
use super::seal::Ask;
use crate::ClientError;
use crate::engine::Shared;
use crate::engine::step::game_exit::resignation_due;
use crate::events::UserId;
use crate::games::content::GAME_ID_LEN;
use crate::store::AccountRow;

/// Queues the resignation of the game `(chat, game_id)` when one is due and the
/// referee's key is known. Returns whether one was queued.
pub(crate) fn resign_if_due(
    shared: &Shared,
    account: &AccountRow,
    chat: i64,
    game_id: &[u8; GAME_ID_LEN],
    now: SystemTime,
) -> Result<bool, ClientError> {
    let store = &shared.store;
    let Some(exit) = store.game_exit(chat, game_id)? else {
        return Ok(false);
    };
    let Some(seats) = store.vyrds_seats(chat, game_id)? else {
        return Ok(false);
    };
    let Some(group_id) = store.joined_game_group_of_chat(chat)? else {
        return Ok(false);
    };
    let Some((_, key_id)) = store.game_push_group(&group_id)?.and_then(|row| row.hello) else {
        return Ok(false);
    };
    let own = UserId::new(account.username.clone(), account.server_id.clone());
    let move_number = store
        .vyrds_table(chat, game_id)?
        .map_or(0, |table| table.move_number);
    if !resignation_due(
        seats.is_player(&own),
        store.vyrds_facts(chat, game_id)?,
        move_number,
        &key_id,
        exit.resigned.as_ref().map(|(at, to)| (*at, to.as_slice())),
    ) {
        return Ok(false);
    }
    store.transaction(|| -> Result<bool, ClientError> {
        let queued = queue_request(
            shared,
            account,
            Game {
                chat,
                group_id: &group_id,
                game_id,
            },
            move_number,
            Ask::Move(super::view::resignation()),
            now,
        )?;
        if queued {
            store.set_game_resigned(chat, game_id, move_number, &key_id)?;
        }
        Ok(queued)
    })
}
