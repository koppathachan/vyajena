//! A notifier that records every wake ping and logs it like the logging
//! notifier. A test can make it answer "token invalid" for chosen tokens, or
//! pass each ping on to another notifier (a real one on a socket). The device a
//! ping is for is looked up by its token in the server's store.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use protocol::device_identity::DeviceId;
use server::pb as spb;
use server::push::{LoggingNotifier, Notifier, Payload, SendResult, Target};
use server::store::Store;

/// The pings sent so far, shared with the test.
#[derive(Clone, Default)]
pub struct RecordingPush {
    sent: Arc<Mutex<Vec<(DeviceId, spb::PushToken)>>>,
    queued: Arc<Mutex<Vec<(DeviceId, u32)>>>,
    invalid: Arc<Mutex<HashSet<String>>>,
    not_sent: Arc<Mutex<HashSet<String>>>,
    forward: Arc<Mutex<Option<Arc<dyn Notifier>>>>,
    store: Arc<OnceLock<Store>>,
}

impl std::fmt::Debug for RecordingPush {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecordingPush")
            .field("sent", &self.sent)
            .finish()
    }
}

impl RecordingPush {
    /// The server's store, to find the device a token belongs to.
    pub fn attach(&self, store: Store) {
        let _ = self.store.set(store);
    }

    /// Every ping so far, oldest first.
    pub fn sent(&self) -> Vec<(DeviceId, spb::PushToken)> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The queued count of each ping to `device_id` so far, oldest first.
    pub fn queued(&self, device_id: &DeviceId) -> Vec<u32> {
        self.queued
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(id, _)| id == device_id)
            .map(|(_, queued)| *queued)
            .collect()
    }

    /// Pings sent to `device_id` so far.
    pub fn count(&self, device_id: &DeviceId) -> usize {
        self.sent().iter().filter(|(id, _)| id == device_id).count()
    }

    /// From now on, pings to `token` answer [`SendResult::TokenInvalid`].
    pub fn answer_invalid(&self, token: &str) {
        self.invalid
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(token.to_owned());
    }

    /// Pings to `token` answer [`SendResult::NotSent`] while `not_sent` is true.
    pub fn answer_not_sent(&self, token: &str, not_sent: bool) {
        let mut set = self.not_sent.lock().unwrap_or_else(PoisonError::into_inner);
        if not_sent {
            set.insert(token.to_owned());
        } else {
            set.remove(token);
        }
    }

    /// From now on, every ping also goes to `notifier`, whose answer counts.
    pub fn forward_to(&self, notifier: Arc<dyn Notifier>) {
        *self.forward.lock().unwrap_or_else(PoisonError::into_inner) = Some(notifier);
    }

    async fn device_of(&self, token: &str) -> DeviceId {
        let Some(store) = self.store.get() else {
            return DeviceId::default();
        };
        let token = token.to_owned();
        store
            .call(move |conn| {
                let id: Option<Vec<u8>> = conn
                    .query_row(
                        "SELECT device_id FROM devices WHERE push_token = ?1",
                        [token],
                        |row| row.get(0),
                    )
                    .ok();
                Ok(id)
            })
            .await
            .ok()
            .flatten()
            .and_then(|id| id.try_into().ok())
            .unwrap_or_default()
    }
}

#[tonic::async_trait]
impl Notifier for RecordingPush {
    async fn send(&self, target: Target, payload: Payload) -> SendResult {
        let Target::Token(token) = &target;
        let token = spb::PushToken {
            platform: token.platform,
            token: token.token.clone(),
        };
        let device_id = self.device_of(&token.token).await;
        let Payload::Wake { queued } = payload else {
            panic!("the chat server sent a non-wake payload");
        };
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((device_id, token.clone()));
        self.queued
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((device_id, queued));
        let forward = self
            .forward
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(notifier) = forward {
            return notifier.send(target, payload).await;
        }
        let invalid = self
            .invalid
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&token.token);
        let not_sent = self
            .not_sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&token.token);
        LoggingNotifier.send(target, payload).await;
        if not_sent {
            SendResult::NotSent
        } else if invalid {
            SendResult::TokenInvalid
        } else {
            SendResult::Sent
        }
    }
}
