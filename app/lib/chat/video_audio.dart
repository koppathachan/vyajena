// video-audio-playback: configure the iOS audio session for video playback.
//
// iOS's default audio-session category obeys the hardware ringer/silent switch,
// so the full-screen video player's sound is muted whenever the phone is set to
// silent. Setting the category to `.playback` (and activating the session) lets
// a video's audio be heard regardless of the switch — what a media app wants.
// Android does not gate app media audio on a hardware switch, so this is a
// no-op off iOS.
//
// The `.playback` category does not mix, so while it is active the user's other
// audio (music, a podcast) is interrupted. It is therefore scoped to the
// viewer's lifetime: the viewer activates it as the clip opens and
// deactivates it (with `notifyOthersOnDeactivation`) when it closes, so the
// interrupted audio can resume and the shared session the voice-message and
// record features reconfigure is not left stomped at `.playback` indefinitely.
import 'package:audio_session/audio_session.dart';
import 'package:flutter/foundation.dart';

import 'audio_focus.dart';

/// Applies the iOS playback session (swappable in tests so the gating can be
/// checked without touching the platform session).
@visibleForTesting
Future<void> Function() applyPlaybackSession = defaultApplyPlaybackSession;

/// Releases the iOS playback session (swappable in tests, paired with
/// [applyPlaybackSession]).
@visibleForTesting
Future<void> Function() releasePlaybackSession = defaultReleasePlaybackSession;

/// The real work: set the `audio_session` category to playback and activate it.
Future<void> defaultApplyPlaybackSession() async {
  final session = await AudioSession.instance;
  await session.configure(
    const AudioSessionConfiguration(
      avAudioSessionCategory: AVAudioSessionCategory.playback,
    ),
  );
  await session.setActive(true);
}

/// The real work: deactivate the session and tell other apps so their audio
/// (music, a podcast) can resume where the clip interrupted it.
Future<void> defaultReleasePlaybackSession() async {
  final session = await AudioSession.instance;
  await session.setActive(
    false,
    avAudioSessionSetActiveOptions:
        AVAudioSessionSetActiveOptions.notifyOthersOnDeactivation,
  );
}

/// Configures the audio session so video plays through the iOS silent switch.
/// iOS-only; a no-op on every other platform. Best-effort: a failure (e.g.
/// another app holds an exclusive session) never throws into playback — the
/// video still plays.
Future<void> configureVideoPlaybackSession() async {
  if (defaultTargetPlatform != TargetPlatform.iOS) return;
  holdMediaSession();
  try {
    await applyPlaybackSession();
  } on Object {
    // Leave the session as it was; playback proceeds (possibly muted by the
    // switch, as before) rather than failing.
  }
}

/// Deactivates the playback session when the viewer closes, so the category
/// change does not outlive the viewer and the user's other audio can resume.
/// iOS-only; a no-op on every other platform. Best-effort: a failure never
/// throws out of the viewer's disposal.
Future<void> releaseVideoPlaybackSession() async {
  if (defaultTargetPlatform != TargetPlatform.iOS) return;
  releaseMediaSession();
  try {
    await releasePlaybackSession();
  } on Object {
    // Nothing more to do: the viewer is going away regardless.
  }
}
