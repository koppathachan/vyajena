//! video-sticker: the sending limits of a video sticker (Video sticker limits).
//!
//! A video sticker is an ordinary `Image` whose WebP is animated, so there is no
//! new wire constant here and a receiver keeps to [`crate::blob_store`]'s
//! `MAX_IMAGE_BYTES`.

/// The longest part of a clip that becomes a sticker, in milliseconds.
pub const MAX_DURATION_MS: u32 = 3_000;

/// Frames a second.
pub const FRAMES_PER_SECOND: u32 = 12;

/// The most frames a video sticker has.
pub const MAX_FRAMES: usize = (MAX_DURATION_MS * FRAMES_PER_SECOND / 1_000) as usize;

/// The side of the square, in pixels.
pub const MAX_EDGE: u32 = 384;

/// The sides a clip that compresses badly is reduced to, one after the other.
pub const SMALLER_EDGES: [u32; 2] = [320, 256];

/// The most bytes of the encoded sticker.
pub const MAX_BYTES: usize = 512 * 1024;
