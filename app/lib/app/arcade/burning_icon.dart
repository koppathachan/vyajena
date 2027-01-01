// app-ui: Icons on fire. The flames in an icon's box under Arcade Max: a small
// fire of its own for each icon, which shoots over the top now and then.
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'fire.dart';
import 'moving_background.dart';

/// The side of one square of an icon's fire.
const double iconFireCell = 2;

/// How many squares a flame may reach over the box.
const int iconFireOver = 5;

/// How long an icon burns low between two flares, in steps of the clock.
const int flareEvery = 50;

/// A fire [columns] wide and [rows] high, the rows over the box included.
class IconFire {
  IconFire({required this.columns, required this.rows, required int seed})
    : _random = math.Random(seed),
      _heat = Uint8List(columns * rows) {
    _next = 10 + _random.nextInt(flareEvery * 2);
    for (var i = 0; i < 2 * rows; i++) {
      _burn();
    }
  }

  final int columns;
  final int rows;
  final math.Random _random;
  final Uint8List _heat;
  late int _next;
  int _flare = 0;
  int? _seen;

  /// Whether it shoots up now.
  bool get flaring => _flare > 0;

  /// Burns on by one step if [step] is another than last time, however often an
  /// icon is painted.
  void goTo(int step) {
    if (step == _seen) return;
    _seen = step;
    if (_flare > 0) {
      _flare--;
    } else if (--_next <= 0) {
      _flare = 12 + _random.nextInt(8);
      _next = flareEvery + _random.nextInt(flareEvery * 3 ~/ 2);
    }
    _burn();
  }

  void _burn() {
    for (var x = 0; x < columns; x++) {
      _heat[(rows - 1) * columns + x] =
          (flaring ? 30 : 23) + _random.nextInt(6);
    }
    for (var y = 1; y < rows; y++) {
      for (var x = 0; x < columns; x++) {
        final to = (x + 1 - _random.nextInt(3)).clamp(0, columns - 1);
        final cooled = flaring
            ? _random.nextInt(4) == 0
                  ? 0
                  : 1
            : 1 + _random.nextInt(3).clamp(0, 1);
        _heat[(y - 1) * columns + to] = math.max(
          0,
          _heat[y * columns + x] - cooled,
        );
      }
    }
  }

  /// Which of [fireColors] the square has; null for none.
  int? colorAt(int column, int row) =>
      fireColorOf(_heat[row * columns + column]);

  /// How many squares from the bottom the flames reach.
  int get height {
    for (var row = 0; row < rows; row++) {
      for (var column = 0; column < columns; column++) {
        if (colorAt(column, row) != null) return rows - row;
      }
    }
    return 0;
  }
}

/// [child], the mark on an icon, over flames that rise from the bottom of its
/// box. [inset] is the width of the box's line.
class BurningIcon extends StatefulWidget {
  const BurningIcon({
    super.key,
    required this.size,
    required this.seed,
    required this.inset,
    required this.child,
  });

  final double size;
  final int seed;
  final double inset;
  final Widget child;

  @override
  State<BurningIcon> createState() => _BurningIconState();
}

class _BurningIconState extends State<BurningIcon> {
  late IconFire _fire = _light();

  IconFire _light() {
    final inside = widget.size - 2 * widget.inset;
    return IconFire(
      columns: math.max(1, (inside / iconFireCell).round()),
      rows: math.max(1, (inside / iconFireCell).round()) + iconFireOver,
      seed: widget.seed,
    );
  }

  @override
  void didUpdateWidget(BurningIcon old) {
    super.didUpdateWidget(old);
    if (old.size != widget.size ||
        old.seed != widget.seed ||
        old.inset != widget.inset) {
      _fire = _light();
    }
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: MayMove(
      builder: (context, moves) => CustomPaint(
        size: Size.square(widget.size),
        painter: IconFirePainter(
          fire: _fire,
          inset: widget.inset,
          clock: spriteClock,
          repaint: moves ? spriteClock : null,
        ),
        child: SizedBox.square(
          dimension: widget.size,
          child: Center(child: widget.child),
        ),
      ),
    ),
  );
}

class IconFirePainter extends CustomPainter {
  IconFirePainter({
    required this.fire,
    required this.inset,
    required this.clock,
    super.repaint,
  }) : moves = repaint != null;

  final IconFire fire;
  final double inset;
  final SpriteClock clock;
  final bool moves;

  @override
  void paint(Canvas canvas, Size size) {
    if (moves) fire.goTo(clock.steps);
    final squares = [for (final _ in fireColors) <double>[]];
    final top = size.height - inset - fire.rows * iconFireCell;
    for (var row = 0; row < fire.rows; row++) {
      for (var column = 0; column < fire.columns; column++) {
        final color = fire.colorAt(column, row);
        if (color == null) continue;
        squares[color]
          ..add(inset + (column + 0.5) * iconFireCell)
          ..add(top + (row + 0.5) * iconFireCell);
      }
    }
    for (final (i, points) in squares.indexed) {
      canvas.drawRawPoints(
        .points,
        Float32List.fromList(points),
        Paint()
          ..color = fireColors[i]
          ..strokeWidth = iconFireCell
          ..isAntiAlias = false,
      );
    }
  }

  @override
  bool shouldRepaint(IconFirePainter old) =>
      old.fire != fire || old.inset != inset || old.moves != moves;
}

/// The dark line around a mark that lies on flames, so it stays readable.
const List<Shadow> markOutline = [
  Shadow(color: _outline, offset: Offset(-2, -2)),
  Shadow(color: _outline, offset: Offset(0, -2)),
  Shadow(color: _outline, offset: Offset(2, -2)),
  Shadow(color: _outline, offset: Offset(-2, 0)),
  Shadow(color: _outline, offset: Offset(2, 0)),
  Shadow(color: _outline, offset: Offset(-2, 2)),
  Shadow(color: _outline, offset: Offset(0, 2)),
  Shadow(color: _outline, offset: Offset(2, 2)),
];
const Color _outline = Color(0xFF05071C);
