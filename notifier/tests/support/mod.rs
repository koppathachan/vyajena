#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "shared test helpers"
)]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use notifier::pb;
use notifier::{Core, Role};
use protocol::push_notifier::{SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES};
use push::{Deliver, Delivery, Payload};

/// A fake delivery: records every call and answers `answer`.
pub struct FakeDeliver {
    pub calls: Mutex<Vec<(push::pb::PushToken, Payload)>>,
    pub answer: Mutex<Delivery>,
}

impl FakeDeliver {
    pub fn new(answer: Delivery) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            answer: Mutex::new(answer),
        })
    }

    pub fn calls(&self) -> Vec<(push::pb::PushToken, Payload)> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[tonic::async_trait]
impl Deliver for FakeDeliver {
    async fn deliver(&self, token: &push::pb::PushToken, payload: &Payload) -> Delivery {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((token.clone(), payload.clone()));
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn core(deliver: Arc<dyn Deliver>) -> Core {
    Core::new(deliver, Duration::from_secs(60)).expect("core")
}

pub const BOB_PHONE: &str = "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0";

pub fn token(platform: pb::PushPlatform, token: &str) -> Option<pb::Target> {
    Some(pb::Target {
        to: Some(pb::target::To::Token(pb::PushToken {
            platform: platform as i32,
            token: token.to_owned(),
        })),
    })
}

pub fn wake(queued: u32) -> pb::SendRequest {
    pb::SendRequest {
        target: token(pb::PushPlatform::Apns, BOB_PHONE),
        payload: Some(pb::send_request::Payload::Wake(pb::WakePayload { queued })),
    }
}

pub fn sealed_sized(kid: usize, ciphertext: usize) -> pb::SendRequest {
    pb::SendRequest {
        target: token(pb::PushPlatform::Apns, BOB_PHONE),
        payload: Some(pb::send_request::Payload::Sealed(pb::SealedPayload {
            kid: vec![3; kid],
            ciphertext: vec![4; ciphertext],
        })),
    }
}

pub fn sealed() -> pb::SendRequest {
    sealed_sized(SEALED_PUSH_KID_BYTES, SEALED_PUSH_CIPHERTEXT_BYTES)
}

pub fn outcome(response: &pb::SendResponse) -> (pb::SendOutcome, pb::RejectReason) {
    (response.outcome(), response.reason())
}

pub async fn send(core: &Core, role: Role, request: pb::SendRequest) -> pb::SendResponse {
    core.send(role, request).await
}
