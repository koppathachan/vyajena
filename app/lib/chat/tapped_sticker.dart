// app-ui: Calm stillness. A video sticker that stands on its first picture until it
// is tapped, and then plays once, with its sound if it has one.
import 'dart:async';

import 'package:flutter/gestures.dart' show kDoubleTapTimeout;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/arcade/motion.dart';
import '../app/theme.dart' show typedSnackBar;
import 'sticker_preview.dart' show StickerOnce, StickerPass;
import 'sticker_sound.dart';

/// The animated [webp], still until it is tapped. A tap acts at once: the second of a
/// double tap reacts and makes it still again. With the phone's own reduce-motion
/// setting a tap plays only the sound.
class TappedSticker extends StatefulWidget {
  const TappedSticker({
    super.key,
    required this.id,
    required this.webp,
    required this.label,
    required this.placeholder,
    this.sounds,
    this.path,
    this.onDoubleTap,
  });

  final int id;
  final Uint8List webp;

  /// What a screen reader calls the sticker.
  final String label;

  /// Shows until the first picture is decoded.
  final Widget placeholder;

  /// Plays the sticker's sound, whose file [path] gives; null for a silent one.
  final StickerSound? sounds;
  final Future<String?> Function()? path;

  final VoidCallback? onDoubleTap;

  @override
  State<TappedSticker> createState() => _TappedStickerState();
}

class _TappedStickerState extends State<TappedSticker> {
  /// Tapped, and not at its end yet.
  bool _wanted = false;

  /// Its pictures play: they wait for the sound, so that both start together.
  bool _plays = false;

  Timer? _double;

  bool get _heard => widget.sounds?.current == widget.id;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (ModalRoute.isCurrentOf(context) == false) {
      _wanted = _plays = false;
      _silence();
    }
  }

  @override
  void dispose() {
    _double?.cancel();
    _silence();
    super.dispose();
  }

  /// The sound's listeners may be building now.
  void _silence() {
    final TappedSticker(:sounds, :id) = widget;
    if (sounds == null || !sounds.wants(id)) return;
    scheduleMicrotask(() {
      if (sounds.wants(id)) unawaited(sounds.stop());
    });
  }

  void _stop() {
    _silence();
    setState(() => _wanted = _plays = false);
  }

  void _tap() {
    final onDoubleTap = widget.onDoubleTap;
    if (onDoubleTap != null) {
      if (_double?.isActive ?? false) {
        _double!.cancel();
        _stop();
        onDoubleTap();
        return;
      }
      _double = Timer(kDoubleTapTimeout, () {});
    }
    unawaited(_toggle());
  }

  Future<void> _toggle() async {
    final TappedSticker(:sounds, :path, :id) = widget;
    if (_wanted || _heard) return _stop();
    setState(() => _wanted = true);
    if (sounds != null && path != null) {
      final messenger = ScaffoldMessenger.maybeOf(context);
      try {
        await sounds.toggle(id, path);
      } catch (_) {
        messenger?.showSnackBar(typedSnackBar("Couldn't play the sound."));
      }
    }
    if (!mounted || !_wanted) return;
    setState(() {
      _plays = !phoneReducesMotion(context);
      _wanted = _plays;
    });
  }

  void _ended() {
    if (mounted) setState(() => _wanted = _plays = false);
  }

  @override
  Widget build(BuildContext context) {
    final sounds = widget.sounds;
    if (sounds == null) return _sticker(context);
    return ListenableBuilder(
      listenable: sounds,
      builder: (context, _) => _sticker(context),
    );
  }

  Widget _sticker(BuildContext context) {
    final plays = _plays || _heard;
    final pictures = StickerOnce(
      key: ValueKey(_plays),
      webp: widget.webp,
      placeholder: widget.placeholder,
      pass: _plays ? StickerPass.once : StickerPass.first,
      onEnd: _ended,
    );
    final sound = widget.sounds != null;
    if (!sound && phoneReducesMotion(context)) {
      return Semantics(
        label: widget.label,
        excludeSemantics: true,
        child: pictures,
      );
    }
    return Semantics(
      container: true,
      button: true,
      label: sound ? '${widget.label}, with sound' : widget.label,
      onTapHint: plays ? 'stop it' : 'play it',
      excludeSemantics: true,
      onTap: () => unawaited(_toggle()),
      child: GestureDetector(
        key: const Key('sticker-play'),
        behavior: HitTestBehavior.opaque,
        onTap: _tap,
        child: Stack(
          fit: StackFit.expand,
          children: [
            pictures,
            Align(
              alignment: Alignment.bottomRight,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (sound) SoundMark(on: _heard),
                  if (!plays) const StickerMark(Icons.play_arrow),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
