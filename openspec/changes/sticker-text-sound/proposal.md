# Sticker text, sound and smaller sizes

## Why

The owner asked for four things on 2026-12-26:

1. Stickers have no caption, but can have text drawn into the picture when they are made.
2. Video stickers can have sound, muted by default.
3. Regular stickers are smaller: 512 KB at most, 512 px on the longest side.
4. Stickers take less room in the chat: at most about 180 x 180 points, today 260 x 320.

Items 1 and 2 replace "silent" and "no text" in `video-stickers`, which this builds on.

## What changes

- **Text**: "Add text" while making a photo or video sticker. Type, drag it into place, and
  pick a small, medium or large size and one of six colours. A dark outline keeps it
  readable on any theme. It works in Malayalam and in every app version, because it is part
  of the picture.
- **Captions**: checked, and no way of sending a sticker offers one today. The spec now
  says so.
- **Sound**: "Keep sound" while making a video sticker, off at first. In the chat it always
  starts muted, with a small speaker mark. A tap plays it once from the start with sound,
  then it is muted again. One at a time.
- **Size**: new stickers are at most 512 px and 512 KB, video stickers 384 px. All stickers,
  also those already in chats, are drawn at most 180 points.

| Part | Change |
|---|---|
| proto, server | none, and no deploy |
| core | sticker limits, blends the text, puts sound and text into the file, reads them back |
| iOS and Android | read 3 seconds of sound from the clip |
| app | text editor, sound switch, tap to hear, smaller drawing |
| older app versions | show the text, play video stickers without sound, draw them large |

## Two pull requests

1. Sizes and text, for photo and video stickers.
2. Sound for video stickers.

Text and sizes do not wait for the sound. Both come after `video-stickers` (PR 243), which
can be merged as it is.

## Not in this change

- Several texts on one sticker, other fonts, turning the text, or changing text later.
- Sound on photo stickers, and recording over a clip.
- Making old stickers smaller: saved and received ones stay as they are.

## Impact

- Specs: `photo-sticker`, `video-sticker`, `client-runtime`, `app-ui`.
- No new dependency. Sound uses the Opus encoder and player of voice messages.
