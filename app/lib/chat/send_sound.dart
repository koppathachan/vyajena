// arcade-sounds: the outgoing send sound. A short arcade blip played in-app the
// moment a message is accepted for send. It is pure UI feedback — no
// notification, no network, nothing reads message content. Fire-and-forget: it
// never gates, delays or alters the send, and a device where playback fails is
// simply silent.
//
// The player does not reconfigure the shared audio session, so it leaves the
// iOS default category in place (which obeys the hardware silent switch — a
// muted phone plays no blip) and never stomps the video/voice sessions.
import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:just_audio/just_audio.dart';

/// Plays the send sound. Swappable so widget tests can assert it fires without
/// touching the platform audio stack.
abstract class SendSound {
  void playSend();

  Future<void> dispose();
}

/// The phone's speaker, over `just_audio`, on the bundled `send.wav`.
class DeviceSendSound implements SendSound {
  DeviceSendSound({String asset = 'assets/sounds/send.wav'}) {
    unawaited(_load(asset));
  }

  final AudioPlayer _player = AudioPlayer();
  bool _ready = false;

  Future<void> _load(String asset) async {
    try {
      await _freshAssets;
      await _player.setAsset(asset);
      _ready = true;
    } catch (_) {
      // No blip this run; the send still proceeds.
    }
  }

  @override
  void playSend() {
    if (!_ready) return;
    unawaited(() async {
      try {
        await _player.seek(Duration.zero);
        unawaited(_player.play());
      } catch (_) {
        // Swallowed: the sound is incidental to the send.
      }
    }());
  }

  @override
  Future<void> dispose() => _player.dispose();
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
