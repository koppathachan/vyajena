//! client-runtime: Video sticker encode. The frames of a clip become one animated
//! WebP with transparent rounded corners, which is sent and saved as any other
//! sticker (video-sticker: Video sticker is an animated image).

use image::imageops::{FilterType, resize};
use image::{DynamicImage, RgbaImage};
use protocol::photo_sticker::rgba_buffer_len;
use protocol::video_sticker::{FRAMES_PER_SECOND, MAX_BYTES, MAX_EDGE, MAX_FRAMES, SMALL_EDGE};

use super::encode::{EncodedImage, ImageError, thumbhash_of};

/// The quality steps tried at each size until the sticker fits [`MAX_BYTES`].
const QUALITIES: [f32; 3] = [55.0, 40.0, 25.0];

/// The radius of the rounded corners, as a part of the side. Below 0.22 the
/// ThumbHash reads as opaque and the sticker would be drawn as a photo.
const CORNER: f32 = 0.25;

/// The frames of a clip as the phone's media framework reads them (video-sticker:
/// Frames are read on the device): square, upright, R, G, B, A, back to back, at
/// [`FRAMES_PER_SECOND`].
#[derive(Clone, PartialEq, Eq)]
pub struct RgbaFrames {
    /// The side of every frame, in pixels.
    pub edge: u32,
    /// The pixels of all frames.
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for RgbaFrames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RgbaFrames")
            .field("edge", &self.edge)
            .field("bytes", &self.pixels.len())
            .finish()
    }
}

/// Encodes `frames` as a video sticker within the limits of
/// [`protocol::video_sticker`].
pub fn encode_frames(frames: &RgbaFrames) -> Result<EncodedImage, ImageError> {
    let edge = frames.edge;
    if edge == 0 || edge > MAX_EDGE {
        return Err(ImageError::BadFrames);
    }
    let frame_len = rgba_buffer_len(edge, edge);
    let count = frames.pixels.len() / frame_len;
    if count == 0 || count > MAX_FRAMES || !frames.pixels.len().is_multiple_of(frame_len) {
        return Err(ImageError::BadFrames);
    }
    let mut images = frames
        .pixels
        .chunks_exact(frame_len)
        .map(|pixels| RgbaImage::from_raw(edge, edge, pixels.to_vec()))
        .collect::<Option<Vec<_>>>()
        .ok_or(ImageError::BadFrames)?;
    if let Some(sticker) = fit(&images)? {
        return Ok(sticker);
    }
    if edge > SMALL_EDGE {
        for image in &mut images {
            *image = resize(image, SMALL_EDGE, SMALL_EDGE, FilterType::Triangle);
        }
        if let Some(sticker) = fit(&images)? {
            return Ok(sticker);
        }
    }
    Err(ImageError::TooLarge)
}

/// The best quality of `images` that fits [`MAX_BYTES`], if any does.
fn fit(images: &[RgbaImage]) -> Result<Option<EncodedImage>, ImageError> {
    let mut images = images.to_vec();
    for image in &mut images {
        round_corners(image);
    }
    let first = images.first().ok_or(ImageError::BadFrames)?;
    let (width, height) = first.dimensions();
    for quality in QUALITIES {
        let webp = animated_webp(&images, width, height, quality)?;
        if webp.len() <= MAX_BYTES {
            return Ok(Some(EncodedImage {
                webp,
                width,
                height,
                thumbhash: thumbhash_of(&DynamicImage::ImageRgba8(first.clone())),
            }));
        }
    }
    Ok(None)
}

/// One WebP of all `images` that loops without end.
fn animated_webp(
    images: &[RgbaImage],
    width: u32,
    height: u32,
    quality: f32,
) -> Result<Vec<u8>, ImageError> {
    let mut config = webp::WebPConfig::new().map_err(|()| ImageError::BadFrames)?;
    config.quality = quality;
    let mut encoder = webp::AnimEncoder::new(width, height, &config);
    encoder.set_loop_count(0);
    for (at_ms, image) in (0u32..).map(|i| i * 1_000 / FRAMES_PER_SECOND).zip(images) {
        let at_ms = i32::try_from(at_ms).map_err(|_| ImageError::BadFrames)?;
        encoder.add_frame(webp::AnimFrame::from_rgba(
            image.as_raw(),
            width,
            height,
            at_ms,
        ));
    }
    let webp = encoder.try_encode().map_err(|_| ImageError::BadFrames)?;
    Ok(webp.to_vec())
}

/// Makes the corners of `image` transparent, with a soft edge.
fn round_corners(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    let radius = width.min(height) as f32 * CORNER;
    let outside = |at: u32, side: u32| {
        let at = at as f32 + 0.5;
        (radius - at).max(at - (side as f32 - radius)).max(0.0)
    };
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let distance = outside(x, width).hypot(outside(y, height));
        let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
        if coverage == 0.0 {
            pixel.0 = [0; 4];
        } else {
            pixel.0[3] = (255.0 * coverage).round() as u8;
        }
    }
}
