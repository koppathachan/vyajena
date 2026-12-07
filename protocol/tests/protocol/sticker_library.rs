use std::hint::black_box;

use protocol::blob_store::MAX_IMAGE_BYTES;
use protocol::sticker_library::{MAX_SAVED_STICKERS, MAX_STICKER_LIBRARY_BYTES, library_has_room};

// spec: sticker-library/saved-sticker-library
#[test]
fn the_library_cap_is_a_positive_count_and_byte_bound() {
    // `black_box` keeps these runtime checks (the caps and `library_has_room`
    // are consts, which clippy would otherwise fold and flag).
    assert!(black_box(MAX_SAVED_STICKERS) > 0);
    // The byte cap holds at least a few max-size stickers, so the count is not
    // made unreachable by the byte bound.
    assert!(black_box(MAX_STICKER_LIBRARY_BYTES) >= (MAX_IMAGE_BYTES as u64) * 4);
}

// spec: sticker-library/saved-sticker-library
#[test]
fn a_save_fits_below_both_caps_and_is_refused_at_either() {
    // Room when below both caps.
    assert!(library_has_room(
        black_box(0),
        black_box(0),
        black_box(1_000)
    ));
    assert!(library_has_room(
        black_box(MAX_SAVED_STICKERS - 1),
        black_box(0),
        black_box(1_000)
    ));
    // No room at the count cap.
    assert!(!library_has_room(
        black_box(MAX_SAVED_STICKERS),
        black_box(0),
        black_box(1)
    ));
    // No room when the new sticker would exceed the byte cap.
    assert!(!library_has_room(
        black_box(1),
        black_box(MAX_STICKER_LIBRARY_BYTES),
        black_box(1)
    ));
    // A save exactly filling the byte cap still fits.
    assert!(library_has_room(
        black_box(1),
        black_box(MAX_STICKER_LIBRARY_BYTES - 10),
        black_box(10)
    ));
}
