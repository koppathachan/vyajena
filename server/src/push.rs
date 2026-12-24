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
/// backlog is not re-alerted). A stream opening clears `alerted`. Only an APNs wake is a visible alert the phone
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

/// What [`PingLimiter::take`] decided about one ping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    /// Send it now; it is recorded as sent.
    Allowed,
    /// A `Message` inside its interval: one trailing ping is now due when the
    /// interval ends ([`PingLimiter::due`]).
    Deferred,
    /// A `Message` inside its interval whose trailing ping was already due.
    AlreadyDeferred,
    /// A `Nudge` inside its interval: dropped, the next sweep tries again.
    Dropped,
}

/// The last ping times for one device.
#[derive(Debug, Clone, Copy)]
struct Last {
    /// The last ping of any class.
    any: SystemTime,
    /// The last `Message`-class ping, if any.
    message: Option<SystemTime>,
}

/// The trailing ping one device is owed.
#[derive(Debug, Clone, Copy)]
struct Trailing {
    /// When the message interval ends.
    at: SystemTime,
    /// The newest notifiable entry it is owed for.
    newest: Option<u64>,
}

/// When each device was last pinged, per class, so a real message is never starved
/// by a catch-up or own-access nudge (message-delivery: Content-free wake pings),
/// and the trailing pings owed for messages inside the interval (message-delivery:
/// A rate-limited message gets one trailing ping).
#[derive(Debug, Default)]
pub struct PingLimiter {
    last: Mutex<HashMap<DeviceId, Last>>,
    trailing: Mutex<HashMap<DeviceId, Trailing>>,
}

impl PingLimiter {
    /// Decides whether `device_id` may be pinged at `now` for `class`, for a
    /// backlog whose newest notifiable entry is `newest`, and records it.
    /// A `Message` is allowed once `message_interval` has passed since the last
    /// message ping, ignoring any nudge in between, and is otherwise deferred to
    /// the end of that interval; a `Nudge` is allowed once `nudge_interval` has
    /// passed since the last ping of any class, does not reset the message
    /// interval, and is otherwise dropped. An allowed ping settles a trailing
    /// one owed for nothing newer.
    pub fn take(
        &self,
        device_id: &DeviceId,
        now: SystemTime,
        class: PingClass,
        newest: Option<u64>,
        message_interval: Duration,
        nudge_interval: Duration,
    ) -> Take {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let mut trailing = self.trailing.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = last.get(device_id).copied();
        let last_message = entry.and_then(|l| l.message);
        let (previous, interval) = match class {
            PingClass::Message => (last_message, message_interval),
            PingClass::Nudge => (entry.map(|l| l.any), nudge_interval),
        };
        let limited_since =
            previous.filter(|at| now.duration_since(*at).is_ok_and(|since| since < interval));
        let Some(since) = limited_since else {
            let message = match class {
                PingClass::Message => Some(now),
                PingClass::Nudge => last_message,
            };
            last.insert(*device_id, Last { any: now, message });
            if trailing.get(device_id).is_some_and(|t| t.newest <= newest) {
                trailing.remove(device_id);
            }
            return Take::Allowed;
        };
        if class == PingClass::Nudge {
            return Take::Dropped;
        }
        let owed = Trailing {
            at: since + interval,
            newest,
        };
        match trailing.insert(*device_id, owed) {
            None => Take::Deferred,
            Some(earlier) => {
                trailing.insert(
                    *device_id,
                    Trailing {
                        newest: newest.max(earlier.newest),
                        ..owed
                    },
                );
                Take::AlreadyDeferred
            }
        }
    }

    /// Takes the devices whose trailing ping is due at `now`.
    pub fn due(&self, now: SystemTime) -> Vec<DeviceId> {
        let mut trailing = self.trailing.lock().unwrap_or_else(PoisonError::into_inner);
        let due: Vec<DeviceId> = trailing
            .iter()
            .filter(|(_, t)| t.at <= now)
            .map(|(id, _)| *id)
            .collect();
        for device_id in &due {
            trailing.remove(device_id);
        }
        due
    }
}

/// Why no wake push was sent to an offline device (message-delivery: A skipped
/// alert is traceable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Nothing in the queue may alert: control or silent entries, the user's
    /// own messages, muted chats, unjoined channels.
    NoNotifiableBacklog,
    /// The user muted the conversation or the whole app.
    Muted,
    /// The device has no push token.
    NoPushToken,
    /// An alert the platform accepted already announced everything queued.
    Alerted,
    /// The device opened a stream meanwhile.
    Connected,
    /// Inside the nudge interval; the next sweep tries again.
    RateLimited,
    /// Inside the message interval; a trailing ping follows.
    Deferred,
    /// The sweep used up its catch-up attempts for this backlog.
    AttemptsExhausted,
}

impl Skip {
    /// The reason as logged.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoNotifiableBacklog => "no_notifiable_backlog",
            Self::Muted => "muted",
            Self::NoPushToken => "no_push_token",
            Self::Alerted => "alerted",
            Self::Connected => "connected",
            Self::RateLimited => "rate_limited",
            Self::Deferred => "deferred",
            Self::AttemptsExhausted => "attempts_exhausted",
        }
    }
}

/// The last logged skip of each device, so a sweep that skips the same backlog
/// for the same reason every minute logs it once (message-delivery: A skipped
/// alert is traceable).
#[derive(Debug, Default)]
pub struct SkipLog {
    last: Mutex<HashMap<DeviceId, (Skip, Option<u64>)>>,
}

impl SkipLog {
    /// Whether skipping `device_id` for `skip`, with `newest` its newest
    /// notifiable entry, differs from the last skip noted for it; notes it.
    pub fn is_news(&self, device_id: &DeviceId, skip: Skip, newest: Option<u64>) -> bool {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(*device_id, (skip, newest))
            != Some((skip, newest))
    }

    /// `device_id` was pinged: its next skip is news.
    pub fn clear(&self, device_id: &DeviceId) {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(device_id);
    }

    /// Logs one line for the skip if it is news: the redacted device id and the
    /// reason, nothing else.
    pub fn log(&self, device_id: &DeviceId, skip: Skip, newest: Option<u64>) {
        if self.is_news(device_id, skip, newest) {
            tracing::info!(
                device = %crate::runtime::redact(device_id),
                reason = skip.as_str(),
                "wake ping skipped"
            );
        }
    }
}
