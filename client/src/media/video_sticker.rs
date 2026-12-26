//! client-runtime: Video sticker encode. The frames of a clip become one animated
//! WebP with transparent rounded corners, which is sent and saved as any other
//! sticker (video-sticker: Video sticker is an animated image).

use image::imageops::{FilterType, overlay, resize};
use image::{DynamicImage, RgbaImage};
use protocol::photo_sticker::rgba_buffer_len;
use protocol::video_sticker::{FRAMES_PER_SECOND, MAX_BYTES, MAX_EDGE, MAX_FRAMES, SMALLER_EDGES};

use super::encode::{EncodedImage, ImageError, thumbhash_of};
use super::sticker::{
    CORNER, TEXT_ROOM, TextLayer, add_sound, encode_sound, round_corners, sound_room,
};

/// The quality steps tried at each size until the sticker fits [`MAX_BYTES`].
const QUALITIES: [f32; 3] = [55.0, 40.0, 25.0];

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
/// [`protocol::video_sticker`]. `text` has the size of a frame, is drawn over every
/// one, and its words are kept in the file (photo-sticker: Text drawn into a
/// sticker). `sound` is the WAV of the same part of the clip and is kept in the file
/// too; the pictures get the room it leaves (video-sticker: Sound in a video sticker).
pub fn encode_frames(
    frames: &RgbaFrames,
    text: Option<&TextLayer>,
    sound: Option<&[u8]>,
) -> Result<EncodedImage, ImageError> {
    let edge = frames.edge;
    if edge == 0 || edge > MAX_EDGE {
        return Err(ImageError::BadFrames);
    }
    let frame_len = rgba_buffer_len(edge, edge);
    let count = frames.pixels.len() / frame_len;
    if count == 0 || count > MAX_FRAMES || !frames.pixels.len().is_multiple_of(frame_len) {
        return Err(ImageError::BadFrames);
    }
    let sound = sound.map(encode_sound).transpose()?;
    let cap = MAX_BYTES - text.map_or(0, |_| TEXT_ROOM) - sound.as_deref().map_or(0, sound_room);
    let layer = text.map(|text| text.square(edge)).transpose()?;
    let images = frames
        .pixels
        .chunks_exact(frame_len)
        .map(|pixels| RgbaImage::from_raw(edge, edge, pixels.to_vec()))
        .collect::<Option<Vec<_>>>()
        .ok_or(ImageError::BadFrames)?;
    for side in std::iter::once(edge).chain(SMALLER_EDGES.into_iter().filter(|side| *side < edge)) {
        let sized = |image: &RgbaImage| {
            if side == edge {
                image.clone()
            } else {
                resize(image, side, side, FilterType::Triangle)
            }
        };
        let mut drawn: Vec<_> = images.iter().map(sized).collect();
        for image in &mut drawn {
            round_corners(image, CORNER);
        }
        // The blur without the text: over a corner the text would make it opaque, and
        // the sticker would be drawn as a photo.
        let first = drawn.first().ok_or(ImageError::BadFrames)?;
        let thumbhash = thumbhash_of(&DynamicImage::ImageRgba8(first.clone()));
        if let Some(layer) = layer.as_ref().map(sized) {
            for image in &mut drawn {
                overlay(image, &layer, 0, 0);
            }
        }
        if let Some(webp) = fit(&drawn, side, cap)? {
            let mut sticker = EncodedImage {
                webp,
                width: side,
                height: side,
                thumbhash,
            };
            if let Some(text) = text {
                sticker = text.label(sticker);
            }
            if let Some(sound) = &sound {
                add_sound(&mut sticker, sound);
            }
            return Ok(sticker);
        }
    }
    Err(ImageError::TooLarge)
}

/// The best quality of `images` that fits `cap` bytes, if any does.
fn fit(images: &[RgbaImage], side: u32, cap: usize) -> Result<Option<Vec<u8>>, ImageError> {
    for quality in QUALITIES {
        let webp = animated_webp(images, side, side, quality)?;
        if webp.len() <= cap {
            return Ok(Some(webp));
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
