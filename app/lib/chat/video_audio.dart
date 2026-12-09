// video-audio-playback: configure the iOS audio session for video playback.
//
// iOS's default audio-session category obeys the hardware ringer/silent switch,
// so the full-screen video player's sound is muted whenever the phone is set to
// silent. Setting the category to `.playback` (and activating the session) lets
// a video's audio be heard regardless of the switch — what a media app wants.
// Android does not gate app media audio on a hardware switch, so this is a
// no-op off iOS.
import 'package:audio_session/audio_session.dart';
import 'package:flutter/foundation.dart';

/// Applies the iOS playback session (swappable in tests so the gating can be
/// checked without touching the platform session).
@visibleForTesting
Future<void> Function() applyPlaybackSession = defaultApplyPlaybackSession;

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

/// Configures the audio session so video plays through the iOS silent switch.
/// iOS-only; a no-op on every other platform. Best-effort: a failure (e.g.
/// another app holds an exclusive session) never throws into playback — the
/// video still plays.
Future<void> configureVideoPlaybackSession() async {
  if (defaultTargetPlatform != TargetPlatform.iOS) return;
  try {
    await applyPlaybackSession();
  } on Object {
    // Leave the session as it was; playback proceeds (possibly muted by the
    // switch, as before) rather than failing.
  }
}
