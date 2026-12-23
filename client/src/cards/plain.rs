//! polaroid-cards: Post a card in a channel. The plain picture of a card whose
//! author picked none and whose link gives none: a soft diagonal blend of two
//! colors, chosen by the card's text so that cards differ.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

use crate::media::encode::{EncodedImage, ImageError, encode};

/// The side of the plain picture, in pixels.
const EDGE: u32 = 512;

const BLENDS: [([u8; 3], [u8; 3]); 6] = [
    ([0xF6, 0xB8, 0x8C], [0xC9, 0x5D, 0x63]),
    ([0x9A, 0xD1, 0xD4], [0x3B, 0x6E, 0x8F]),
    ([0xF3, 0xD2, 0x7A], [0xC8, 0x7F, 0x3A]),
    ([0xC7, 0xB8, 0xEA], [0x6A, 0x55, 0x9B]),
    ([0xB9, 0xD8, 0xA0], [0x4F, 0x82, 0x5B]),
    ([0xF2, 0xB5, 0xC7], [0x9C, 0x4F, 0x78]),
];

/// The plain picture for a card whose text is `text`.
pub fn picture(text: &str) -> Result<EncodedImage, ImageError> {
    let sum = text.bytes().map(usize::from).sum::<usize>();
    let (from, to) = BLENDS
        .get(sum % BLENDS.len())
        .copied()
        .unwrap_or(([0xEE; 3], [0x99; 3]));
    let blend = |a: u8, b: u8, at: u32| {
        let span = 2 * (EDGE - 1);
        let mixed = (u32::from(a) * (span - at) + u32::from(b) * at) / span;
        u8::try_from(mixed).unwrap_or(u8::MAX)
    };
    let [r0, g0, b0] = from;
    let [r1, g1, b1] = to;
    let image = RgbImage::from_fn(EDGE, EDGE, |x, y| {
        let at = x + y;
        Rgb([blend(r0, r1, at), blend(g0, g1, at), blend(b0, b1, at)])
    });
    let mut png = Vec::new();
    DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|_| ImageError::Unsupported)?;
    encode(&png)
}
