use protocol::blob_store::MAX_BLOB_BYTES;
use protocol::message_padding::{
    APPLICATION_BUCKETS, APPLICATION_TOP_BUCKET, BLOB_OVERHEAD, MIN_BLOB_BUCKET,
    PADDING_EXTENSION_TYPE, StripError, application_bucket, application_need, blob_bucket,
    media_size_valid, strip,
};
use protocol::video::{DEFAULT_MAX_VIDEO_BYTES, MAX_VIDEO_BYTES};
use protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;

/// The core's `MAX_CONTENT_BYTES` (message-padding D9).
const MAX_CONTENT_BYTES: usize = MAX_APPLICATION_CIPHERTEXT_BYTES - 1024;

/// The MLS bytes around the encrypted content of an application message, at
/// most: version and wire format (4), group id (1 + 16), epoch (8), content
/// type (1), empty AAD (1), encrypted sender data (1 + 12 + 16) and the
/// content's 4-byte length prefix.
const LARGEST_MLS_HEADER: usize = 4 + 17 + 8 + 1 + 1 + 29 + 4;

// spec: message-padding/padded-sizes-stay-within-the-server-s-limits
#[test]
fn every_content_fits_a_bucket_under_the_cap() {
    assert_eq!(APPLICATION_TOP_BUCKET, 65_024);
    const { assert!(APPLICATION_TOP_BUCKET + LARGEST_MLS_HEADER <= MAX_APPLICATION_CIPHERTEXT_BYTES) };
    for len in 0..=MAX_CONTENT_BYTES {
        let bucket = application_bucket(len).expect("a bucket");
        assert!(bucket >= application_need(len), "{len}");
    }
    assert_eq!(
        application_bucket(MAX_CONTENT_BYTES),
        Some(APPLICATION_TOP_BUCKET)
    );
    assert_eq!(application_bucket(APPLICATION_TOP_BUCKET), None);
}

// spec: message-padding/padded-sizes-stay-within-the-server-s-limits
#[test]
fn blob_buckets_never_pass_their_cap() {
    let caps = [
        MAX_BLOB_BYTES as u64,
        DEFAULT_MAX_VIDEO_BYTES as u64,
        MAX_VIDEO_BYTES as u64,
    ];
    for cap in caps {
        let mut len = BLOB_OVERHEAD;
        while len <= cap {
            let bucket = blob_bucket(len, cap).expect("a bucket");
            assert!(bucket >= len && bucket <= cap, "{len} under {cap}");
            len += 4093;
        }
        assert_eq!(blob_bucket(cap, cap), Some(cap));
        assert_eq!(blob_bucket(cap + 1, cap), None);
    }
    // A 1.9 MB picture pads to 2 MiB; one within 40 bytes of 2 MiB pads to
    // the cap exactly.
    let image_cap = MAX_BLOB_BYTES as u64;
    assert_eq!(
        blob_bucket(1_900_000 + BLOB_OVERHEAD, image_cap),
        Some(2 * 1024 * 1024)
    );
    assert_eq!(
        blob_bucket(2 * 1024 * 1024 - 20 + BLOB_OVERHEAD, image_cap),
        Some(image_cap)
    );
}

// spec: message-padding/application-messages-are-padded-to-buckets
#[test]
fn application_buckets_double_from_256() {
    assert_eq!(
        APPLICATION_BUCKETS,
        [256, 512, 1024, 2048, 4096, 8192, 16_384, 32_768, 65_024]
    );
    // need = prefix + content + signature (2 + 64) + tag (16).
    assert_eq!(application_need(10), 1 + 10 + 82);
    assert_eq!(application_need(100), 2 + 100 + 82);
    assert_eq!(application_bucket(0), Some(256));
    assert_eq!(application_bucket(172), Some(256));
    assert_eq!(application_bucket(173), Some(512));
    assert_eq!(application_bucket(1065), Some(2048));
}

// spec: message-padding/blobs-are-padded-to-size-buckets
#[test]
fn blob_buckets_are_quarter_steps_from_64_kib() {
    const KIB: u64 = 1024;
    let cap = MAX_VIDEO_BYTES as u64;
    assert_eq!(MIN_BLOB_BUCKET, 64 * KIB);
    let sequence: Vec<u64> = [64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512]
        .iter()
        .map(|k| k * KIB)
        .collect();
    for pair in sequence.windows(2) {
        let [low, high] = [pair[0], pair[1]];
        assert_eq!(blob_bucket(low, cap), Some(low));
        assert_eq!(blob_bucket(low + 1, cap), Some(high));
    }
    // Small media all land in the smallest bucket.
    assert_eq!(blob_bucket(BLOB_OVERHEAD, cap), Some(64 * KIB));
    assert_eq!(blob_bucket(30_000 + BLOB_OVERHEAD, cap), Some(64 * KIB));
    // The design's examples.
    assert_eq!(blob_bucket(360_000 + BLOB_OVERHEAD, cap), Some(384 * KIB));
    assert_eq!(blob_bucket(300_000 + BLOB_OVERHEAD, cap), Some(320 * KIB));
    assert_eq!(
        blob_bucket(1_100_000 + BLOB_OVERHEAD, cap),
        Some(1280 * KIB)
    );
    // Clamped to a cap below the next bucket.
    assert_eq!(blob_bucket(100 * KIB, 90 * KIB), None);
    assert_eq!(blob_bucket(85 * KIB, 90 * KIB), Some(90 * KIB));
    assert_eq!(PADDING_EXTENSION_TYPE, 0xF0A7);
}

// spec: message-padding/padded-blobs-are-stripped-and-checked
#[test]
fn padded_blobs_are_stripped_and_checked() {
    let plain = [1u8, 2, 3, 0, 0, 0];
    assert_eq!(strip(&plain, 0), Ok(&plain[..]));
    assert_eq!(strip(&plain, 3), Ok(&plain[..3]));
    assert_eq!(strip(&plain, 6), Ok(&plain[..]));
    assert_eq!(strip(&plain, 2), Err(StripError::NonZero));
    assert_eq!(strip(&plain, 7), Err(StripError::TooShort));

    assert!(media_size_valid(0, 0));
    assert!(media_size_valid(100, 140));
    assert!(!media_size_valid(101, 140));
    assert!(!media_size_valid(1, 39));
}
