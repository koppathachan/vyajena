//! game-push: Devices register sealed to the referee. The I/O side of the
//! registration state machine: for each refereed game group, build this
//! device's registration, ask [`super::registration_due`] whether it must go
//! out, and queue a `SealedToReferee` when it must. Used by the engine (after a
//! hello, a referee or mute change, or a commit) and by the client (a token or
//! setting change, logout).

use std::time::SystemTime;

use protocol::game_push::GamePushSetting;
use zeroize::Zeroizing;

use super::{GroupRegistrationState, RefereeKey, Registration, RegistrationSender};
use crate::ClientError;
use crate::engine::Shared;
use crate::events::{PushPlatform, UserId};
use crate::pb;
use crate::store::{AccountRow, OutgoingMessage};

/// What a device knows about one group's MLS state.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GroupFacts {
    /// The group carries `0xF0A4`.
    pub(crate) is_game: bool,
    /// Every leaf lists `0xF0A8`.
    pub(crate) gate_open: bool,
}

/// Queues every registration that is due (or, with `unregister`, an
/// unregister to every group registered with). Returns how many were queued.
pub(crate) fn sync_registrations(
    shared: &Shared,
    account: &AccountRow,
    facts: &dyn Fn(&[u8]) -> Option<GroupFacts>,
    unregister: bool,
    now: SystemTime,
) -> Result<usize, ClientError> {
    let store = &shared.store;
    let state = store.game_push_state()?;
    let platform = match pb::PushPlatform::try_from(state.platform) {
        Ok(pb::PushPlatform::Fcm) => PushPlatform::Fcm,
        Ok(pb::PushPlatform::Apns) => PushPlatform::Apns,
        _ => return Ok(0),
    };
    if state.token.is_empty() || shared.push_app_id.is_empty() {
        return Ok(0);
    }
    let setting = match pb::GamePushSetting::try_from(state.setting) {
        Ok(pb::GamePushSetting::EveryMove) => GamePushSetting::EveryMove,
        _ => GamePushSetting::MyTurn,
    };
    let setting_set_at = SystemTime::UNIX_EPOCH
        + std::time::Duration::from_millis(u64::try_from(state.setting_set_at_ms).unwrap_or(0));
    let user = UserId::new(account.username.clone(), account.server_id.clone());
    let user_text = user.to_string();
    let muted_all = store.muted_all()?;
    let mut queued = 0;
    for row in store.game_push_groups()? {
        let Some((public_key, key_id)) = row.hello.clone() else {
            continue;
        };
        // service-accounts: Only a service referee can be named referee; a
        // registration is sealed to nobody else.
        if row.referee.is_empty()
            || !crate::engine::step::hidden::referee_applies(
                store.pinned_class(&row.referee)?,
                &row.referee,
                &user_text,
                &account.server_id,
            )
        {
            continue;
        }
        let Some(facts) = facts(&row.group_id).filter(|f| f.is_game) else {
            continue;
        };
        let (kid, key) = device_key(shared, &row.referee)?;
        let registration = Registration {
            platform,
            token: state.token.clone(),
            app_id: shared.push_app_id.clone(),
            kid,
            key,
            setting,
            setting_set_at,
            muted: muted_all || store.is_conversation_muted(&row.group_id)?,
            unregister,
        };
        let referee_key = RefereeKey { public_key, key_id };
        let Some(fingerprint) = super::registration_due(
            &GroupRegistrationState {
                referee_key: Some(&referee_key),
                gate_open: facts.gate_open,
                last_sent: row.sent_fingerprint.as_deref(),
            },
            &registration,
        ) else {
            continue;
        };
        let sealed = super::seal_registration(
            &referee_key,
            &RegistrationSender {
                group_id: &row.group_id,
                user: &user,
                device: &account.device_id,
            },
            &registration,
        )
        .map_err(|e| ClientError::GamePush(e.to_string()))?;
        let content = crate::messaging::encode_sealed_to_referee(&sealed, now)
            .map_err(|e| ClientError::GamePush(e.to_string()))?;
        let chat = store.chat_of(&row.group_id)?;
        let mut msg_id = [0u8; 16];
        getrandom::fill(&mut msg_id).map_err(|e| ClientError::GamePush(e.to_string()))?;
        store.transaction(|| -> Result<(), crate::store::StoreError> {
            store.insert_outgoing_in(
                chat,
                &OutgoingMessage {
                    msg_id,
                    sender_user: &user_text,
                    sender_device: account.device_id,
                    content: &content,
                    created_at: now,
                },
            )?;
            store.set_game_push_sent(
                &row.group_id,
                (!unregister).then_some(fingerprint.as_slice()),
            )
        })?;
        queued += 1;
        tracing::info!(unregister, "queued a game push registration");
    }
    Ok(queued)
}

/// This device's `(kid, key)` for `referee`, made on first use.
fn device_key(
    shared: &Shared,
    referee: &str,
) -> Result<(Vec<u8>, Zeroizing<Vec<u8>>), ClientError> {
    let keys = &shared.game_push_keys;
    let game_push = |e: push_open::Error| ClientError::GamePush(e.to_string());
    if let Some(kid) = shared.store.game_push_kid(referee)?
        && let Some(key) = keys.get(&kid).map_err(game_push)?
    {
        return Ok((kid, key));
    }
    let (kid, key) = push_open::new_key().map_err(game_push)?;
    keys.set(&kid, &key).map_err(game_push)?;
    shared.store.set_game_push_kid(referee, &kid)?;
    Ok((kid.to_vec(), key))
}

/// game-push: Each device holds its own game push key. Deletes every game push
/// key this device holds (a token change rotates them; logout removes them).
pub(crate) fn forget_keys(shared: &Shared) -> Result<(), ClientError> {
    for (_, kid) in shared.store.game_push_kids()? {
        shared
            .game_push_keys
            .delete(&kid)
            .map_err(|e| ClientError::GamePush(e.to_string()))?;
    }
    shared.store.clear_game_push_kids()?;
    Ok(())
}
