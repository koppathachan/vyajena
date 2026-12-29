//! message-delivery: message ids, queues, retention, wake pings.

use std::time::Duration;

use crate::DAY;

/// Length of a client-generated `Envelope.msg_id` (Envelope).
pub const MSG_ID_LEN: usize = 16;

/// Maximum application entries in one device's queue (Per-device queues).
pub const QUEUE_CAP: usize = 20_000;

/// `APPLICATION` queue entries are deleted this long after `accepted_at`
/// (Expiry and gap notice).
pub const QUEUE_ENTRY_TTL: Duration = Duration::from_secs(30 * DAY);

/// Commit-log entries (`COMMIT` / `PROPOSAL` / `WELCOME`) are kept until every
/// device that must receive them acknowledges, or this long after `accepted_at`,
/// whichever comes first (Commit log). The default; an operator may raise it in
/// config and SHALL keep it `>= QUEUE_ENTRY_TTL`. Twice that, so a device paused
/// after `INACTIVITY_TIMEOUT` still finds the commits its last messages need.
pub const COMMIT_LOG_TTL: Duration = Duration::from_secs(60 * DAY);

/// The server deduplicates accepted envelopes on (sender device, `msg_id`) for at
/// least this long (Idempotent sends).
pub const DEDUP_MIN_RETENTION: Duration = QUEUE_ENTRY_TTL;

/// The server sends at most one wake ping per device per this interval for a
/// catch-up or own-access **nudge** (Content-free wake pings).
pub const WAKE_PING_MIN_INTERVAL: Duration = Duration::from_secs(60);

/// The minimum interval between wake pings for a newly-queued **notifiable
/// message** to one device (Content-free wake pings). A message ping is floored by
/// this, not by [`WAKE_PING_MIN_INTERVAL`], and is never suppressed by a nudge, so
/// a real message is not starved by an unrelated catch-up or own-access ping. The
/// on-device `collapse_key` means pings inside this window collapse to one
/// notification.
pub const NEW_MESSAGE_PING_MIN_INTERVAL: Duration = Duration::from_secs(10);

/// The most catch-up wake pings the sweep sends for one offline device's backlog
/// before it gives up, so a device whose app is gone is not pinged forever
/// (Sweep catch-up wake ping). The count is reset when the device drains its
/// backlog or reconnects. A platform "unregistered" response clears the token
/// before this bound is reached anyway (server-runtime: Push errors).
pub const CATCH_UP_MAX: u32 = 5;
