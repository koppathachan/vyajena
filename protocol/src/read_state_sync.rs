//! read-state-sync: the rules and bounds the device core and the server agree on
//! for converging a user's read state across their own devices, zero-knowledge to
//! the server (change `cross-device-read-state`). The transport
//! (`ReadStateRequest`, `ReadStateUpdate`) and the sealed payload
//! (`ReadStatePayload`, `SealedReadState`) live in the protos.

use std::time::{Duration, Instant};

/// The longest a device waits after a local read before pushing the changed
/// read marks to its own connected devices (design: Signal volume). Every read
/// within the window rides in one push, so scrolling through a chat sends one
/// update, not one per message.
pub const PUSH_DELAY: Duration = Duration::from_secs(1);

/// The most conversation marks in one `ReadStatePayload`. A larger read state
/// is split into several updates; a receiver ignores an update over the cap.
/// One mark is under 64 bytes, so an update stays far below one gRPC frame.
pub const MAX_MARKS_PER_UPDATE: usize = 1024;

/// The longest `DeviceName.name`, in bytes (Device names stay between a user's own
/// devices).
pub const MAX_DEVICE_NAME_BYTES: usize = 64;

/// The HPKE `info` string binding a sealed read state to this protocol and
/// version, so a ciphertext sealed for another purpose cannot be opened here.
pub const HPKE_INFO: &[u8] = b"vyajena.v1 read-state-sync";

/// Signing label of a `ReadStateRequest`'s signature.
pub const REQUEST_LABEL: &[u8] = b"vyajena.v1 read-state-request";

/// Signing label of a `SealedReadState`'s signature.
pub const UPDATE_LABEL: &[u8] = b"vyajena.v1 read-state-update";

/// Whether a push whose first unsent local read happened at `first_dirty` is
/// due at `now`: once [`PUSH_DELAY`] has passed, never before.
#[must_use]
pub fn push_due(first_dirty: Instant, now: Instant) -> bool {
    now.saturating_duration_since(first_dirty) >= PUSH_DELAY
}

/// The monotonic, idempotent merge of one conversation's read mark (Read state
/// merges monotonically and idempotently): the mark to advance to when a device
/// whose mark is at `local` receives `received`, or `None` when `received` is at
/// or behind `local` (nothing changes, nothing is marked unread).
#[must_use]
pub fn merge_mark(local: u64, received: u64) -> Option<u64> {
    (received > local).then_some(received)
}

/// The bytes a requester signs with its device key over its fresh public key:
/// `REQUEST_LABEL | recipient_hpke_key`, each preceded by its u32 length.
#[must_use]
pub fn request_transcript(recipient_hpke_key: &[u8]) -> Vec<u8> {
    framed(&[REQUEST_LABEL, recipient_hpke_key])
}

/// The bytes a sender signs over a sealed read state, binding it to the
/// recipient's key: `UPDATE_LABEL | kem_output | ciphertext |
/// recipient_hpke_key`, each preceded by its u32 length so no two field splits
/// collide.
#[must_use]
pub fn update_transcript(
    kem_output: &[u8],
    ciphertext: &[u8],
    recipient_hpke_key: &[u8],
) -> Vec<u8> {
    framed(&[UPDATE_LABEL, kem_output, ciphertext, recipient_hpke_key])
}

fn framed(fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fields.iter().map(|f| f.len() + 4).sum());
    for field in fields {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}
