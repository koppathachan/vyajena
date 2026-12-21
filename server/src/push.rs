//! Wake pings: the chat server's push policy (server-runtime: Wake pings go
//! through the notifier; message-delivery: Content-free wake pings).
//!
//! The messaging service asks for a ping when it adds an entry for a device
//! that has no open `Connect` stream and has a push token, rate-limited per
//! device by [`PingLimiter`]. The ping itself goes through the notifier
//! (`push::Notifier`, change `notifier-service`): the server holds no push
//! credentials and sends `WakePayload{queued}` and the device's token only.
//!
//! - [`push::LocalSocketNotifier`]: `[notifier] socket` in the config.
//! - [`push::LoggingNotifier`]: no `[notifier]` section; sends nothing.
//! - [`proxy`]: the CONNECT proxy the notifier dials out through (D5), still run
//!   as `vyajena-server egress-proxy`.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use protocol::device_identity::DeviceId;
pub use protocol::message_delivery::WAKE_PING_MIN_INTERVAL;
pub use push::proxy;
pub use push::{LoggingNotifier, Notifier, NotifierConfig, Payload, SendResult, Target};

use crate::pb;

/// The device's push token as the notifier's request carries it.
pub fn target(token: &pb::PushToken) -> Target {
    Target::Token(push::pb::PushToken {
        platform: token.platform,
        token: token.token.clone(),
    })
}

/// The token's platform name for logs.
pub fn platform_name(token: &pb::PushToken) -> &'static str {
    pb::PushPlatform::try_from(token.platform)
        .map(|p| p.as_str_name())
        .unwrap_or("PUSH_PLATFORM_UNKNOWN")
}

/// Wakes `device_id` through `token` with `queued` messages waiting, through
/// `notifier`, and logs one line: the redacted device id, the platform and the
/// outcome. A `TokenInvalid` answer is the caller's to act on; everything but
/// `Sent` and `TokenInvalid` is a dropped wake, which the catch-up sweep sends
/// again later (push-notifier: Callers degrade when the notifier is down).
pub async fn wake(
    notifier: &dyn Notifier,
    device_id: DeviceId,
    token: &pb::PushToken,
    queued: u32,
) -> SendResult {
    let result = notifier.send(target(token), Payload::Wake { queued }).await;
    let device = crate::runtime::redact(&device_id);
    let platform = platform_name(token);
    match result {
        SendResult::Sent | SendResult::TokenInvalid => {
            tracing::info!(%device, platform, outcome = result.as_str(), "wake ping")
        }
        SendResult::Rejected(reason) => tracing::warn!(
            %device,
            platform,
            outcome = result.as_str(),
            reason = reason.as_str_name(),
            "wake ping"
        ),
        SendResult::RetryLater(_) | SendResult::NotSent => {
            tracing::warn!(%device, platform, outcome = result.as_str(), "wake ping dropped")
        }
    }
    result
}

/// Whether a wake's answer means the device's push token is dead and is
/// cleared: only `TokenInvalid`. A dropped, refused or unsent wake keeps the
/// token (push-notifier: Callers degrade when the notifier is down).
pub fn clears_token(result: SendResult) -> bool {
    matches!(result, SendResult::TokenInvalid)
}

/// Whether a device with push token `token` may be woken again for a backlog
/// whose newest notifiable entry is `newest`, when a platform-accepted wake push
/// already announced its entries up to `alerted` (message-delivery: An alerted
/// backlog is not re-alerted). Only an APNs wake is a visible alert the phone
/// shows without the app, so only it is held back; an FCM wake is a data
/// message that makes the app catch up and is always allowed.
pub fn alert_again(token: &pb::PushToken, newest: Option<u64>, alerted: Option<u64>) -> bool {
    if token.platform != pb::PushPlatform::Apns as i32 {
        return true;
    }
    match (newest, alerted) {
        (Some(newest), Some(alerted)) => newest > alerted,
        _ => true,
    }
}

/// What kind of wake ping is being rate-limited (message-delivery: Content-free
/// wake pings). The class decides which interval applies, so a real message is
/// never starved by an unrelated nudge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PingClass {
    /// A newly-queued user-visible message — the write path, or the stream-loss
    /// re-ping that exists to deliver a pending message. Floored by the short
    /// message interval and never suppressed by a nudge.
    Message,
    /// A catch-up sweep ping or an own-access admin-event ping. Keeps the 60 s
    /// cadence and does not reset the message interval.
    Nudge,
}

/// The last ping times for one device.
#[derive(Debug, Clone, Copy)]
struct Last {
    /// The last ping of any class.
    any: SystemTime,
    /// The last `Message`-class ping, if any.
    message: Option<SystemTime>,
}

/// When each device was last pinged, per class, so a real message is never starved
/// by a catch-up or own-access nudge (message-delivery: Content-free wake pings).
#[derive(Debug, Default)]
pub struct PingLimiter {
    last: Mutex<HashMap<DeviceId, Last>>,
}

impl PingLimiter {
    /// Whether `device_id` may be pinged at `now` for `class`; if so, records it.
    /// A `Message` is allowed once `message_interval` has passed since the last
    /// message ping, ignoring any nudge in between; a `Nudge` is allowed once
    /// `nudge_interval` has passed since the last ping of any class and does not
    /// reset the message interval. A ping inside its interval is dropped, not
    /// deferred: the device catches up on its next connect, and the on-device
    /// collapse key means repeats collapse to one notification.
    pub fn take(
        &self,
        device_id: &DeviceId,
        now: SystemTime,
        class: PingClass,
        message_interval: Duration,
        nudge_interval: Duration,
    ) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = last.get(device_id).copied();
        let elapsed = |at: SystemTime, interval: Duration| {
            now.duration_since(at).is_ok_and(|since| since >= interval)
        };
        let allowed = match class {
            PingClass::Message => entry
                .and_then(|l| l.message)
                .is_none_or(|at| elapsed(at, message_interval)),
            PingClass::Nudge => entry.is_none_or(|l| elapsed(l.any, nudge_interval)),
        };
        if allowed {
            let message = match class {
                PingClass::Message => Some(now),
                PingClass::Nudge => entry.and_then(|l| l.message),
            };
            last.insert(*device_id, Last { any: now, message });
        }
        allowed
    }
}
