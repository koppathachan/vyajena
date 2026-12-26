// app-ui: Hear a video sticker. Plays the sound of one video sticker once, while its
// picture starts over. One sticker or voice message sounds at a time, and the sound
// mixes with other apps' audio.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/theme.dart' show typedSnackBar;
import 'sticker_preview.dart' show StickerOnce;
import 'voice_playback.dart';
import 'voice_plugins.dart';

/// Which sticker is heard now. Stickers listen to this.
class StickerSound extends ChangeNotifier {
  /// [voice] plays the voice messages beside it: either one stops the other. The
  /// player is made when the first sticker is heard.
  StickerSound(this._newPlayer, {VoicePlayback? voice}) : _voice = voice {
    voice?.addListener(_voiceChanged);
  }

  final VoicePlayer Function() _newPlayer;
  final VoicePlayback? _voice;
  VoicePlayer? _player;
  StreamSubscription<void>? _ended;
  late final _lifecycle = AppLifecycleListener(onHide: stop);
  int? _asked;
  int? _current;
  bool _disposed = false;

  /// The sticker that is heard now, or null.
  int? get current => _current;

  /// Whether [id] is heard or about to be.
  bool wants(int id) => _asked == id;

  /// Sticker [id] was tapped: it is heard once from its start, or silenced when it is
  /// the one heard. [path] gives the file to play, or null when there is none.
  Future<void> toggle(int id, Future<String?> Function() path) async {
    if (_asked == id) return stop();
    await stop();
    _asked = id;
    _lifecycle;
    try {
      await _voice?.stop();
      final file = await path();
      if (_disposed || _asked != id) return;
      if (file == null) {
        _asked = null;
        return;
      }
      final player = _player ??= _listen(_newPlayer());
      await player.open(file);
      if (_disposed || _asked != id) return;
      await player.play();
      if (_disposed || _asked != id) return;
      _current = id;
      notifyListeners();
    } catch (_) {
      if (_asked == id) _forget();
      rethrow;
    }
  }

  VoicePlayer _listen(VoicePlayer player) {
    _ended = player.completed.listen((_) => _forget());
    return player;
  }

  void _voiceChanged() {
    final voice = _voice;
    final playing = voice?.current;
    if (_asked != null && playing != null && voice!.isPlaying(playing)) {
      unawaited(stop());
    }
  }

  /// Silences the sticker that is heard, if any.
  Future<void> stop() async {
    if (_asked == null) return;
    _forget();
    await _player?.stop();
  }

  void _forget() {
    _asked = null;
    if (_current == null) return;
    _current = null;
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _voice?.removeListener(_voiceChanged);
    _lifecycle.dispose();
    unawaited(_ended?.cancel());
    final player = _player;
    if (player != null) unawaited(player.stop().then((_) => player.dispose()));
    super.dispose();
  }
}

/// [child], a looping sticker with sound: a speaker mark, a tap to hear it, and its
/// pictures from the start while it is heard.
class StickerWithSound extends StatefulWidget {
  const StickerWithSound({
    super.key,
    required this.sounds,
    required this.id,
    required this.webp,
    required this.path,
    required this.label,
    this.onDoubleTap,
    required this.child,
  });

  final StickerSound sounds;
  final int id;
  final Uint8List webp;

  /// Gives the sound's file.
  final Future<String?> Function() path;

  /// What a screen reader calls the sticker.
  final String label;

  /// What a double tap does; a single tap then waits for the second.
  final VoidCallback? onDoubleTap;

  final Widget child;

  @override
  State<StickerWithSound> createState() => _StickerWithSoundState();
}

class _StickerWithSoundState extends State<StickerWithSound> {
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (ModalRoute.isCurrentOf(context) == false) _silence();
  }

  @override
  void dispose() {
    _silence();
    super.dispose();
  }

  /// Off the screen it is not heard. Its listeners may be building now.
  void _silence() {
    final StickerWithSound(:sounds, :id) = widget;
    if (!sounds.wants(id)) return;
    scheduleMicrotask(() {
      if (sounds.wants(id)) unawaited(sounds.stop());
    });
  }

  Future<void> _tap() async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    try {
      await widget.sounds.toggle(widget.id, widget.path);
    } catch (_) {
      messenger?.showSnackBar(typedSnackBar("Couldn't play the sound."));
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.sounds,
    builder: (context, _) {
      final heard = widget.sounds.current == widget.id;
      final still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
      return Semantics(
        container: true,
        button: true,
        label: '${widget.label}, with sound',
        onTapHint: heard ? 'mute' : 'hear it',
        excludeSemantics: true,
        onTap: _tap,
        child: GestureDetector(
          key: const Key('sticker-sound'),
          behavior: HitTestBehavior.opaque,
          onTap: _tap,
          onDoubleTap: widget.onDoubleTap,
          child: Stack(
            fit: StackFit.expand,
            children: [
              if (heard && !still)
                StickerOnce(webp: widget.webp, placeholder: widget.child)
              else
                widget.child,
              Align(
                alignment: Alignment.bottomRight,
                child: SoundMark(on: heard),
              ),
            ],
          ),
        ),
      );
    },
  );
}

/// A white [icon] on a dark disc, in a sticker's corner.
class StickerMark extends StatelessWidget {
  const StickerMark(this.icon, {super.key});

  final IconData icon;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.all(4),
    padding: const EdgeInsets.all(3),
    decoration: const BoxDecoration(
      color: Color(0x99000000),
      shape: BoxShape.circle,
    ),
    child: Icon(icon, color: Colors.white, size: 16),
  );
}

/// The speaker on a sticker with sound.
class SoundMark extends StatelessWidget {
  const SoundMark({super.key, required this.on});

  final bool on;

  @override
  Widget build(BuildContext context) =>
      StickerMark(on ? Icons.volume_up : Icons.volume_off);
}
