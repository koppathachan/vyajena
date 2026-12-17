// activity-pet: Pet card. Paints a pet sprite the core drew: one square per
// pixel in the palette colour the core gives, each frame for the core's
// frame time. No art lives in Dart; the TUI paints the same indices.
import 'dart:async';

import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// An animated pet sprite, [size] logical pixels square.
class PetSpriteView extends StatefulWidget {
  const PetSpriteView({
    super.key,
    required this.sprite,
    this.size = 128,
    this.animate = true,
  });

  final PetSprite sprite;
  final double size;

  /// Whether the frames play; false holds the first (resting) frame, as for
  /// another member's pet (activity-pet-visible-to-others).
  final bool animate;

  @override
  State<PetSpriteView> createState() => _PetSpriteViewState();
}

class _PetSpriteViewState extends State<PetSpriteView> {
  Timer? _timer;
  int _frame = 0;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _restart();
  }

  @override
  void didUpdateWidget(PetSpriteView old) {
    super.didUpdateWidget(old);
    if (old.sprite != widget.sprite || old.animate != widget.animate) {
      _restart();
    }
  }

  void _restart() {
    _timer?.cancel();
    _timer = null;
    _frame = 0;
    final still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    final frames = widget.sprite.frames.length;
    if (still || !widget.animate || frames < 2) return;
    _timer = Timer.periodic(
      Duration(milliseconds: widget.sprite.frameMs),
      (_) => setState(() => _frame = (_frame + 1) % frames),
    );
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final frames = widget.sprite.frames;
    return SizedBox.square(
      dimension: widget.size,
      child: frames.isEmpty
          ? null
          : CustomPaint(
              painter: _PetPainter(
                pixels: frames[_frame % frames.length],
                palette: widget.sprite.palette,
                size: widget.sprite.size,
              ),
            ),
    );
  }
}

class _PetPainter extends CustomPainter {
  _PetPainter({
    required this.pixels,
    required this.palette,
    required this.size,
  });

  final List<int> pixels;
  final List<int> palette;
  final int size;

  @override
  void paint(Canvas canvas, Size area) {
    if (size == 0) return;
    final cell = area.shortestSide / size;
    final paths = <int, Path>{};
    for (var i = 0; i < pixels.length && i < size * size; i++) {
      final index = pixels[i];
      if (index == 0 || index >= palette.length) continue;
      final x = (i % size) * cell;
      final y = (i ~/ size) * cell;
      (paths[index] ??= Path()).addRect(
        Rect.fromLTWH(x, y, cell + 0.01, cell + 0.01),
      );
    }
    final paint = Paint()..isAntiAlias = false;
    paths.forEach((index, path) {
      canvas.drawPath(path, paint..color = Color(palette[index]));
    });
  }

  @override
  bool shouldRepaint(_PetPainter old) =>
      !identical(old.pixels, pixels) || !identical(old.palette, palette);
}
