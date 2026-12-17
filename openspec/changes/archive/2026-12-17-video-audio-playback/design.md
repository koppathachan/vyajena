## Context

`VideoViewer` (`app/lib/chat/video_bubble.dart:355`) plays the cached MP4 with
`VideoPlayerController.file(...)` and `play()`, unmuted. No code anywhere sets an
iOS `AVAudioSession` category, so the OS default (which honours the ringer switch)
applies and the silent switch mutes playback. `just_audio` (voice) pulls in
`audio_session 0.2.4` transitively but no Dart code calls `configure`.

## Decisions

### D1 Fix is playback-side, not transcode-side
Established by reading the pipeline (see proposal): the Android transcode copies or
re-encodes audio to AAC, iOS re-encodes to AAC and is already faststart, and the
sample clip carries valid AAC. So the audio is present in the file; the loss is at
iOS playback. No transcode, proto, server or core change.

### D2 Configure a playback session around video playback (iOS only)
Add `audio_session: ^0.2.4` as a direct dependency (it is already resolved
transitively, so no new transitive graph) and configure a playback session when the
full-screen player opens:

```dart
// video_audio.dart
Future<void> configureVideoPlaybackSession() async {
  if (!Platform.isIOS) return;              // Android does not gate on a switch
  final session = await AudioSession.instance;
  await session.configure(const AudioSessionConfiguration(
    avAudioSessionCategory: AVAudioSessionCategory.playback,
  ));
  await session.setActive(true);
}
```

`VideoViewer.initState` calls it before `play()`. Scoped to iOS so Android,
desktop and the test host are untouched. On dispose the viewer calls
`releaseVideoPlaybackSession()`, which deactivates the session with
`notifyOthersOnDeactivation`, so the user's other audio resumes once the video
closes (iOS-only, best-effort, never throws).

Amended after apply (review fixes, ec12287 / #139): this first said "not
deactivated on dispose". Keeping the session active left other apps' audio
paused after the viewer closed, so the viewer now releases it; the first `play()`
also waits for `configureAudio` so the opening frames are not muted.

Why `audio_session` over a native `AppDelegate` channel: it is already present, is
the idiomatic Flutter seam, and keeps the fix in Dart with no new platform channel.

### D3 Testable seam
`VideoViewer` takes an optional `Future<void> Function()? configureAudio`
(default `configureVideoPlaybackSession`) so a test can inject a spy. Two tests:
- a unit test of `configureVideoPlaybackSession` with
  `debugDefaultTargetPlatformOverride = TargetPlatform.iOS` and a mock handler on
  the `com.ryanheise.audio_session` method channel, asserting the configured
  category is playback; and with the override off, asserting it makes no channel
  call (no-op).
- a widget-level assertion that `VideoViewer` calls the injected `configureAudio`
  when it opens (using a video_player platform mock, as the existing bubble tests
  mock their channels), and still does not mute the controller.

## Risks
- Setting the shared session to playback also benefits (never harms) voice
  playback. Voice's own silent-switch bug is noted for a later change; this one
  does not touch voice code.
- `setActive(true)` can throw if another app holds an exclusive session; the call
  is wrapped so a failure never blocks playback (the video still plays, possibly
  muted by the switch — no worse than today).

## Archive status (2026-12-17)

All tasks are done. 3.2 and 4.3 were confirmed by the owner on device (2026-12-17:
received videos play with sound with the ring switch silent; fixed in #131/#139).
No owner-only task outstanding.
