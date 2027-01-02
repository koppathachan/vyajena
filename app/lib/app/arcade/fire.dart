// app-ui: Arcade fire. The flames behind Arcade Max's pages: heat that rises
// from the bottom edge over a coarse grid, drifts sideways and cools.
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'moving_background.dart';
import 'tokens.dart';

/// The side of one square of the fire.
const double fireCell = 3;

/// How many squares high the fire may reach.
const int fireRows = 70;

/// How often the fire moves.
const Duration fireStep = Duration(milliseconds: 80);

/// How strongly the fire shows behind a chat, whose texts lie in boxes.
const double chatFire = 0.7;

/// How strongly it shows behind the other pages, whose texts lie on it.
const double pageFire = 0.15;

/// The colours of the flames from their cool tips to the hot base.
const List<Color> fireColors = [
  Color(0xFF7A1408),
  Color(0xFFD9380F),
  Color(0xFFFF8A1F),
  Color(0xFFFFD23F),
];

/// The heat at which each of [fireColors] begins; below the first it is the page.
const List<int> _fireFrom = [7, 13, 24, 33];
const int _fireHeat = 36;

/// Which of [fireColors] a square with [heat] has; null for none.
int? fireColorOf(int heat) {
  final index = _fireFrom.lastIndexWhere((from) => heat >= from);
  return index < 0 ? null : index;
}

/// The one fire every page draws.
class Fire extends MovingBackground {
  Fire({math.Random? random})
    : _random = random ?? math.Random(),
      super(fireStep);

  math.Random _random;
  int _columns = 0;
  Uint8List _heat = Uint8List(0);

  int get columns => _columns;

  /// Lights a fire [width] wide, already burning, if it is not that wide yet.
  void fit(double width) {
    final columns = math.max(1, (width / fireCell).ceil());
    if (columns == _columns) return;
    _columns = columns;
    _heat = Uint8List(columns * fireRows)
      ..fillRange(columns * (fireRows - 1), columns * fireRows, _fireHeat);
    for (var i = 0; i < 90; i++) {
      advance();
    }
  }

  /// Lights it anew from [seed], the same each time (pictures in tests).
  @visibleForTesting
  void restart(int seed) {
    _random = math.Random(seed);
    _columns = 0;
  }

  @override
  void advance() {
    for (var y = 1; y < fireRows; y++) {
      for (var x = 0; x < _columns; x++) {
        final heat = _heat[y * _columns + x];
        final to = (x + 1 - _random.nextInt(3)).clamp(0, _columns - 1);
        final cooled = _random.nextInt(3) == 0 ? heat : heat - 1;
        _heat[(y - 1) * _columns + to] = math.max(0, cooled);
      }
    }
  }

  /// Which of [fireColors] the square in [column] and [row] has; null for none.
  int? colorAt(int column, int row) =>
      fireColorOf(_heat[row * _columns + column]);
}

final Fire fire = Fire();

/// The page colour with the fire on it, [strength] strong, behind [child]. Only
/// [child] under the other themes. It stands still under reduce motion and when
/// the user turned the moving background off.
class FireBackdrop extends StatelessWidget {
  const FireBackdrop({super.key, required this.strength, required this.child});

  final double strength;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    if (t.look.backdrop != BackdropLook.fire) return child;
    return Stack(
      fit: StackFit.passthrough,
      children: [
        Positioned.fill(
          child: RepaintBoundary(
            child: MayMove(
              builder: (context, moves) {
                fire.fit(MediaQuery.sizeOf(context).width);
                return CustomPaint(
                  painter: FirePainter(
                    fire: fire,
                    page: t.bg,
                    strength: strength,
                    repaint: moves ? fire : null,
                  ),
                );
              },
            ),
          ),
        ),
        child,
      ],
    );
  }
}

class FirePainter extends CustomPainter {
  FirePainter({
    required this.fire,
    required this.page,
    required this.strength,
    super.repaint,
  }) : moves = repaint != null,
       columns = fire.columns;

  final Fire fire;
  final Color page;
  final double strength;
  final bool moves;
  final int columns;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..clipRect(Offset.zero & size)
      ..drawColor(page, BlendMode.src);
    final squares = [for (final _ in fireColors) <double>[]];
    final top = size.height - fireRows * fireCell;
    for (var row = 0; row < fireRows; row++) {
      for (var column = 0; column < fire.columns; column++) {
        final color = fire.colorAt(column, row);
        if (color == null) continue;
        squares[color]
          ..add((column + 0.5) * fireCell)
          ..add(top + (row + 0.5) * fireCell);
      }
    }
    for (final (i, points) in squares.indexed) {
      canvas.drawRawPoints(
        .points,
        Float32List.fromList(points),
        Paint()
          ..color = fireColors[i].withValues(alpha: strength)
          ..strokeWidth = fireCell
          ..isAntiAlias = false,
      );
    }
  }

  @override
  bool shouldRepaint(FirePainter old) =>
      old.fire != fire ||
      old.page != page ||
      old.strength != strength ||
      old.moves != moves ||
      old.columns != columns;
}

/// [child], a text that lies on the page, on a plate in the card colour where a
/// strong fire may burn behind it; only [child] elsewhere.
class FirePlate extends StatelessWidget {
  const FirePlate({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => context.look.backdrop == BackdropLook.fire
      ? ColoredBox(
          color: context.arcade.card,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
            child: child,
          ),
        )
      : child;
}

/// [style] for a small text that lies on the page beside a picture of its own,
/// with a dark line round its letters where a strong fire may burn behind it;
/// [style] as it is elsewhere.
TextStyle? overFire(BuildContext context, TextStyle? style) =>
    context.look.backdrop == BackdropLook.fire
    ? style?.copyWith(shadows: _outline)
    : style;

const Color _outlineInk = Color(0xFF05071C);

/// A line one point wide round small letters.
const List<Shadow> _outline = [
  Shadow(color: _outlineInk, offset: Offset(-1, -1)),
  Shadow(color: _outlineInk, offset: Offset(0, -1)),
  Shadow(color: _outlineInk, offset: Offset(1, -1)),
  Shadow(color: _outlineInk, offset: Offset(-1, 0)),
  Shadow(color: _outlineInk, offset: Offset(1, 0)),
  Shadow(color: _outlineInk, offset: Offset(-1, 1)),
  Shadow(color: _outlineInk, offset: Offset(0, 1)),
  Shadow(color: _outlineInk, offset: Offset(1, 1)),
];
