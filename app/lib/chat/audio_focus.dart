// app-ui: In-app sounds mix with other audio. The app's one audio session is
// shared by the arcade blips, voice messages and the video viewer. The blips
// must never pause the user's music: on iOS they play in the ambient category
// with mixing allowed (still silenced by the ringer switch); on Android their
// players request no audio focus (see `JustAudioVoice`). A video or a
// recording owns the session while it runs: it takes a hold, and a blip then
// leaves the category alone.
import 'package:audio_session/audio_session.dart';
import 'package:flutter/foundation.dart';

int _holds = 0;
AVAudioSessionCategory? _category;

/// Applies an iOS session configuration (swappable in tests so the rules can be
/// checked without touching the platform session).
@visibleForTesting
Future<void> Function(AudioSessionConfiguration) configureSession =
    _defaultConfigure;

Future<void> _defaultConfigure(AudioSessionConfiguration config) async {
  final session = await AudioSession.instance;
  await session.configure(config);
}

/// Resets the bookkeeping between widget tests.
@visibleForTesting
void resetAudioFocus() {
  _holds = 0;
  _category = null;
}

/// A video or a recording owns the session until [releaseMediaSession].
void holdMediaSession() => _holds++;

/// Ends a hold taken by [holdMediaSession]. The holder may have changed the
/// category, so the next sound sets its own again.
void releaseMediaSession() {
  if (_holds > 0) _holds--;
  _category = null;
}

/// Before a blip: the ambient, mixable category on iOS, unless a video or a
/// recording holds the session. Best-effort; a no-op off iOS.
Future<void> prepareEffectSession() => _ensure(
  AVAudioSessionCategory.ambient,
  AVAudioSessionCategoryOptions.mixWithOthers,
);

/// Before a voice message plays: the iOS default (`soloAmbient`), so a voice
/// message still pauses other audio, as it always did. Best-effort.
Future<void> prepareVoicePlayback() =>
    _ensure(AVAudioSessionCategory.soloAmbient, null);

Future<void> _ensure(
  AVAudioSessionCategory category,
  AVAudioSessionCategoryOptions? options,
) async {
  if (defaultTargetPlatform != TargetPlatform.iOS) return;
  if (_holds > 0 || _category == category) return;
  try {
    await configureSession(
      AudioSessionConfiguration(
        avAudioSessionCategory: category,
        avAudioSessionCategoryOptions: options,
      ),
    );
    _category = category;
  } on Object {
    // The sound still plays, as before.
  }
}
