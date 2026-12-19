//! Every push body, built in one place for both providers and checked against
//! the closed allow-list of its kind (push-notifier: The notifier builds every
//! payload from a closed allow-list).
//!
//! Anything in a push body reaches Apple or Google. There are two kinds:
//!
//! - **Wake** (the chat server; message-delivery: Wake push payload is
//!   content-free and metadata-minimal): no content, sender, `group_id` or
//!   conversation type. The only text is the fixed fallback [`WAKE_TEXT`].
//!   - iOS: a visible alert with that text and `mutable-content`, plus
//!     [`APNS_QUEUED_KEY`], how many messages are queued for that device.
//!   - Android: a high-priority *data* message with no notification block.
//! - **Sealed** (the referee; game-push: The game push payload is sealed per
//!   device): the device's opaque key id and a fixed-size ciphertext. The only
//!   text is the fixed fallback [`SEALED_FALLBACK_TEXT`].
//!   - iOS: an alert with that text, `mutable-content`, [`APNS_KID_KEY`] and
//!     [`APNS_SEALED_KEY`], collapse id [`GAME_COLLAPSE_KEY`].
//!   - Android: a high-priority data message with [`FCM_SEALED_KEY`] and
//!     [`FCM_KID_KEY`], collapse key [`GAME_COLLAPSE_KEY`].
//!
//! The providers send nothing but what these functions return, and each body
//! passes [`is_allowed`] for its kind before it is sent.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
pub use protocol::push_notifier::{GAME_COLLAPSE_KEY, SEALED_FALLBACK_TEXT};
use protocol::push_notifier::{SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES};
use serde_json::{Value, json};

use crate::{COLLAPSE_KEY, Payload, WAKE_TEXT};

/// The one data key of the Android wake message.
pub const FCM_WAKE_KEY: &str = "wake";

/// The APNs key of the number of messages queued for the device.
pub const APNS_QUEUED_KEY: &str = "queued";

/// The APNs key of a sealed push's key id (base64url).
pub const APNS_KID_KEY: &str = "k";

/// The APNs key of a sealed push's ciphertext (base64url).
pub const APNS_SEALED_KEY: &str = "e";

/// The FCM data key of a sealed push's key id (base64url).
pub const FCM_KID_KEY: &str = "k";

/// The FCM data key of a sealed push's ciphertext (base64url).
pub const FCM_SEALED_KEY: &str = "g";

/// `ttl` of every FCM message.
const FCM_TTL: &str = "86400s";

/// The two payload kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The chat wake.
    Wake,
    /// The sealed game push.
    Sealed,
}

impl Kind {
    /// For logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wake => "wake",
            Self::Sealed => "sealed",
        }
    }

    /// The collapse id / key of this kind.
    pub fn collapse_key(self) -> &'static str {
        match self {
            Self::Wake => COLLAPSE_KEY,
            Self::Sealed => GAME_COLLAPSE_KEY,
        }
    }
}

/// Whether `kid` and `ciphertext` have the exact sealed sizes.
pub fn sealed_sizes_ok(kid: &[u8], ciphertext: &[u8]) -> bool {
    kid.len() == SEALED_PUSH_KID_BYTES && ciphertext.len() == SEALED_PUSH_CIPHERTEXT_BYTES
}

/// The APNs wake body: an alert with the fixed text, `mutable-content`, the
/// default sound, and the number of messages `queued` for the device (at least
/// 1). Nothing else.
pub fn apns(queued: u32) -> Value {
    json!({
        "aps": {
            "alert": { "body": WAKE_TEXT },
            "sound": "default",
            "mutable-content": 1,
        },
        APNS_QUEUED_KEY: queued.max(1),
    })
}

/// The FCM HTTP v1 wake request body for `token`: a high-priority data message
/// (no `notification` block) that wakes the app. Nothing else.
pub fn fcm(token: &str) -> Value {
    json!({
        "message": {
            "token": token,
            "data": { FCM_WAKE_KEY: "1" },
            "android": {
                "priority": "HIGH",
                "ttl": FCM_TTL,
                "collapse_key": COLLAPSE_KEY,
            },
        }
    })
}

/// The APNs sealed body: an alert with the fixed fallback text,
/// `mutable-content`, the default sound, the key id and the ciphertext.
pub fn apns_sealed(kid: &[u8], ciphertext: &[u8]) -> Value {
    json!({
        "aps": {
            "alert": { "body": SEALED_FALLBACK_TEXT },
            "sound": "default",
            "mutable-content": 1,
        },
        APNS_KID_KEY: URL_SAFE_NO_PAD.encode(kid),
        APNS_SEALED_KEY: URL_SAFE_NO_PAD.encode(ciphertext),
    })
}

/// The FCM sealed request body for `token`: a high-priority data message with
/// the ciphertext and the key id only.
pub fn fcm_sealed(token: &str, kid: &[u8], ciphertext: &[u8]) -> Value {
    json!({
        "message": {
            "token": token,
            "data": {
                FCM_SEALED_KEY: URL_SAFE_NO_PAD.encode(ciphertext),
                FCM_KID_KEY: URL_SAFE_NO_PAD.encode(kid),
            },
            "android": {
                "priority": "HIGH",
                "ttl": FCM_TTL,
                "collapse_key": GAME_COLLAPSE_KEY,
            },
        }
    })
}

/// The APNs body for `payload`, if it is inside its allow-list.
pub fn apns_body(payload: &Payload) -> Option<Value> {
    let body = match payload {
        Payload::Wake { queued } => apns(*queued),
        Payload::Sealed { kid, ciphertext } => apns_sealed(kid, ciphertext),
    };
    is_allowed(payload.kind(), &body).then_some(body)
}

/// The FCM request body for `payload` to `token`, if it is inside its
/// allow-list.
pub fn fcm_body(token: &str, payload: &Payload) -> Option<Value> {
    let body = match payload {
        Payload::Wake { .. } => fcm(token),
        Payload::Sealed { kid, ciphertext } => fcm_sealed(token, kid, ciphertext),
    };
    is_allowed(payload.kind(), &body).then_some(body)
}

/// Whether `body` (an APNs body or an FCM request body) carries only what its
/// `kind` allows: every leaf is on that kind's closed list, and no string is
/// anything but a known constant, the device token, or (sealed only) a key id
/// and a ciphertext that decode to their exact sizes. A new field, a different
/// text, a count outside a wake or a wrong size fails here.
pub fn is_allowed(kind: Kind, body: &Value) -> bool {
    let apns = body.get("aps").is_some();
    let mut leaves = Vec::new();
    collect(body, String::new(), &mut leaves);
    let all_allowed = leaves
        .iter()
        .all(|(path, leaf)| allowed(kind, path, leaf, apns));
    // A sealed body must carry both its key id and its ciphertext.
    let complete = match (kind, apns) {
        (Kind::Wake, _) => true,
        (Kind::Sealed, true) => has(&leaves, APNS_KID_KEY) && has(&leaves, APNS_SEALED_KEY),
        (Kind::Sealed, false) => has(&leaves, "message.data.k") && has(&leaves, "message.data.g"),
    };
    all_allowed && complete
}

/// [`is_allowed`] for a wake.
pub fn is_wake_only(body: &Value) -> bool {
    is_allowed(Kind::Wake, body)
}

fn has(leaves: &[(String, Value)], path: &str) -> bool {
    leaves.iter().any(|(p, _)| p == path)
}

fn collect(value: &Value, path: String, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let next = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                collect(inner, next, out);
            }
        }
        // Arrays are never part of a push body.
        _ => out.push((path, value.clone())),
    }
}

fn decodes_to(text: &str, len: usize) -> bool {
    URL_SAFE_NO_PAD
        .decode(text)
        .is_ok_and(|bytes| bytes.len() == len)
}

fn allowed(kind: Kind, path: &str, leaf: &Value, apns: bool) -> bool {
    let fallback = match kind {
        Kind::Wake => WAKE_TEXT,
        Kind::Sealed => SEALED_FALLBACK_TEXT,
    };
    match (kind, path, leaf) {
        (Kind::Wake, APNS_QUEUED_KEY, Value::Number(n)) => {
            apns && n.as_u64().is_some_and(|n| n >= 1)
        }
        (Kind::Sealed, APNS_KID_KEY, Value::String(k)) => {
            apns && decodes_to(k, SEALED_PUSH_KID_BYTES)
        }
        (Kind::Sealed, APNS_SEALED_KEY, Value::String(e)) => {
            apns && decodes_to(e, SEALED_PUSH_CIPHERTEXT_BYTES)
        }
        (_, "aps.alert.body", Value::String(text)) => text == fallback,
        (_, "aps.sound", Value::String(sound)) => sound == "default",
        (_, "aps.mutable-content", Value::Number(n)) => n.as_u64() == Some(1),
        // The FCM device token is the one per-device string.
        (_, "message.token", Value::String(_)) => true,
        (Kind::Wake, "message.data.wake", Value::String(flag)) => flag == "1",
        (Kind::Sealed, "message.data.k", Value::String(k)) => decodes_to(k, SEALED_PUSH_KID_BYTES),
        (Kind::Sealed, "message.data.g", Value::String(g)) => {
            decodes_to(g, SEALED_PUSH_CIPHERTEXT_BYTES)
        }
        (_, "message.android.priority", Value::String(p)) => p == "HIGH",
        (_, "message.android.ttl", Value::String(ttl)) => ttl == FCM_TTL,
        (_, "message.android.collapse_key", Value::String(key)) => key == kind.collapse_key(),
        _ => false,
    }
}
