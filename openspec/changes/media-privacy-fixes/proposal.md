# Proposal: media-privacy-fixes

## Why

Four problems were found while video stickers and saving to the gallery were built, and left
for later. Two of them leave an unencrypted copy of a photo or video on the phone:

- The file the in-app camera writes is not deleted after a photo, nor after a clip that
  fails.
- A photo, video or voice message that is deleted while it still downloads is put in the
  media cache afterwards and stays there. The same check showed that clearing or resending a
  photo that never went out leaves its old copy.

The other two mislead or hide something:

- "Save to gallery" on a video sticker saves one still picture and says nothing about it.
- The time under one's own sticker is drawn in the bubble's text colour, but a sticker has no
  bubble: white on cream in the light Arcade theme.

## What Changes

- The app deletes the camera's and the picker's plain files as soon as it has read them, also
  after a cancel or a failure, and at each start deletes what earlier versions or a crash
  left.
- The core checks a message again after its media is cached and drops the copy if the message
  was deleted meanwhile. Clearing or resending an unsent message wipes its copy.
- For a video sticker the menu says "Save as a still picture".
- The time and tick under a sticker or a card use the page's own colours, without fading.

No `.proto` file, server or database change.

## Open decision for the owner

What saving a video sticker should give (design D3). Recommended: a short MP4 with its sound,
as a change of its own.

## Capabilities

### Modified Capabilities

- `app-ui`: plain copies are deleted; saving a video sticker says what it gives; the time
  under a sticker is readable.
- `client-runtime`: a delete also wins over a download on its way.

## Impact

- Device core (`client/src/media/cache.rs`, `client/src/client.rs`) and app
  (`app/lib/app/temp_media.dart`, `app/lib/chat/`), and one clean-up line in each native video
  plugin. App release only.
