// arcade-sounds: the outgoing send sound. A short arcade blip played in-app the
// moment a message is accepted for send. It is pure UI feedback — no
// notification, no network, nothing reads message content. Fire-and-forget: it
// never gates, delays or alters the send, and a device where playback fails is
// simply silent.
//
// app-ui: In-app sounds mix with other audio. The players never activate the
// shared audio session: on Android they request no audio focus, and on iOS a
// blip plays in the ambient, mixable category (audio_focus.dart), which still
// obeys the silent switch — a muted phone plays no blip — and is left alone
// while a video or a recording holds the session.
import 'dart:async';

import 'package:audio_session/audio_session.dart'
    show AndroidAudioAttributes, AndroidAudioContentType, AndroidAudioUsage;
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:just_audio/just_audio.dart';

import 'audio_focus.dart';

/// Plays the send sound. Swappable so widget tests can assert it fires without
/// touching the platform audio stack.
abstract class SendSound {
  void playSend();

  Future<void> dispose();
}

/// One voice of a short sound: loads its asset once, then replays it from the
/// start on demand.
abstract class SoundVoice {
  Future<void> load(String asset);

  /// Plays from the start, even if the last play finished or is still going.
  Future<void> replay();

  Future<void> dispose();
}

/// A [SoundVoice] over one `just_audio` player.
class JustAudioVoice implements SoundVoice {
  final AudioPlayer _player = AudioPlayer(
    handleInterruptions: false,
    androidApplyAudioAttributes: false,
    handleAudioSessionActivation: false,
  );

  @override
  Future<void> load(String asset) async {
    await _freshAssets;
    if (defaultTargetPlatform == TargetPlatform.android) {
      await _player.setAndroidAudioAttributes(
        const AndroidAudioAttributes(
          contentType: AndroidAudioContentType.sonification,
          usage: AndroidAudioUsage.assistanceSonification,
        ),
      );
    }
    await _player.setAsset(asset);
  }

  /// After a play completes `just_audio` still reports `playing`, so a bare
  /// `play()` is a no-op and a seek alone does not always restart on Android:
  /// pause first, rewind, then play.
  @override
  Future<void> replay() async {
    await _player.pause();
    await _player.seek(Duration.zero);
    await prepareEffectSession();
    unawaited(_player.play());
  }

  @override
  Future<void> dispose() => _player.dispose();
}

/// The phone's speaker on a bundled sound (`send.wav` by default). Plays
/// rotate over a few voices, so quick sends in a row each get their own blip
/// instead of cutting into, or being dropped by, the one still playing.
class DeviceSendSound implements SendSound {
  DeviceSendSound({
    String asset = 'assets/sounds/send.wav',
    int voices = 3,
    SoundVoice Function()? voice,
  }) : _voices = List.generate(voices, (_) => (voice ?? JustAudioVoice.new)()) {
    loaded = _load(asset);
  }

  final List<SoundVoice> _voices;
  final Set<SoundVoice> _ready = {};
  int _next = 0;

  Future<void> _load(String asset) async {
    for (final voice in _voices) {
      try {
        await voice.load(asset);
        _ready.add(voice);
      } catch (_) {
        // This voice stays silent; the send still proceeds.
      }
    }
  }

  /// Resolves once every voice has tried to load.
  @visibleForTesting
  late final Future<void> loaded;

  @override
  void playSend() {
    if (_voices.isEmpty) return;
    final voice = _voices[_next];
    _next = (_next + 1) % _voices.length;
    if (!_ready.contains(voice)) return;
    unawaited(() async {
      try {
        await voice.replay();
      } catch (_) {
        // Swallowed: the sound is incidental to the send.
      }
    }());
  }

  @override
  Future<void> dispose() async {
    for (final voice in _voices) {
      await voice.dispose();
    }
  }
}

/// `setAsset` copies an asset into the plugin's cache once and then reuses that
/// copy by path, so an app update that changes a sound would keep playing the
/// old one. Clear the cache once per run, before any sound loads.
final Future<void> _freshAssets = AudioPlayer.clearAssetCache().catchError(
  (_) {},
);

/// A silent sound (the default where no real one is wired, and in most tests).
class NoSendSound implements SendSound {
  const NoSendSound();

  @override
  void playSend() {}

  @override
  Future<void> dispose() async {}
}

/// Hands the gated send-sound trigger down to the composer. [play] already
/// applies the toggle + Arcade-theme gate, so callers just fire it on send.
class SendSoundScope extends InheritedWidget {
  const SendSoundScope({super.key, required this.play, required super.child});

  /// Plays the send sound if sounds are effectively on; otherwise a no-op.
  final VoidCallback play;

  /// The trigger, or null when built outside the app (a screen alone in a test).
  static VoidCallback? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<SendSoundScope>()?.play;

  @override
  bool updateShouldNotify(SendSoundScope old) => play != old.play;
}
