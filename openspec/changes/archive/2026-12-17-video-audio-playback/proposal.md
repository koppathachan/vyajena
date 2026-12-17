## Why

The owner reports that some videos play with no sound. A sample exported from the
app (`memon_8f432ac17e84.mp4`) was checked and **does** carry a valid audio track
(AAC, stereo, 96 kbps, with its `esds` config beside the H.264 video), so the
transcode is not stripping its audio. Reading the pipeline confirms the sound is
preserved end to end:

- Android `VideoNormalize.kt` already copies an AAC source track through unchanged
  and **re-encodes a non-AAC source track to AAC** (a gallery clip in another
  codec), so Android clips keep their audio.
- iOS `AppDelegate.swift` normalizes with `AVAssetExportPreset640x480`, which
  re-encodes audio to AAC, and already sets `shouldOptimizeForNetworkUse` (the MP4
  is faststart). The app downloads the whole clip before playing the local file,
  so moov placement does not affect playback anyway.

The real defect is on the **iOS playback side**: the app never configures an
`AVAudioSession` category anywhere (no `audio_session` use in any Dart file,
nothing in `AppDelegate`). iOS's default session category obeys the hardware
ringer/silent switch, so when the phone's silent switch is on, the full-screen
video player's audio is muted by the OS — regardless of the clip. (The full-screen
`VideoViewer` itself plays unmuted; only the in-list first-frame preview is
deliberately `setVolume(0)`.) This reads to the owner as "some videos have no
sound" — it depends on the silent switch, not the clip.

## What Changes

- **Configure the iOS audio session to playback around video playback.** The app
  adds `audio_session` (already a transitive dependency via `just_audio`) as a
  direct dependency and, when the full-screen `VideoViewer` opens on iOS, sets the
  audio session category to **playback** and activates it before playing, so a
  video's audio is heard even with the ringer switch silent. On other platforms
  this is a no-op (Android does not gate app media audio on a hardware switch).
- **No change to the clip, the transcode, the bubble, the download-on-tap flow or
  the one-video-at-a-time rule.** The full-screen player keeps playing unmuted;
  the in-list preview stays muted.

Note (not in scope, flagged to the owner): voice messages play through the same
missing session configuration, so they are also silenced by the iOS silent switch.
This change fixes video playback per the report; the same `audio_session` seam can
later cover voice.

## Open decisions resolved

None — the report ("some videos have no sound", 2026-12-08) is a bug; the fix is
the standard iOS playback-session configuration. No behaviour the owner chose
changes.

## Proto files touched

None. App-and-iOS only; no `.proto`, server or core change.

## Capabilities

### Modified Capabilities

- `app-ui`: the Video bubble and player requirement gains the iOS
  playback-session rule (video audio is heard through the silent switch).

## Impact

- **App (`app/`):** `app/pubspec.yaml` (promote `audio_session: ^0.2.4` to a direct
  dependency), a small `app/lib/chat/video_audio.dart` that configures the playback
  session (iOS only), and `app/lib/chat/video_bubble.dart` `VideoViewer` calls it
  when it opens. The media bytes and keys still stay in the core; nothing logged.
- **Tests:** `app/test/chat/` — the session configurer sets the **playback**
  category on iOS (via a mock of the `audio_session` method channel) and is a no-op
  off iOS; the `VideoViewer` invokes the configurer (injected seam) when it opens
  and still plays the clip unmuted.
- **Deploy:** app-only; ships in the next app build. No migration, no server,
  relay or core change. On-device check: play a received video on an iPhone with
  the ring switch set to silent and confirm sound.
