use protocol::blob_store::{MAX_IMAGE_BYTES, MAX_IMAGE_EDGE};
use protocol::photo_sticker::{RGBA_BYTES_PER_PIXEL, SegmentationSource, rgba_buffer_len};

// spec: photo-sticker/segmentation-seam
#[test]
fn the_rgba_contract_is_eight_bit_rgba_with_no_row_padding() {
    // Straight-alpha 8-bit RGBA: four bytes a pixel, R,G,B,A.
    assert_eq!(RGBA_BYTES_PER_PIXEL, 4);
    // Row stride is width*4 and there is no padding between rows.
    assert_eq!(rgba_buffer_len(10, 3), 10 * 3 * 4);
    assert_eq!(rgba_buffer_len(0, 0), 0);
    // A full-size cutout at the image edge is well within memory but far above
    // the encoded byte cap, which is why the core downscales and encodes.
    let full = rgba_buffer_len(MAX_IMAGE_EDGE, MAX_IMAGE_EDGE);
    assert!(full > MAX_IMAGE_BYTES);
}

// spec: photo-sticker/segmentation-seam
#[test]
fn the_mvp_registers_the_two_native_sources_and_reserves_the_rest() {
    assert!(SegmentationSource::IosVision.is_mvp());
    assert!(SegmentationSource::AndroidMlKit.is_mvp());
    assert!(!SegmentationSource::Server.is_mvp());
    assert!(!SegmentationSource::OnnxLocal.is_mvp());
}

// spec: photo-sticker/on-device-native-cutout
#[test]
fn every_mvp_source_runs_on_device() {
    // No MVP source uploads the photo or downloads a model; only the reserved
    // server path would leave the device.
    assert!(SegmentationSource::IosVision.is_on_device());
    assert!(SegmentationSource::AndroidMlKit.is_on_device());
    assert!(SegmentationSource::OnnxLocal.is_on_device());
    assert!(!SegmentationSource::Server.is_on_device());
}

// spec: photo-sticker/sticker-limits
#[test]
fn a_sticker_is_smaller_than_a_photo() {
    use protocol::blob_store::{MAX_IMAGE_BYTES, MAX_IMAGE_EDGE};
    use protocol::photo_sticker::{MAX_BYTES, MAX_EDGE};
    const { assert!(MAX_EDGE == 512 && MAX_EDGE < MAX_IMAGE_EDGE) };
    const { assert!(MAX_BYTES == 512 * 1024 && MAX_BYTES < MAX_IMAGE_BYTES) };
}

// spec: photo-sticker/text-drawn-into-a-sticker
#[test]
fn the_text_of_a_sticker_is_short_and_on_one_line() {
    use protocol::photo_sticker::{MAX_TEXT_BYTES, MAX_TEXT_CHARS, valid_text};
    let longest = "😀".repeat(MAX_TEXT_CHARS);
    assert_eq!(longest.len(), MAX_TEXT_BYTES);
    assert!(valid_text(&longest));
    assert!(valid_text("ശുഭരാത്രി"));
    for bad in ["", "  ", "two\nlines", &"a".repeat(MAX_TEXT_CHARS + 1)] {
        assert!(!valid_text(bad), "{bad:?}");
    }
}
