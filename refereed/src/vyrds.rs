//! vyrds-games: the referee's side of the Vyrds device keys (change
//! `vyrds-games`).
//!
//! One [`sweep`] after each client event: in every game group that names this
//! referee it stores the Vyrds key each device announced, bound to the MLS
//! sender, and forgets the keys of devices that left. It logs only a redacted
//! device id and a count, never a key.

use std::collections::{BTreeSet, HashMap};
use std::time::SystemTime;

use client::store::{VyrdsInboxBody, VyrdsInboxItem};
use client::{ChatId, Client, ClientError, UserId};
use protocol::vyrds_games::VYRDS_DEVICE_KEY_BYTES;
use referee::{Store, StoreError, VyrdsDeviceKey};
use tracing::info;

use crate::game_push::{ms, redact};

/// Why a sweep stopped.
#[derive(Debug, thiserror::Error)]
pub enum VyrdsError {
    /// The device core failed.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// The referee store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// How many inbox rows one read takes.
const INBOX_BATCH: usize = 100;

/// vyrds-games: A device announces its Vyrds key. One pass over the game
/// groups naming this referee: takes the announced device keys from the core,
/// then forgets those of departed devices.
pub fn sweep(client: &Client, store: &Store, now: SystemTime) -> Result<(), VyrdsError> {
    let Some(own) = client.user_id()? else {
        return Ok(());
    };
    let mut served: HashMap<Vec<u8>, ChatId> = HashMap::new();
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
    Ok(())
}

/// Stores every device key waiting in the core's Vyrds inbox, in the order
/// the keys arrived, so that a device's newest key is the one kept.
fn take_device_keys(
    client: &Client,
    store: &Store,
    served: &HashMap<Vec<u8>, ChatId>,
    now: SystemTime,
) -> Result<(), VyrdsError> {
    loop {
        let items = client.vyrds_key_inbox(INBOX_BATCH)?;
        let read = items.len();
        let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
        for item in items {
            if let Some(key) = device_key(item, served, now) {
                info!(device = %redact(&key.device), "stored a Vyrds device key");
                store.put_vyrds_device_key(&key)?;
            }
        }
        client.drop_vyrds_inbox(&ids)?;
        if read < INBOX_BATCH {
            return Ok(());
        }
    }
}

/// The row to store for an inbox item: `None` for a key from a group this
/// referee does not serve, from an unreadable sender, or of the wrong size.
fn device_key(
    item: VyrdsInboxItem,
    served: &HashMap<Vec<u8>, ChatId>,
    now: SystemTime,
) -> Option<VyrdsDeviceKey> {
    let VyrdsInboxBody::DeviceKey(public_key) = item.body else {
        return None;
    };
    if !served.contains_key(&item.group_id) || public_key.len() != VYRDS_DEVICE_KEY_BYTES {
        return None;
    }
    let user = UserId::parse(&item.sender_user)?;
    Some(VyrdsDeviceKey {
        group_id: item.group_id,
        user: user.to_string(),
        device: item.sender_device,
        public_key,
        updated_at_ms: ms(now),
    })
}

/// Forgets the key of every device that is no longer a member of the group.
fn forget_departed(
    client: &Client,
    store: &Store,
    group_id: &[u8],
    chat: ChatId,
) -> Result<(), VyrdsError> {
    let members: BTreeSet<(String, Vec<u8>)> = client
        .group_members(chat)?
        .into_iter()
        .map(|m| (m.user.to_string(), m.device.to_vec()))
        .collect();
    for key in store.vyrds_device_keys_in(group_id)? {
        if !members.contains(&(key.user.clone(), key.device.clone())) {
            store.delete_vyrds_device_key(group_id, &key.user, &key.device)?;
            info!(device = %redact(&key.device), "forgot a departed device's Vyrds key");
        }
    }
    Ok(())
}
