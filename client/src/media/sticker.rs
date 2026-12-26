//! What photo and video stickers share: the text drawn over them, round corners,
//! their size limits, and the blocks of the WebP file that carry the text beside the
//! picture (photo-sticker: Sticker limits; Text drawn into a sticker).

use image::imageops::overlay;
use image::{DynamicImage, ImageFormat, RgbaImage};
use protocol::photo_sticker::{
    MAX_BYTES, MAX_EDGE, MAX_TEXT_BYTES, TEXT_BLOCK, rgba_buffer_len, valid_text,
};
use protocol::video_sticker::{MAX_DURATION_MS, MAX_SOUND_BYTES, SOUND_BLOCK};

use super::audio;
use super::encode::{EncodedImage, ImageError, encode_within, scale_to, thumbhash_is_transparent};

/// The radius of the round corners of a square, as a part of its side. Below 0.22 the
/// ThumbHash reads as opaque and the sticker would be drawn as a photo.
pub(super) const CORNER: f32 = 0.25;

/// The radii tried on a picture that is not square, whose corners vanish from the
/// ThumbHash sooner.
const CORNERS: [f32; 3] = [CORNER, 0.35, 0.5];

/// Text the app laid out as a picture, to draw over a sticker. It covers the square
/// that holds the whole picture, with the picture in the middle.
#[derive(Clone, PartialEq, Eq)]
pub struct TextLayer {
    /// The side of the square, in pixels: that of the frames of a video sticker, at
    /// most [`MAX_EDGE`] for a cutout.
    pub edge: u32,
    /// Straight-alpha RGBA, transparent where there is no text.
    pub pixels: Vec<u8>,
    /// The text itself, for reading aloud.
    pub words: String,
}

impl std::fmt::Debug for TextLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextLayer")
            .field("edge", &self.edge)
            .field("bytes", &self.pixels.len())
            .finish_non_exhaustive()
    }
}

impl TextLayer {
    /// The layer as a picture of `edge` pixels on a side, if it is that large and
    /// within the limits.
    pub(super) fn square(&self, edge: u32) -> Result<RgbaImage, ImageError> {
        if self.edge != edge
            || edge == 0
            || self.pixels.len() != rgba_buffer_len(edge, edge)
            || !valid_text(&self.words)
        {
            return Err(ImageError::BadText);
        }
        RgbaImage::from_raw(edge, edge, self.pixels.clone()).ok_or(ImageError::BadText)
    }

    /// `cutout` scaled into the middle of the layer's square, without the text and
    /// with it.
    pub(super) fn over_cutout(
        &self,
        cutout: DynamicImage,
    ) -> Result<(RgbaImage, RgbaImage), ImageError> {
        if self.edge > MAX_EDGE {
            return Err(ImageError::BadText);
        }
        let layer = self.square(self.edge)?;
        let cutout = cutout
            .resize(self.edge, self.edge, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let mut square = RgbaImage::new(self.edge, self.edge);
        let middle = |side: u32| i64::from((self.edge - side) / 2);
        let (x, y) = (middle(cutout.width()), middle(cutout.height()));
        image::imageops::replace(&mut square, &cutout, x, y);
        let mut drawn = square.clone();
        overlay(&mut drawn, &layer, 0, 0);
        Ok((square, drawn))
    }

    /// `sticker` with the words in its file. They take at most [`TEXT_ROOM`].
    pub(super) fn label(&self, mut sticker: EncodedImage) -> EncodedImage {
        append_block(&mut sticker, TEXT_BLOCK, self.words.as_bytes());
        sticker
    }
}

/// The text drawn into the sticker `webp`, if its file carries one within the limits.
pub fn text_of(webp: &[u8]) -> Option<String> {
    let text = block(webp, TEXT_BLOCK).filter(|text| text.len() <= MAX_TEXT_BYTES)?;
    let text = std::str::from_utf8(text).ok()?;
    valid_text(text).then(|| text.to_owned())
}

/// The sound of the video sticker `webp` as OGG/Opus, if its file carries one within
/// the limits (video-sticker: Sound in a video sticker).
pub fn sound_of(webp: &[u8]) -> Option<&[u8]> {
    let sound = block(webp, SOUND_BLOCK)?;
    let fits = sound.len() <= MAX_SOUND_BYTES
        && audio::ogg_opus_ms(sound).is_some_and(|ms| (1..=MAX_DURATION_MS).contains(&ms));
    (is_animated(webp) && fits).then_some(sound)
}

/// Encodes the `wav` of a clip for a video sticker.
pub(super) fn encode_sound(wav: &[u8]) -> Result<Vec<u8>, ImageError> {
    let sound = audio::encode_part(wav).map_err(|_| ImageError::BadSound)?;
    if sound.duration_ms > MAX_DURATION_MS || sound.ogg.len() > MAX_SOUND_BYTES {
        return Err(ImageError::BadSound);
    }
    Ok(sound.ogg)
}

/// `sticker` with `sound` in its file, which adds at most [`sound_room`].
pub(super) fn add_sound(sticker: &mut EncodedImage, sound: &[u8]) {
    append_block(sticker, SOUND_BLOCK, sound);
}

/// The bytes `sound` adds to a file.
pub(super) fn sound_room(sound: &[u8]) -> usize {
    EXTENDED_HEADER + BLOCK_HEADER + sound.len() + sound.len() % 2
}

/// Encodes an imported picture as a sticker (photo-sticker: Sticker limits): small, and
/// with round corners when it has no transparency, so every client draws it as one.
pub fn encode_import(picked: &[u8]) -> Result<EncodedImage, ImageError> {
    sticker_of(super::encode::decode(picked)?)
}

/// The sticker to keep of a `picture` from a chat: the same bytes when they are within
/// the limits or animated, else a smaller copy with its text.
pub fn within_limits(picture: EncodedImage) -> Result<EncodedImage, ImageError> {
    let small = picture.webp.len() <= MAX_BYTES && picture.width.max(picture.height) <= MAX_EDGE;
    if is_animated(&picture.webp) || (small && thumbhash_is_transparent(&picture.thumbhash)) {
        return Ok(picture);
    }
    let image = image::load_from_memory_with_format(&picture.webp, ImageFormat::WebP)
        .map_err(|_| ImageError::Unsupported)?;
    let mut sticker = sticker_of(image)?;
    if let Some(text) = text_of(&picture.webp) {
        append_block(&mut sticker, TEXT_BLOCK, text.as_bytes());
    }
    Ok(sticker)
}

fn sticker_of(image: DynamicImage) -> Result<EncodedImage, ImageError> {
    let image = scale_to(&image, MAX_EDGE);
    let room = MAX_BYTES - TEXT_ROOM;
    let mut sticker = encode_within(image.clone(), room)?;
    for corner in CORNERS {
        if thumbhash_is_transparent(&sticker.thumbhash) {
            break;
        }
        let mut rounded = image.to_rgba8();
        round_corners(&mut rounded, corner);
        sticker = encode_within(DynamicImage::ImageRgba8(rounded), room)?;
    }
    Ok(sticker)
}

/// The length of a block's name and size.
const BLOCK_HEADER: usize = 8;

/// The length of the extended header with its data.
const EXTENDED_HEADER: usize = BLOCK_HEADER + 10;

/// The most bytes the text adds to a file.
pub(super) const TEXT_ROOM: usize = EXTENDED_HEADER + BLOCK_HEADER + MAX_TEXT_BYTES;

/// Where the first block of a WebP starts, after `RIFF`, the size and `WEBP`.
const FIRST_BLOCK: usize = 12;

/// The flag of an animation in the extended header.
const ANIMATION_FLAG: u8 = 0x02;

/// Whether `webp` has the extended header, which allows blocks beside the picture.
fn is_extended(webp: &[u8]) -> bool {
    webp.starts_with(b"RIFF") && webp.get(8..16) == Some(b"WEBPVP8X")
}

fn is_animated(webp: &[u8]) -> bool {
    is_extended(webp)
        && webp
            .get(FIRST_BLOCK + BLOCK_HEADER)
            .is_some_and(|flags| flags & ANIMATION_FLAG != 0)
}

/// Adds a block at the end of the file of `sticker`. A lossy picture without
/// transparency comes without the extended header and gets one first.
fn append_block(sticker: &mut EncodedImage, name: [u8; 4], data: &[u8]) {
    let Ok(len) = u32::try_from(data.len()) else {
        return;
    };
    let webp = &mut sticker.webp;
    if !is_extended(webp) {
        let [w0, w1, w2, _] = sticker.width.saturating_sub(1).to_le_bytes();
        let [h0, h1, h2, _] = sticker.height.saturating_sub(1).to_le_bytes();
        let mut header = *b"VP8X\x0a\0\0\0\0\0\0\0\0\0\0\0\0\0";
        header[12..].copy_from_slice(&[w0, w1, w2, h0, h1, h2]);
        webp.splice(FIRST_BLOCK..FIRST_BLOCK, header);
    }
    webp.extend(name);
    webp.extend(len.to_le_bytes());
    webp.extend(data);
    if data.len() % 2 == 1 {
        webp.push(0);
    }
    if let Ok(size) = u32::try_from(webp.len() - BLOCK_HEADER) {
        webp[4..8].copy_from_slice(&size.to_le_bytes());
    }
}

/// The data of the first block called `name` in `webp`, which anyone may have written.
fn block(webp: &[u8], name: [u8; 4]) -> Option<&[u8]> {
    if !is_extended(webp) {
        return None;
    }
    let mut rest = webp.get(FIRST_BLOCK..)?;
    loop {
        let (header, body) = rest.split_at_checked(BLOCK_HEADER)?;
        let len = u32::from_le_bytes(header.get(4..8)?.try_into().ok()?) as usize;
        let data = body.get(..len)?;
        if header.starts_with(&name) {
            return Some(data);
        }
        rest = body.get(len.checked_add(len % 2)?..)?;
    }
}

/// Makes the corners of `image` transparent, with a soft edge. The radius is
/// `corner` of the shorter side.
pub(super) fn round_corners(image: &mut RgbaImage, corner: f32) {
    let (width, height) = image.dimensions();
    let radius = width.min(height) as f32 * corner;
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
