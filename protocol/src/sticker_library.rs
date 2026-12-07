//! sticker-library: the bound on the device-local saved-sticker library (change
//! `sticker-library`).
//!
//! The library is device-local and never leaves the device (Saved sticker
//! library); a saved sticker is an ordinary transparent `Image`, so there is **no
//! new wire constant** here — a saved sticker's encoded bytes still obey
//! [`crate::blob_store`]'s `MAX_IMAGE_BYTES`. This module only fixes how large the
//! library itself may grow on the device, so it cannot fill the disk (owner,
//! 2026-12-07, decision OD4).

/// The most stickers the device-local library keeps (Saved sticker library;
/// owner 2026-12-07, OD4). A save past this is refused so the app can tell the
/// user the library is full.
pub const MAX_SAVED_STICKERS: usize = 200;

/// The most bytes of saved stickers the library holds in all (Saved sticker
/// library; owner 2026-12-07, OD4). Each sticker is an encoded WebP within
/// [`crate::blob_store::MAX_IMAGE_BYTES`]; this caps the whole library so it
/// cannot grow without bound on the device.
pub const MAX_STICKER_LIBRARY_BYTES: u64 = 64 * 1024 * 1024;

/// Whether one more sticker of `new_bytes` fits, given the library's current
/// sticker `count` and total stored `bytes` (Saved sticker library — the cap).
/// The core refuses a save that would exceed either the count or the byte cap.
pub const fn library_has_room(count: usize, bytes: u64, new_bytes: u64) -> bool {
    count < MAX_SAVED_STICKERS
        && bytes.saturating_add(new_bytes) <= MAX_STICKER_LIBRARY_BYTES
}
