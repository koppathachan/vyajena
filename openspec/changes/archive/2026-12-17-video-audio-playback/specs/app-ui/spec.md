## MODIFIED Requirements

### Requirement: Video bubble and player
A video message SHALL show as a bubble at the clip's aspect ratio
(`width`/`height`), first the first-frame ThumbHash blur with a play overlay and the
duration, then the clip once downloaded. The clip SHALL download on tap (no
auto-download), and playback SHALL open a full-screen player; one video SHALL play at
a time. The full-screen player SHALL play the clip unmuted (only the in-list
first-frame preview is muted), and on iOS the app SHALL set the audio session
category to **playback** and activate it around video playback so the clip's audio
is heard even when the device's ringer/silent switch is set to silent; on other
platforms this configuration is a no-op. When the core reports the video expired the
bubble SHALL show "Video expired" and download nothing. A message this device sent
SHALL offer resend in its long-press menu. The app enforces this.

#### Scenario: Blur then play
- **WHEN** Bob receives a video
- **THEN** the bubble shows the ThumbHash blur at the right aspect ratio with a play
  overlay and the duration; tapping it downloads and plays the clip full-screen

#### Scenario: Video audio is heard through the iOS silent switch
- **WHEN** Bob, on an iPhone whose ringer switch is set to silent, taps a video that
  has an audio track
- **THEN** the app configures the iOS audio session for playback and the full-screen
  player plays the clip with its sound audible, not muted by the silent switch

#### Scenario: Playback-session configuration is iOS-only
- **WHEN** the full-screen player opens on Android
- **THEN** the playback-session configuration is a no-op and the clip plays with its
  sound as before

#### Scenario: Expired video
- **WHEN** Bob opens a video whose blob the server has deleted
- **THEN** the bubble shows "Video expired" and downloads nothing
