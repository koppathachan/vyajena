//! message-padding: the size buckets of application ciphertext and of blobs,
//! the capability marker that gates blob padding, and the receiver's checks on
//! a padded blob. Pure rules; the core applies them.

use crate::blob_store::{BLOB_NONCE_LEN, BLOB_TAG_LEN};
use crate::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;

/// The top application bucket: just under the ciphertext cap, leaving 512 bytes
/// for the MLS header around the encrypted content (Padded sizes stay within
/// the server's limits).
pub const APPLICATION_TOP_BUCKET: usize = MAX_APPLICATION_CIPHERTEXT_BYTES - 512;

/// The sizes of the encrypted content (`PrivateMessage.ciphertext`, AEAD tag
/// included) of every padded application message, smallest first
/// (Application messages are padded to buckets).
pub const APPLICATION_BUCKETS: [usize; 9] = [
    256,
    512,
    1024,
    2048,
    4096,
    8192,
    16_384,
    32_768,
    APPLICATION_TOP_BUCKET,
];

/// The MLS signature inside the encrypted content: its length prefix (two
/// bytes, as 64 is above the one-byte varint range) and an Ed25519 signature.
pub const APPLICATION_SIGNATURE_BYTES: usize = 2 + 64;

/// The AEAD tag of the encrypted content.
pub const APPLICATION_TAG_BYTES: usize = 16;

/// The length of the MLS variable-length prefix of a `len`-byte vector
/// (RFC 9420 section 2.1.2).
pub fn varint_len(len: usize) -> usize {
    match len {
        0..=63 => 1,
        64..=16_383 => 2,
        _ => 4,
    }
}

/// The encrypted content an unpadded application message of `content_len`
/// bytes needs: the length prefix, the content, the signature and the tag.
pub fn application_need(content_len: usize) -> usize {
    varint_len(content_len) + content_len + APPLICATION_SIGNATURE_BYTES + APPLICATION_TAG_BYTES
}

/// The smallest bucket that holds an encoded `Content` of `content_len` bytes,
/// or `None` when no bucket does (the message is too large to send).
pub fn application_bucket(content_len: usize) -> Option<usize> {
    let need = application_need(content_len);
    APPLICATION_BUCKETS
        .iter()
        .copied()
        .find(|bucket| *bucket >= need)
}

/// The smallest padded blob: 64 KiB (Blobs are padded to size buckets).
pub const MIN_BLOB_BUCKET: u64 = 64 * 1024;

/// The bytes a blob adds to its plaintext: the nonce and the tag.
pub const BLOB_OVERHEAD: u64 = (BLOB_NONCE_LEN + BLOB_TAG_LEN) as u64;

/// The padded size of a blob of `blob_len` bytes (media plus
/// [`BLOB_OVERHEAD`]) under `cap`: the smallest `2^k · {1, 1.25, 1.5, 1.75}`
/// with `k ≥ 16` that holds it, or `cap` itself when that bucket is above it.
/// `None` when `blob_len` is above `cap`.
pub fn blob_bucket(blob_len: u64, cap: u64) -> Option<u64> {
    if blob_len > cap {
        return None;
    }
    let mut power = MIN_BLOB_BUCKET;
    loop {
        for quarters in 4..8 {
            let bucket = power / 4 * quarters;
            if bucket >= blob_len {
                return Some(bucket.min(cap));
            }
        }
        match power.checked_mul(2) {
            Some(next) => power = next,
            None => return Some(cap),
        }
    }
}

/// The capability marker of a padding-capable core (Blob padding waits for
/// every member's app). Listed in the capabilities of every KeyPackage and leaf;
/// it carries no data and never appears in a group context. A sender pads a
/// blob only when every leaf of the group lists it.
pub const PADDING_EXTENSION_TYPE: u16 = 0xF0A7;

/// Whether a body's `media_size` fits its `blob_size` (Padded blobs are
/// stripped and checked): 0 (unpadded), or at most the blob minus its nonce
/// and tag.
pub fn media_size_valid(media_size: u64, blob_size: u64) -> bool {
    media_size == 0 || media_size <= blob_size.saturating_sub(BLOB_OVERHEAD)
}

/// Why a padded blob's plaintext was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StripError {
    /// `media_size` is longer than the plaintext.
    #[error("the media is longer than the blob")]
    TooShort,
    /// A padding byte is not zero.
    #[error("the blob's padding is not zero")]
    NonZero,
}

/// The media inside a decrypted blob (Padded blobs are stripped and checked):
/// the whole plaintext when `media_size` is 0, else its first `media_size`
/// bytes, provided every byte after them is zero.
pub fn strip(plaintext: &[u8], media_size: u64) -> Result<&[u8], StripError> {
    if media_size == 0 {
        return Ok(plaintext);
    }
    let len = usize::try_from(media_size).map_err(|_| StripError::TooShort)?;
    let (media, padding) = plaintext
        .split_at_checked(len)
        .ok_or(StripError::TooShort)?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(StripError::NonZero);
    }
    Ok(media)
}
