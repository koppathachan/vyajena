//! push-notifier: the host-internal push sender's sockets, timings, rate
//! ceilings and the sealed game payload's sizes (change `notifier-service`).

use std::time::{Duration, SystemTime};

/// The notifier's runtime directory, which holds its sockets (One send call over
/// local sockets).
pub const NOTIFY_RUNTIME_DIR: &str = "/run/vyajena-notify";

/// The chat server's socket, in [`NOTIFY_RUNTIME_DIR`] (The caller's socket
/// decides what it may send).
pub const CHAT_SOCKET: &str = "chat.sock";

/// The referee's socket, in [`NOTIFY_RUNTIME_DIR`].
pub const GAME_SOCKET: &str = "game.sock";

/// A caller's deadline for one `Notifier.Send`, above the notifier's own
/// `max_wait` for retries (Callers degrade when the notifier is down).
pub const NOTIFY_CALL_TIMEOUT: Duration = Duration::from_secs(70);

/// The most sends to one token from one role in any minute (Rate ceilings per
/// token and per role).
pub const NOTIFY_TOKEN_PER_MINUTE: usize = 12;

/// The most sends to one token from one role in any hour.
pub const NOTIFY_TOKEN_PER_HOUR: usize = 240;

/// The most sends from one role, all tokens together, in any minute.
pub const NOTIFY_ROLE_PER_MINUTE: usize = 600;

/// The exact length of a sealed game push's key id (The notifier builds every
/// payload from a closed allow-list).
pub const SEALED_PUSH_KID_BYTES: usize = 8;

/// The exact length of a sealed game push's ciphertext: a 12-byte nonce, a
/// 256-byte padded body and a 16-byte tag (game-push: The game push payload is
/// sealed per device).
pub const SEALED_PUSH_CIPHERTEXT_BYTES: usize = 12 + 256 + 16;

/// The only text a sealed game push shows on its own, when the device cannot
/// open it.
pub const SEALED_FALLBACK_TEXT: &str = "Game update";

/// The collapse id of a sealed game push; different from the chat wake's, so
/// neither replaces the other.
pub const GAME_COLLAPSE_KEY: &str = "game";

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// The answer of [`ceiling`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ceiling {
    /// One more send is within every ceiling.
    Allowed,
    /// One more send would pass a ceiling; the earliest time it would not is
    /// this long from now.
    Exceeded {
        /// When to try again.
        retry_after: Duration,
    },
}

/// Whether one more send at `now` stays within the ceilings (Rate ceilings per
/// token and per role), given the times of the role's earlier sends to this token
/// (`token_sends`) and of all the role's earlier sends (`role_sends`), in any
/// order. Sends older than the window they count for are ignored, so a caller
/// may keep the last hour and prune lazily.
pub fn ceiling(token_sends: &[SystemTime], role_sends: &[SystemTime], now: SystemTime) -> Ceiling {
    let checks = [
        (token_sends, MINUTE, NOTIFY_TOKEN_PER_MINUTE),
        (token_sends, HOUR, NOTIFY_TOKEN_PER_HOUR),
        (role_sends, MINUTE, NOTIFY_ROLE_PER_MINUTE),
    ];
    let mut wait: Option<Duration> = None;
    for (sends, window, limit) in checks {
        if let Some(after) = over(sends, window, limit, now) {
            wait = Some(wait.map_or(after, |w| w.max(after)));
        }
    }
    match wait {
        None => Ceiling::Allowed,
        Some(retry_after) => Ceiling::Exceeded { retry_after },
    }
}

/// If `limit` sends already fall within `window` before `now`, how long until
/// enough of them leave it for one more.
fn over(sends: &[SystemTime], window: Duration, limit: usize, now: SystemTime) -> Option<Duration> {
    let mut ages: Vec<Duration> = sends
        .iter()
        .map(|at| now.duration_since(*at).unwrap_or_default())
        .filter(|age| *age < window)
        .collect();
    if ages.len() < limit {
        return None;
    }
    // Youngest first: once the `limit`-th youngest send leaves the window, fewer
    // than `limit` remain in it.
    ages.sort_unstable();
    let age = ages
        .get(limit.saturating_sub(1))
        .copied()
        .unwrap_or_default();
    Some(window.saturating_sub(age))
}
