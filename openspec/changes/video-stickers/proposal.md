# Video stickers

## Why

The owner asked for video stickers. Stickers today are still pictures cut out of a
photo. Moving ones were left out on purpose: `photo-sticker` lists "animated or
multi-subject stickers" as a non-goal, and nothing has been planned since.

## What changes

- **Make one**: Stickers → "From a video". Pick a clip, choose which 3 seconds,
  see it loop, then send it or add it to your stickers.
- **What it is**: a silent loop of at most 3 seconds, square with round corners, 320 px,
  12 frames a second, at most 512 KB.
- **In a chat** it plays by itself, silently, over and over while it is on screen, at its own pixels and never full screen. With
  the phone's reduce-motion setting on, it is a still picture.
- **In the sticker tray** and "Your stickers" it is a still picture, so a full tray does
  not move or use the battery.
- **Save, send again, forward, reorder and delete** work as for any sticker.

A video sticker is an animated WebP inside the `Image` message that stickers already
use. So:

| Part | Change |
|---|---|
| proto | none |
| server | none, and no deploy |
| core | one encoder: frames in, animated WebP out |
| iOS and Android | read frames from a clip (AVFoundation, MediaCodec) |
| app | the "From a video" screen |
| older app versions | already play it, since they draw the same picture |

## Not in this change

- Cutting the person or pet out of the moving picture (design D2).
- Sound, text, drawing or effects.
- GIF search, sticker packs, and turning a video already in a chat into a sticker.
- Making them on the Mac, which has no video picker. It shows and sends saved ones.

## Impact

- Specs: new `video-sticker`; additions to `client-runtime` and `app-ui`.
- Code: `protocol/`, `client/src/media/`, `bridge/`, `app/lib/chat/`, one native file each
  for iOS and Android.
- No new dependency: the `webp` crate the core already uses has the animation encoder.
