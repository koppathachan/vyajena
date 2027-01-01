// app-ui: Arcade look. What only Arcade Max draws: the bars of a cabinet's
// screen, a strong colour for each person, and counters with two digits.
import 'package:flutter/material.dart';

import 'sketch.dart';
import 'tokens.dart';

/// How far apart the scan lines on a bar are.
const double scanLineGap = 3;

/// The edge of a top or bottom bar: faint scan lines over the bar, and its rule,
/// a double one under a top bar. Painted once; nothing in it moves.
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

  /// A bottom bar's single rule on its top edge, in place of the double one.
  final bool top;

  /// The space the rule takes: two lines and the gap between them, or one.
  double get _rule => top ? width : width * 3;

  @override
  EdgeInsetsGeometry get dimensions =>
      EdgeInsets.only(top: top ? _rule : 0, bottom: top ? 0 : _rule);

  @override
  Path getInnerPath(Rect rect, {TextDirection? textDirection}) =>
      Path()..addRect(dimensions.resolve(textDirection).deflateRect(rect));

  @override
  Path getOuterPath(Rect rect, {TextDirection? textDirection}) =>
      Path()..addRect(rect);

  @override
  void paint(Canvas canvas, Rect rect, {TextDirection? textDirection}) {
    final lines = Paint()..color = scan;
    for (var y = rect.top; y < rect.bottom - _rule; y += scanLineGap) {
      canvas.drawRect(Rect.fromLTWH(rect.left, y, rect.width, 1), lines);
    }
    final rule = Paint()..color = color;
    void line(double y) =>
        canvas.drawRect(Rect.fromLTWH(rect.left, y, rect.width, width), rule);
    if (top) {
      line(rect.top);
    } else {
      line(rect.bottom - _rule);
      line(rect.bottom - width);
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

/// The bar edge of Arcade Max in [t]'s colours.
CabinetBarBorder cabinetBar(ArcadeTokens t, {bool top = false}) =>
    CabinetBarBorder(
      color: t.border,
      scan: t.brightness == Brightness.dark
          ? Colors.white.withValues(alpha: 0.08)
          : t.border.withValues(alpha: 0.07),
      width: t.lineWidth,
      top: top,
    );

/// The strong colour Arcade Max gives the person named by [seed], the same one
/// every time; null in the other themes.
Color? personColor(ArcadeTokens t, String seed) => switch (t.people) {
  final List<Color> people => people[sketchSeed(seed) % people.length],
  null => null,
};

/// A counter: at least two digits under Arcade Max, the plain number to a
/// screen reader.
class CountText extends StatelessWidget {
  const CountText(this.count, {super.key});

  final int count;

  @override
  Widget build(BuildContext context) => context.arcade.cabinet
      ? Text('$count'.padLeft(2, '0'), semanticsLabel: '$count')
      : Text('$count');
}
