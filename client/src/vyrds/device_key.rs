//! vyrds-games: A device announces its Vyrds key. One HPKE key pair per
//! device for sealed Vyrds replies: the secret it is derived from lives only
//! in the key store, and the public key is posted as a silent `VyrdsDeviceKey`
//! in each game group where the user plays Vyrds.

use std::time::SystemTime;

use super::seal::{DeviceKeyPair, device_key_from_secret};
use crate::ClientError;
use crate::engine::Shared;
use crate::engine::step::vyrds as rule;
use crate::events::UserId;
use crate::keystore::{KeyName, KeyStore, get_or_create};
use crate::store::{AccountRow, OutgoingMessage};

/// The length of the secret the device key is derived from.
pub const DEVICE_KEY_SECRET_LEN: usize = 32;

/// This device's Vyrds key pair, made on first use.
pub fn device_key(keys: &dyn KeyStore) -> Result<DeviceKeyPair, ClientError> {
    let secret = get_or_create(keys, KeyName::VyrdsDeviceKey, DEVICE_KEY_SECRET_LEN)?;
    device_key_from_secret(&secret).map_err(|e| ClientError::Vyrds(e.to_string()))
}

/// Deletes the device key's secret (logout).
pub fn forget_device_key(keys: &dyn KeyStore) -> Result<(), ClientError> {
    Ok(keys.delete(KeyName::VyrdsDeviceKey)?)
}

/// Queues this device's `VyrdsDeviceKey` into the game group `group_id` when
/// it is due there ([`rule::key_post_due`]), and records it as posted. The
/// requests the chat's games still wait on are forgotten with it: they were
/// sealed to a referee key the group no longer has, or sent before this
/// device was added again. Returns whether one was queued.
pub(crate) fn post_if_due(
    shared: &Shared,
    account: &AccountRow,
    group_id: &[u8],
    now: SystemTime,
) -> Result<bool, ClientError> {
    let store = &shared.store;
    let Some((_, referee_key_id)) = store.game_push_group(group_id)?.and_then(|row| row.hello)
    else {
        return Ok(false);
    };
    let key = device_key(shared.key_store.as_ref())?;
    let posted = store.vyrds_key_posted(group_id)?;
    if !rule::key_post_due(
        posted.as_ref().map(crate::store::VyrdsKeyPost::as_parts),
        &key.public_key,
        Some(&referee_key_id),
    ) {
        return Ok(false);
    }
    let parent_chat = store
        .game_group_parent(group_id)?
        .map(|parent| store.chat_of(&parent))
        .transpose()?;
    let content = crate::messaging::encode_vyrds_device_key(&key.public_key, now)
        .map_err(|e| ClientError::Vyrds(e.to_string()))?;
    let chat = store.chat_of(group_id)?;
    let mut msg_id = [0u8; 16];
    getrandom::fill(&mut msg_id).map_err(|e| ClientError::Vyrds(e.to_string()))?;
    let user = UserId::new(account.username.clone(), account.server_id.clone()).to_string();
    store.transaction(|| -> Result<(), crate::store::StoreError> {
        store.insert_outgoing_in(
            chat,
            &OutgoingMessage {
                msg_id,
                sender_user: &user,
                sender_device: account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        if let Some(parent_chat) = parent_chat {
            store.clear_vyrds_requests(parent_chat)?;
        }
        store.set_vyrds_key_posted(group_id, &key.public_key, &referee_key_id)
    })?;
    tracing::info!(chat, "queued the Vyrds device key");
    Ok(true)
}
