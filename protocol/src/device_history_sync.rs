//! device-history-sync: bounds the server and the device core agree on for the
//! peer-to-peer, E2EE history backfill to a freshly linked or re-added device
//! (change `device-history-sync`). The transport (`HistoryRequest`,
//! `HistoryBundle`) and the sealed payload (`HistoryPayload`, `SealedBundle`)
//! live in the protos; these are the numeric limits that the wire cannot express.

/// Length of a `HistoryRequest.request_id`, chosen at random by the requesting
/// device (A joining device requests history for groups it lacks). The answering
/// `HistoryBundle` echoes it and the source binds its signature to it, so a
/// bundle cannot be replayed against a later request.
pub const REQUEST_ID_LEN: usize = 16;

/// The most recent messages a `HistoryRequest` with a non-zero `recent_limit`
/// copies; the source clamps any such limit to this. A `recent_limit` of 0
/// means full history, which no message count caps (a new device always asks
/// for it).
pub const MAX_RECENT_WINDOW: u32 = 500;

/// The most bytes of sealed payload (`HistoryBundle.sealed`) in one chunk (An
/// online source device serves a bounded E2EE bundle). A larger bundle is split
/// into ordered chunks under this cap; the joiner applies them idempotently. Well
/// within gRPC's default 4 MB frame size, leaving room for the rest of the frame.
pub const MAX_CHUNK_BYTES: usize = 256 * 1024;

/// The HPKE `info` string binding a sealed bundle to this protocol and version
/// (An online source device serves a bounded E2EE bundle). Both sides pass it to
/// HPKE seal/open, so a ciphertext sealed for another purpose cannot be opened
/// here and vice versa.
pub const HPKE_INFO: &[u8] = b"vyajena.v1 device-history-sync";

/// The bytes the source device signs with its device key, and the joiner
/// verifies against the source leaf's credential, to bind a `SealedBundle` to
/// exactly this request and recipient key (The joiner merges history by order
/// and de-duplicates / design B1). Ordering and lengths are fixed so both sides
/// build the same transcript: `kem_output | ciphertext | request_id |
/// recipient_hpke_key | group_id`, each preceded by its u32 length so no two
/// different field splits collide.
#[must_use]
pub fn sealed_bundle_transcript(
    kem_output: &[u8],
    ciphertext: &[u8],
    request_id: &[u8],
    recipient_hpke_key: &[u8],
    group_id: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        20 + kem_output.len()
            + ciphertext.len()
            + request_id.len()
            + recipient_hpke_key.len()
            + group_id.len(),
    );
    for field in [
        kem_output,
        ciphertext,
        request_id,
        recipient_hpke_key,
        group_id,
    ] {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

/// Where a joiner files one backfilled message (design B9: channel posts
/// travel in the channels group's backfill).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTarget {
    /// The group's own chat.
    Group,
    /// The channel with this id, inside the channels group.
    Channel([u8; crate::channels::CHANNEL_ID_LEN]),
}

/// Where a backfilled message with `HistoryMessage.channel_id` = `channel_id`
/// goes, for a bundle of the channels group when `channels_group` is set. An
/// empty id is the group's own chat (an older source sends none); a 16-byte id
/// in the channels group is that channel. Anything else (a malformed id, or a
/// channel id outside the channels group) is `None` and the message is skipped.
#[must_use]
pub fn history_target(channel_id: &[u8], channels_group: bool) -> Option<HistoryTarget> {
    if channel_id.is_empty() {
        return Some(HistoryTarget::Group);
    }
    if !channels_group {
        return None;
    }
    <[u8; crate::channels::CHANNEL_ID_LEN]>::try_from(channel_id)
        .ok()
        .map(HistoryTarget::Channel)
}
