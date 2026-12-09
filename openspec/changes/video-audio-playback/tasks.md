## 0. Before starting

- [x] 0.1 Owner report (Akhil, 2026-12-08): "some videos have no sound". Diagnosed
      playback-side (iOS silent switch), not transcode — see design D1. No new
      decision needed.
- [x] 0.2 Confirm the audio is present end to end: Android re-encodes non-AAC to
      AAC, iOS re-encodes to AAC + faststart, the sample clip carries valid AAC.

## 1. App — dependency and session configurer

- [ ] 1.1 `app/pubspec.yaml`: add `audio_session: ^0.2.4` as a direct dependency
      (already resolved transitively via `just_audio`); `flutter pub get`.
- [ ] 1.2 `app/lib/chat/video_audio.dart`: `configureVideoPlaybackSession()` —
      iOS-only; configures the `audio_session` to the playback category and
      `setActive(true)`, wrapped so a failure never throws into playback; a no-op
      off iOS. Tests `app-ui/video-bubble-and-player`.

## 2. App — wire the player

- [ ] 2.1 `app/lib/chat/video_bubble.dart`: `VideoViewer` gains an optional
      `configureAudio` seam (default `configureVideoPlaybackSession`) and calls it
      in `initState` before `play()`; the controller stays unmuted; the in-list
      `_FirstFrame` preview stays `setVolume(0)`. Tests
      `app-ui/video-bubble-and-player`.

## 3. Tests

- [ ] 3.1 `app/test/chat/video_audio_test.dart`: `configureVideoPlaybackSession`
      applies the session on iOS (`debugDefaultTargetPlatformOverride =
      TargetPlatform.iOS`, via the injectable `applyPlaybackSession` seam), is a
      no-op off iOS, and swallows a session failure without throwing into playback.
      `// spec: app-ui/video-bubble-and-player`.
- [ ] 3.2 `VideoViewer` wiring (it calls `configureAudio` in `initState` before
      `play()`, controller unmuted) is verified on-device (task 4.3), matching how
      the suite exercises the player through the `openViewer` seam rather than
      pumping the real `video_player` platform.

## 4. Checks

- [ ] 4.1 `cd app && flutter analyze` (warnings = errors) and `flutter test` green.
- [ ] 4.2 `openspec validate video-audio-playback --strict` passes.
- [ ] 4.3 On-device (iPhone 12 mini, the TEST device — never the 17): play a received
      video with the ring switch silent and confirm audible sound.
