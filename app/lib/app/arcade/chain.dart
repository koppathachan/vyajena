// app-ui: Arcade chain. The glowing chain under Arcade Max's top bars: it hangs
// from a peg at each side in one slight sag, rocks in the wind, and a light runs
// along it.
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'fire.dart';
import 'moving_background.dart';
import 'tokens.dart';

/// The side of one square of the chain.
const double chainCell = 2;

/// How far the middle hangs below the pegs, in squares.
const double chainSag = 6;

/// How high a link is, in squares.
const int linkHeight = 7;

/// How far above the lower edge of the bar the pegs begin.
const double chainAbove = 20;

/// The height of Arcade Max's top bar: a title and the user under it, above the
/// chain.
const double chainBarHeight = 88;

/// Under Arcade Max, the room a list leaves above its first row, clear of the
/// chain; null (a list's own padding) elsewhere.
EdgeInsets? underChain(BuildContext context) =>
    context.arcade.cabinet ? const EdgeInsets.only(top: 8) : null;

/// A link seen from the front: `h` is lit, `#` is not.
const List<String> _link = [
  '.hhhhhhhh.',
  'hhh....hhh',
  'hh......hh',
  '##......##',
  '##......##',
  '###....###',
  '.########.',
];

/// From one front link to the next; a link seen from the side joins them.
const int _period = 17;
const int _sideFrom = 8;
const int _sideWidth = 11;

/// What moves the chain.
class Wind extends MovingBackground {
  Wind() : super(fireStep);

  @override
  void advance() {}
}

final Wind wind = Wind();

/// How hard the wind blows after [seconds], from -1 to 1: two slow waves that do
/// not repeat together.
double windAt(double seconds) =>
    0.7 * math.sin(seconds * 1.3) + 0.3 * math.sin(seconds * 2.1 + 1);

/// Where the chain hangs at [u] (0..1) along it, in squares under its pegs, with
/// the wind blowing [blow] hard: the belly swings to the side and lifts a
/// little, the ends stay on their pegs.
double chainDrop(double u, double blow) {
  final v = (u - 0.06 * blow * math.sin(math.pi * u)).clamp(0.0, 1.0);
  return chainSag * (1 + 0.15 * blow) * 4 * v * (1 - v);
}

/// The chain at the lower edge of a top bar under Arcade Max; nothing under the
/// other themes. It hangs still under reduce motion and when the user turned
/// the moving background off.
class HeaderChain extends StatelessWidget {
  const HeaderChain({super.key});

  @override
  Widget build(BuildContext context) => context.arcade.cabinet
      ? MayMove(
          builder: (context, moves) => RepaintBoundary(
            child: CustomPaint(
              size: Size.infinite,
              painter: ChainPainter(wind: wind, repaint: moves ? wind : null),
            ),
          ),
        )
      : const SizedBox.shrink();
}

class ChainPainter extends CustomPainter {
  ChainPainter({required this.wind, super.repaint}) : moves = repaint != null;

  final Wind wind;
  final bool moves;

  /// What the straight chain has in column [x] and row [y]: `.` nothing, `h` lit
  /// or `#` not.
  static String _square(int x, int y) {
    final at = x % _period;
    final side = at >= _sideFrom ? at - _sideFrom : at + _period - _sideFrom;
    if (side < _sideWidth) {
      final end = side == 0 || side == _sideWidth - 1;
      if (y == 3) return 'h';
      if (y == 2 && !end) return 'h';
      if (y == 4 && !end) return '#';
    }
    return at < _link[y].length ? _link[y][at] : '.';
  }

  @override
  void paint(Canvas canvas, Size size) {
    final columns = (size.width / chainCell).ceil();
    final blow = moves ? windAt(wind.elapsed.inMilliseconds / 1000) : 0.0;
    final top = size.height - chainAbove;
    final light =
        wind.elapsed.inMilliseconds ~/
            fireStep.inMilliseconds *
            2 %
            (columns + 80) -
        40;
    final dark = <double>[], lit = <double>[], bright = <double>[];
    final glow = Path();
    for (var x = 0; x < columns; x++) {
      final u = x / columns;
      final drop = chainDrop(u, blow).round();
      final along = (x - 4 * blow * math.sin(math.pi * u)).round();
      final near = moves && (x - light).abs() < 14;
      final left = (x + 0.5) * chainCell;
      for (var y = 0; y < linkHeight; y++) {
        final square = _square(along, y);
        if (square == '.') continue;
        (square == 'h'
              ? (near ? bright : lit)
              : near
              ? lit
              : dark)
          ..add(left)
          ..add(top + (y + drop + 0.5) * chainCell);
      }
      final middle = top + (drop + linkHeight / 2) * chainCell;
      x == 0 ? glow.moveTo(0, middle) : glow.lineTo(left, middle);
    }
    canvas.drawPath(
      glow,
      Paint()
        ..color = fireColors[2].withValues(alpha: 0.5)
        ..style = PaintingStyle.stroke
        ..strokeWidth = linkHeight * chainCell
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 5),
    );
    for (final (points, color) in [
      (dark, fireColors[2]),
      (lit, fireColors[3]),
      (bright, const Color(0xFFFFF6E0)),
    ]) {
      canvas.drawRawPoints(
        .points,
        Float32List.fromList(points),
        Paint()
          ..color = color
          ..strokeWidth = chainCell
          ..isAntiAlias = false,
      );
    }
    for (final x in [0.0, size.width - 4 * chainCell]) {
      canvas
        ..drawRect(
          Rect.fromLTWH(x, top + chainCell, 4 * chainCell, 5 * chainCell),
          Paint()..color = fireColors[3],
        )
        ..drawRect(
          Rect.fromLTWH(
            x + chainCell,
            top + 3 * chainCell,
            2 * chainCell,
            chainCell,
          ),
          Paint()..color = fireColors[0],
        );
    }
  }

  @override
  bool shouldRepaint(ChainPainter old) =>
      old.wind != wind || old.moves != moves;
}
