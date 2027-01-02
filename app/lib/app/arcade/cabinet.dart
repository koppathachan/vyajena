// app-ui: Arcade look. The bars of a cabinet's
// screen, a strong colour for each person, and counters with two digits.
import 'package:flutter/material.dart';

import 'sketch.dart';
import 'tokens.dart';

/// How far apart the scan lines on a bar are.
const double scanLineGap = 3;

/// A top or bottom bar: faint scan lines over it, and a bottom bar's rule. Under
/// a top bar hangs the chain. Painted once; nothing in it moves.
class CabinetBarBorder extends ShapeBorder {
  const CabinetBarBorder({
    required this.color,
    required this.scan,
    required this.width,
    this.top = false,
  });

  final Color color;

  /// The scan lines' colour, faint enough to leave the text under it readable.
  final Color scan;
  final double width;

  /// Whether it has a rule on its top edge, as a bottom bar has.
  final bool top;

  @override
  EdgeInsetsGeometry get dimensions =>
      EdgeInsets.only(top: top ? width : 0);

  @override
  Path getInnerPath(Rect rect, {TextDirection? textDirection}) =>
      Path()..addRect(dimensions.resolve(textDirection).deflateRect(rect));

  @override
  Path getOuterPath(Rect rect, {TextDirection? textDirection}) =>
      Path()..addRect(rect);

  @override
  void paint(Canvas canvas, Rect rect, {TextDirection? textDirection}) {
    final lines = Paint()..color = scan;
    for (var y = rect.top; y < rect.bottom; y += scanLineGap) {
      canvas.drawRect(Rect.fromLTWH(rect.left, y, rect.width, 1), lines);
    }
    if (top) {
      canvas.drawRect(
        Rect.fromLTWH(rect.left, rect.top, rect.width, width),
        Paint()..color = color,
      );
    }
  }

  @override
  ShapeBorder scale(double t) =>
      CabinetBarBorder(color: color, scan: scan, width: width * t, top: top);

  @override
  bool operator ==(Object other) =>
      other is CabinetBarBorder &&
      other.color == color &&
      other.scan == scan &&
      other.width == width &&
      other.top == top;

  @override
  int get hashCode => Object.hash(color, scan, width, top);
}

/// The bar of a cabinet's screen in [t]'s colours.
CabinetBarBorder cabinetBar(ArcadeTokens t, {bool top = false}) =>
    CabinetBarBorder(
      color: t.border,
      scan: Colors.white.withValues(alpha: 0.08),
      width: t.lineWidth,
      top: top,
    );

/// The strong colour the pack gives the person named by [seed], the same one
/// every time; null in a pack without them.
Color? personColor(ArcadeTokens t, String seed) => switch (t.people) {
  final List<Color> people => people[sketchSeed(seed) % people.length],
  null => null,
};

/// A counter with at least the pack's digits, the plain number to a screen
/// reader.
class CountText extends StatelessWidget {
  const CountText(this.count, {super.key});

  final int count;

  @override
  Widget build(BuildContext context) {
    final shown = '$count'.padLeft(context.look.counterDigits, '0');
    return shown == '$count'
        ? Text(shown)
        : Text(shown, semanticsLabel: '$count');
  }
}
