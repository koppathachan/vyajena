// app-ui: Health bars. The coarse state of another member's pet as five blocks,
// in a pack that asks for it. It says no more than the state does.
import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// How many of a health bar's blocks there are.
const int petHealthBlocks = 5;

/// How many blocks are full for [band]. An overfed pet's bar is full too, in
/// its own colour.
int petHealthFull(PetBand band) => switch (band) {
  PetBand.healthy || PetBand.overfed => petHealthBlocks,
  PetBand.hungry => 3,
  PetBand.weak => 1,
  PetBand.dead => 0,
};

/// The health bar for [band], [width] points wide.
class PetHealthBar extends StatelessWidget {
  const PetHealthBar({super.key, required this.band, required this.width});

  final PetBand band;
  final double width;

  @override
  Widget build(BuildContext context) => CustomPaint(
    size: Size(width, (width * 0.22).roundToDouble()),
    painter: _HealthPainter(
      full: petHealthFull(band),
      color: petHealthColor(band),
      frame: Theme.of(context).colorScheme.onSurface,
    ),
  );
}

/// The blocks' colour for [band], bright on the bar's dark ground.
Color petHealthColor(PetBand band) => switch (band) {
  PetBand.healthy => const Color(0xFF2EE66B),
  PetBand.hungry => const Color(0xFFFFB81C),
  PetBand.weak => const Color(0xFFFF4040),
  PetBand.overfed => const Color(0xFFB66BFF),
  PetBand.dead => const Color(0xFF8A8A8A),
};

class _HealthPainter extends CustomPainter {
  _HealthPainter({
    required this.full,
    required this.color,
    required this.frame,
  });

  final int full;
  final Color color;
  final Color frame;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..isAntiAlias = false;
    canvas
      ..drawRect(Offset.zero & size, paint..color = frame)
      ..drawRect(
        (Offset.zero & size).deflate(1),
        paint..color = const Color(0xFF05071F),
      );
    final step = (size.width - 1) / petHealthBlocks;
    for (var i = 0; i < full; i++) {
      final left = (1 + i * step).roundToDouble();
      final right = (1 + (i + 1) * step).roundToDouble() - 1;
      canvas.drawRect(
        Rect.fromLTRB(left, 1, right, size.height - 1),
        paint..color = color,
      );
    }
  }

  @override
  bool shouldRepaint(_HealthPainter old) =>
      old.full != full || old.color != color || old.frame != frame;
}
