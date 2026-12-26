# Design

## Measured first

A throwaway program used the core's encoders on a Mac. Three clips, 3 s at 12 frames a
second with round corners: a filmed sea view, and a very hard one, a zebra panned by a
shaking hand with noise on every pixel. A clip of still screens was under 10 KB at any size.

| Side | Sea, quality 55 | Zebra, quality 55 | Zebra, quality 25 | On a 3x phone |
|---|---|---|---|---|
| 320 px | 200 KB | 455 KB | 309 KB | 107 points |
| **384 px** | 282 KB | 574 KB | 387 KB | 128 points |
| 512 px | 568 KB | 1094 KB | 638 KB | 171 points |

Three seconds of sound as Opus, as voice messages are encoded: **9 KB**.

Photo stickers at quality 80 and 512 px: five cut-out animals gave 13 to 66 KB. A round cut
from a wallpaper gave 17 KB at 512 px, 37 KB at 1024 px and 54 KB at 2048 px.

A 384 px sticker with 9 KB of sound in an extra block of the WebP was read by the core,
`webpmux`, Apple's ImageIO and Flutter's decoder, all 36 frames, as if the block were not
there.

## Decisions

### D1. Sound: an extra block inside the animated WebP

A WebP is a RIFF file, and its specification lets a file carry blocks a reader does not
know, which readers skip.

| | **WebP with a sound block** | MP4 in `Video` | WebP silent, MP4 with sound | Second blob beside `Image` |
|---|---|---|---|---|
| proto | none | a sticker flag | a sticker flag | new fields |
| server | none | none | none | none |
| Older versions | play it, no sound | video with a play button | two behaviours | play it, no sound |
| Round corners | yes | no (H.264 has no transparency) | only when silent | yes |
| Library, save, forward | same bytes, sound included | a second path | both paths | must move two files |

HEVC with transparency exists on iOS only. The first option wins on every row. Its cost:
the app must keep sound and picture together itself (D3), and a program that rewrites the
WebP loses the sound.

The blocks are `vySN` (OGG/Opus, mono) and `vyTX` (the text, D2), written after the
picture data by the core and read by the core only. A sender controls these bytes, so a
receiver ignores a block that is not Opus as `is_ogg_opus` checks it, that lasts over 3 s
or that is over 32 KB. The sticker then simply has no sound; it is never refused.

### D2. Text: the app draws a layer, the core blends it

The app lays out the text with Flutter, which shapes Malayalam and emoji, and hands the core
a transparent RGBA layer. The core blends it over the cutout or over every frame, then trims,
rounds, scales and encodes. So the core still owns every pixel transform. Doing the layout in
the core would need a text shaper and fonts there.

- **Place**: one text, at the bottom at first, dragged anywhere on a square around the
  picture. It cannot leave the square.
- **Size**: 16, 24 or 40 points as drawn at 180. The smallest is as large as chat text.
- **Colour**: white at first; yellow, red, green, blue or black. Always outlined, dark
  around light colours and white around dark ones.
- **Long text**: at most 60 characters, and no more than fits in three lines at the small
  size (Malayalam letters are wider). A size that does not fit, or that would break
  a word, is not offered, so text is never cut off.
- **Font**: the app's Baloo Chettan 2, in every theme. It has Latin and Malayalam; the pixel
  font has no Malayalam.
- **Batch**: on the screen for several photos, a small button on each result opens the same
  editor. A tap on the result keeps ticking it.
- **Blurred preview**: made from the picture without its text. Text over the corners would
  hide that they are transparent, and that is how the app knows a sticker (D6).
- **"Add a photo" on "Your stickers"** saves at once, without a text step.

Drawn text cannot be read aloud, searched or copied, and mentions nobody. To keep reading
aloud, the text also travels in the `vyTX` block, inside the encrypted picture: the app says
"Sticker: Good night". At most 240 bytes; a longer block or one that is not UTF-8 is ignored. Search, copy and
mentions are lost. Older versions say "Picture".

### D3. Playing with sound

- Always muted when it comes on screen. A tap restarts the loop at its first frame with
  sound, plays through once and is muted again; a second tap stops the sound at once.
- One at a time, in the same place as voice messages (`VoicePlayback`): starting one stops
  the other. Leaving the chat, scrolling it away, the app going to the background, a
  recording or a video also stop it.
- **Music and the silent switch**: the sound mixes with music instead of pausing it, and the
  iPhone's silent switch silences it, as for the app's own sounds. A video still plays
  through the switch, since opening one is a stronger wish than tapping a sticker.
- Reduced motion: the picture stands still; a tap plays the sound.
- The app draws a playing sticker's frames itself, because Flutter's `Image` cannot be
  started over. Muted ones stay a plain `Image`.
- The player needs a file. The core writes the sound to the media cache, as it does for a
  voice message, and it leaves with the picture.
- A receiver counts the audio in the packets, because the positions in the file can claim
  less than it plays.
- The tap still opens nothing full screen. Double tap to react keeps working, so the sound
  starts after the short double-tap wait.

### D4. Making it with sound

The switch is off at first, so nobody sends a voice by mistake. It is hidden when the clip
has no sound, so the phone reads the sound together with the frames and the app drops it
unless the switch is on. Turning it on plays the result once; a tap plays it again. Phones
read the 3 seconds as 16-bit WAV (AVFoundation, `MediaCodec`), and the
core encodes them as a voice message. Sound counts inside the 512 KB: the core encodes it
first and fits the picture into what is left.

### D5. Sizes, in `protocol/`

- Photo stickers: **512 px, 512 KB**. Applied to cutouts, imports, and a sticker saved from
  a message. The measured files are far below the cap; the pixel limit does the work.
- Video stickers: **384 px**, then 320, then 256 when a clip does not fit. 512 px would put
  ordinary clips at the lowest quality or over the cap.
- Photos keep 2048 px and 2 MB. The receiving limit stays 2 MB for all, since older versions
  send that.
- **Already saved or received**: left alone and sent as they are. Encoding again costs
  quality once more, and the bytes are how the library finds duplicates.
- **Saved from a message**: a still one over the limits is made smaller, with its
  transparency. That costs a little sharpness, not visible at 180 points. An animated one is
  copied as it is, because the core has no step that takes one apart.
- **Resend** uses the kept bytes, as today.

### D6. What counts as a sticker

The wire does not say. The app keeps its rule, transparent and no caption, and draws those at
most 180 points on the longest side, never enlarged past the file's pixels for video.

- **Imported pictures without transparency** (a photo from the gallery) look like photos
  today. The core rounds their corners at import, as for video, so they count as stickers.
- **A sticker sent as a reply**: this app never sends one. One from another version keeps its
  bubble and is drawn at 180.
- **Other transparent pictures** without a caption already look like stickers and get
  smaller too. A tap still opens them full screen.
- With a caption it is a photo, in the photo box.

## Owner's answers

Approved on 2026-12-26 as written, with text on video stickers too and 384 px for them.
