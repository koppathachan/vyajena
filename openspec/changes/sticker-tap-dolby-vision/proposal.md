## Why

On a Pixel 7, sending a Dolby Vision video fails with a raw decoder error, a double
tap on a still sticker opens it full screen instead of adding the heart, and a tap
opens stickers full screen by accident.

## What Changes

- A still sticker no longer opens on a tap. Its long-press menu has "View full screen".
- On Android, a Dolby Vision video is decoded from its HEVC or AVC base picture.
  One with no base picture is refused in words.

## Capabilities

### New Capabilities

### Modified Capabilities
- `app-ui`: still stickers open from the long-press menu only.
- `video-messages`: videos a phone cannot decode.

## Impact

`app/` only. No protocol, server or database change.
