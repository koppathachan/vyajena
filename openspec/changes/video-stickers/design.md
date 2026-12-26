# Design

## Measured first

A throwaway program made 3-second clips by panning over a detailed photo with hand shake
and sensor noise, and encoded them with the `webp` 0.3 crate on a Mac:

| Size, rate, quality | Square | Round, transparent outside | Time |
|---|---|---|---|
| 320 px, 12 fps, 55 | 72 KB | 58 KB | under 0.5 s |
| 320 px, 15 fps, 55 | 91 KB | 72 KB | 0.6 s |
| 384 px, 15 fps, 55 | 115 KB | not run | 0.8 s |

Real clips of people moving will be larger; the cap in D3 holds whatever the clip is.

A throwaway widget test on `main` (app 1.17.0) drew one of those files with the same
widget and options the image bubble uses. It played (40 different frames), and with
reduce motion on it showed one still frame.

## Decisions

### D1. An animated WebP in the `Image` body, not a video

| | Animated WebP | MP4 in the `Video` body |
|---|---|---|
| proto / server | none | a flag, or a new body |
| Older versions | play it | show a video with a play button |
| Transparent corners | yes | no (H.264 has no alpha) |
| Many on screen | plain pictures | one hardware decoder each; phones have few |
| Library, save, forward | work as they are | need a second path |

MP4 would be smaller per second, which does not matter at 3 seconds.

### D2. The whole square, not a cutout

The clip is cropped to a centred square with rounded corners. The corners are
transparent, which is also how the app tells a sticker from a photo
(`thumbhash_is_transparent`), so it is drawn with no bubble and offers "Save to my
stickers", on older versions too. The radius is a quarter of the side: a ThumbHash is so
coarse that corners under about 0.22 vanish from it and the sticker would look like a photo.

Cutting the subject out of every frame would run the phone's segmentation 36 times. The
engines work on single photos, so edges would be likely to flicker between frames, and
Android's needs a downloaded module. It can be added later behind the same encoder, since
that accepts any transparency.

### D3. Limits, in `protocol/`

At most 3 000 ms, 12 frames a second (so 36 frames), 320 px, 512 KB. Encoding starts at
quality 55 and goes lower until it fits, then drops to 256 px; if it still does not fit it
is refused. The server's own limit stays `MAX_BLOB_BYTES`. At 512 KB the 64 MB library
still holds 128 of them.

These are sending limits. A receiver plays whatever animated image arrives within the
existing 2 MB image cap, as older versions do.

### D4. Native reads frames, the core encodes

`frames({path, startMs, durationMs})` returns upright, square 320 px RGBA frames, back to
back, about 15 MB at most. iOS uses `AVAssetImageGenerator`; Android decodes with
`MediaCodec` and reuses the surface code of `VideoNormalize.kt`. Nothing native encodes,
as for photo stickers. The picked file's private copy is deleted afterwards.

### D5. Playing

- Flutter's `Image` already stops for reduce motion, for a covered page, and when a row
  scrolls away. No player, audio session or decoder is involved, so there is no sound.
- Never larger than its own pixels and never full screen (owner, 2026-12-26). The bubble
  draws 320 px as 320 screen pixels, about 107 points on a 3x phone. The app knows a video
  sticker by the animation flag of the WebP, and before the download by its shape.
  Versions before this change stretch it to 260 points and open it like a picture.
- The tray and "Your stickers" hold the first frame by turning tickers off around it.
- Load, measured with 10 sent and 6 on screen, debug builds: on an Android 15 emulator an
  empty chat drew 52 frames in 5 s and the six stickers 83, with 5 ms or less of drawing a
  frame; an iOS simulator drew 148 at a median of 19 ms. The stickers did not slow either
  down, so all of them play. Battery on a real phone is not measured.

### D6. What stays a still picture

The blur before download, reply quotes and "Save to gallery" (change
`save-resend-media`), which saves the first frame as a PNG.
