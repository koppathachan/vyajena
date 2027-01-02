// app-ui: Hand-drawn lines (change arcade-restyle, owner review 2). Every box
// and line is drawn as if by hand: corners a couple of pixels off true, edges
// slightly bowed, each stroke drawn twice like a pen going over it and pressed
// harder in some places than in others. The wobble
// comes from a seed, so a box keeps its shape on every repaint; boxes of
// different sizes (or seeds) get different shapes, so nothing lines up.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'tokens.dart';

/// How far a corner may sit off true.
const double sketchCorner = 2;

/// How much lower one end of a rule may sit than the other.
const double sketchTilt = 3;

/// How far an edge may bow sideways.
const double sketchBow = 1.2;

/// A small deterministic random source (an LCG), so a seed always draws the
/// same wobble.
class SketchRandom {
  SketchRandom(int seed) : _s = seed & 0x7fffffff {
    next();
  }

  int _s;

  /// The next value in [0, 1).
  double next() {
    _s = (_s * 1103515245 + 12345) & 0x7fffffff;
    return _s / 0x80000000;
  }

  /// The next value in [-a, a].
  double range(double a) => (next() * 2 - 1) * a;
}

/// A stable seed for [text] (Dart's String.hashCode is stable within a run,
/// but this is stable across runs too).
int sketchSeed(String text) {
  var h = 0x811c9dc5;
  for (final c in text.codeUnits) {
    h = ((h ^ c) * 0x01000193) & 0x7fffffff;
  }
  return h;
}

/// [seed] mixed with [size], so two boxes with one seed but different sizes
/// still differ.
int _mix(int seed, Size size) =>
    (seed * 31 + size.width.round() * 131 + size.height.round() * 7919) &
    0x7fffffff;

/// The four corners of [rect] (top-left, top-right, bottom-right, bottom-left),
/// each moved by up to [corner] px.
List<Offset> sketchCorners(
  Rect rect,
  int seed, {
  double corner = sketchCorner,
}) {
  final r = SketchRandom(_mix(seed, rect.size));
  // Small boxes wobble less, so a 10px pill is not a rhombus.
  final c = math.min(corner, rect.shortestSide / 8);
  return [
    rect.topLeft + Offset(r.range(c), r.range(c)),
    rect.topRight + Offset(r.range(c), r.range(c)),
    rect.bottomRight + Offset(r.range(c), r.range(c)),
    rect.bottomLeft + Offset(r.range(c), r.range(c)),
  ];
}

/// The sideways unit normal of the segment [a]→[b].
Offset _normal(Offset a, Offset b) {
  final d = b - a;
  final len = d.distance;
  return len == 0 ? Offset.zero : Offset(-d.dy / len, d.dx / len);
}

/// The closed, slightly bowed outline of [rect]: the shape a box fills and
/// clips to.
Path sketchOutline(Rect rect, int seed, {double corner = sketchCorner}) {
  if (rect.isEmpty) return Path()..addRect(rect);
  final p = sketchCorners(rect, seed, corner: corner);
  final r = SketchRandom(_mix(seed ^ 0x5bd1e995, rect.size));
  // A straight theme (corner 0) has straight edges too.
  final bow = corner == 0 ? 0.0 : math.min(sketchBow, rect.shortestSide / 12);
  final path = Path()..moveTo(p[0].dx, p[0].dy);
  for (var i = 0; i < 4; i++) {
    final a = p[i];
    final b = p[(i + 1) % 4];
    final mid = Offset.lerp(a, b, 0.5)! + _normal(a, b) * r.range(bow);
    path.quadraticBezierTo(mid.dx, mid.dy, b.dx, b.dy);
  }
  return path..close();
}

/// How much thinner or thicker than its width a stroke gets along the way.
const double sketchPressure = 0.55;

/// Adds a hand-drawn stroke from [a] to [b] to [path], as the area it inks: a
/// cubic whose two control points are pushed sideways, with ends that overshoot
/// or fall short by up to [overshoot] px, [width] wide on average and up to
/// [sketchPressure] thinner or thicker.
void addSketchLine(
  Path path,
  Offset a,
  Offset b,
  SketchRandom r, {
  required double width,
  double bow = sketchBow,
  double overshoot = 1.5,
}) {
  final d = b - a;
  final len = d.distance;
  if (len == 0) return;
  final along = d / len;
  final n = _normal(a, b);
  // Long lines bow a little more, as a hand does.
  final b2 = bow * (0.6 + math.min(len, 300) / 300);
  final start = a - along * r.range(overshoot) + n * r.range(0.6);
  final end = b + along * r.range(overshoot) + n * r.range(0.6);
  final c1 = Offset.lerp(start, end, 0.3 + r.range(0.08))! + n * r.range(b2);
  final c2 = Offset.lerp(start, end, 0.7 + r.range(0.08))! + n * r.range(b2);
  // Two slow waves, so no stretch of the line repeats.
  final waves = [
    for (final length in [170.0, 61.0])
      (
        turns: 2 * math.pi * (0.5 + len / length),
        phase: r.next() * 2 * math.pi,
      ),
  ];
  final steps = (len / 8).ceil().clamp(4, 64);
  final left = <Offset>[];
  final right = <Offset>[];
  for (var i = 0; i <= steps; i++) {
    final t = i / steps;
    final u = 1 - t;
    final at =
        start * (u * u * u) +
        c1 * (3 * u * u * t) +
        c2 * (3 * u * t * t) +
        end * (t * t * t);
    final press =
        0.65 * math.sin(waves[0].turns * t + waves[0].phase) +
        0.35 * math.sin(waves[1].turns * t + waves[1].phase);
    final half = n * (width / 2 * (1 + sketchPressure * press));
    left.add(at + half);
    right.add(at - half);
  }
  path.addPolygon([...left, ...right.reversed], true);
}

/// Strokes a hand-drawn polyline through [points] (closed when [closed]) with
/// [color] at about [width]: two passes with different wobble and pressure, the
/// first a little thinner than [width], the second thinner still.
void paintSketchStroke(
  Canvas canvas,
  List<Offset> points,
  int seed, {
  required Color color,
  required double width,
  bool closed = false,
  double rough = sketchCorner,
}) {
  if (width <= 0 || points.length < 2) return;
  final segments = closed ? points.length : points.length - 1;
  if (rough == 0) {
    // A straight theme: one ruled stroke.
    final path = Path()..addPolygon(points, closed);
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = width
        ..strokeJoin = StrokeJoin.miter,
    );
    return;
  }
  for (final (pass, w) in [(0, width * 0.9), (1, width * 0.55)]) {
    final r = SketchRandom(seed * 7 + pass * 104729 + 1);
    final path = Path();
    for (var i = 0; i < segments; i++) {
      addSketchLine(
        path,
        points[i],
        points[(i + 1) % points.length],
        r,
        width: w,
      );
    }
    canvas.drawPath(path, Paint()..color = color);
  }
}

/// Strokes the hand-drawn outline of [rect].
void paintSketchBox(
  Canvas canvas,
  Rect rect,
  int seed, {
  required Color color,
  required double width,
  double corner = sketchCorner,
}) => paintSketchStroke(
  canvas,
  sketchCorners(rect, seed, corner: corner),
  _mix(seed, rect.size),
  color: color,
  width: width,
  closed: true,
  rough: corner,
);

/// A hand-drawn horizontal rule, for where a [Divider] would go.
class SketchDivider extends StatelessWidget {
  const SketchDivider({
    super.key,
    this.seed = 0,
    this.color,
    this.thickness,
    this.height = 12,
    this.indent = 0,
  });

  final int seed;
  final Color? color;
  final double? thickness;
  final double height;
  final double indent;

  @override
  Widget build(BuildContext context) => SizedBox(
    height: height,
    width: double.infinity,
    // A theme without lines keeps the space only.
    child: !context.look.boxes.drawsLines
        ? null
        : CustomPaint(
            painter: _LinePainter(
              rough: context.arcade.rough,
              seed: seed,
              color: color ?? Theme.of(context).colorScheme.outline,
              width: thickness ?? context.arcade.lineWidth,
              indent: indent,
            ),
          ),
  );
}

/// A hand-drawn vertical rule, for where a [VerticalDivider] would go: [width]
/// of space with the line in its middle.
class SketchVerticalDivider extends StatelessWidget {
  const SketchVerticalDivider({super.key, this.seed = 0, this.width = 1});

  final int seed;
  final double width;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: width,
    height: double.infinity,
    child: !context.look.boxes.drawsLines
        ? null
        : CustomPaint(
            painter: _LinePainter(
              rough: context.arcade.rough,
              seed: seed,
              color: Theme.of(context).colorScheme.outline,
              width: context.arcade.lineWidth,
              indent: 0,
              vertical: true,
            ),
          ),
  );
}

/// How far the two ends of a hand-drawn rule are moved off its place: one up to [sketchTilt] px off
/// the other, and never quite level. Stable for a [seed]; level when [rough] is 0.
(double, double) sketchSlope(int seed, double rough) {
  if (rough == 0) return (0, 0);
  final r = SketchRandom(seed * 7919 + 3);
  final drop = (0.5 + r.next() / 2) * sketchTilt;
  return r.next() < 0.5 ? (0, drop) : (drop, 0);
}

class _LinePainter extends CustomPainter {
  _LinePainter({
    required this.rough,
    required this.seed,
    required this.color,
    required this.width,
    required this.indent,
    this.vertical = false,
  });

  final double rough;
  final int seed;
  final Color color;
  final double width;
  final double indent;
  final bool vertical;

  @override
  void paint(Canvas canvas, Size size) {
    // Tilted about its middle, which keeps its place.
    final (from, to) = sketchSlope(seed, rough);
    final x = size.width / 2 - (from + to) / 2;
    final y = size.height / 2 - (from + to) / 2;
    paintSketchStroke(
      canvas,
      vertical
          ? [Offset(x + from, indent), Offset(x + to, size.height - indent)]
          : [Offset(indent, y + from), Offset(size.width - indent, y + to)],
      seed * 31 + (vertical ? size.height : size.width).round(),
      color: color,
      width: width,
      rough: rough,
    );
  }

  @override
  bool shouldRepaint(_LinePainter old) =>
      old.rough != rough ||
      old.seed != seed ||
      old.color != color ||
      old.width != width ||
      old.indent != indent ||
      old.vertical != vertical;
}

/// [child] set a little askew: turned by up to [degrees] and shifted by up to
/// [shift] px, both from [seed], so a row of tiles never lines up exactly.
/// Straight under a theme that sets nothing askew (app-ui: Irregular boxes).
class Askew extends StatelessWidget {
  const Askew({
    super.key,
    required this.seed,
    this.degrees = 2,
    this.shift = 1.5,
    required this.child,
  });

  final int seed;
  final double degrees;
  final double shift;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (!context.look.askew) return child;
    final r = SketchRandom(seed * 2654435761);
    final angle = r.range(degrees) * math.pi / 180;
    final offset = Offset(r.range(shift), r.range(shift));
    return Transform.translate(
      offset: offset,
      child: Transform.rotate(angle: angle, child: child),
    );
  }
}
