//! video-sticker: Video sticker limits.

use protocol::blob_store::{MAX_IMAGE_BYTES, MAX_IMAGE_EDGE};
use protocol::sticker_library::{MAX_STICKER_LIBRARY_BYTES, library_has_room};
use protocol::video_sticker::{MAX_BYTES, MAX_EDGE, MAX_FRAMES, SMALLER_EDGES};

// spec: video-sticker/video-sticker-limits
#[test]
fn a_video_sticker_is_within_the_limits_of_any_image() {
    assert_eq!(MAX_FRAMES, 36);
    const { assert!(MAX_BYTES <= MAX_IMAGE_BYTES) };
    const { assert!(MAX_EDGE <= MAX_IMAGE_EDGE) };
    assert!(SMALLER_EDGES.iter().all(|edge| *edge < MAX_EDGE));
}

// spec: video-sticker/video-sticker-limits
#[test]
fn the_library_holds_over_a_hundred_of_the_largest() {
    let hundred = 100 * MAX_BYTES as u64;
    assert!(hundred < MAX_STICKER_LIBRARY_BYTES);
    assert!(library_has_room(100, hundred, MAX_BYTES as u64));
}
