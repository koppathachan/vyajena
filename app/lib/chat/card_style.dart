// theme-packs: Screens ask for parts, not themes. How a card is drawn (app-ui:
// Cartridge card): the body of its two sides, and the texts on them, for each
// `CardLook`.
import 'package:flutter/material.dart';

import '../app/arcade/tokens.dart';
import '../app/theme.dart';

/// A card's width, and its least height.
const double cardWidth = 240;
const double _minHeight = 308;

/// The distance of the ruled lines a note is written on.
const double cardRuledLine = 28;

@immutable
class CardStyle {
  const CardStyle._({
    required this.caption,
    required this.note,
    required this.host,
    required this.heading,
    required this.sender,
    required this.printed,
    required this.cursor,
    required this.empty,
    required this.rule,
    required this.slant,
    this.frame,
  });

  factory CardStyle.of(BuildContext context) => switch (context.look.card) {
    CardLook.polaroid => _polaroid,
    CardLook.cartridge => CardStyle._cartridge(context.arcade),
  };

  factory CardStyle._cartridge(ArcadeTokens t) => CardStyle._(
    caption: _pixel(11, 18, t.heading),
    note: _plain(15, cardRuledLine, t.text),
    host: _plain(12, 16, t.muted),
    heading: _pixel(8, 14, t.heading),
    sender: _pixel(9, 18, t.mention),
    printed: t.muted,
    cursor: t.heading,
    empty: t.bg,
    rule: t.border,
    slant: 0,
    frame: t.heading,
  );

  static final CardStyle _polaroid = CardStyle._(
    caption: _hand(24, 26, 600, const Color(0xFF1A1A1A)),
    note: _hand(21, cardRuledLine, 500, const Color(0xFF1A1A1A)),
    host: const TextStyle(fontSize: 13, color: Color(0xFF5B5480)),
    heading: const TextStyle(fontSize: 13, color: Color(0xFF1E3A6B)),
    sender: _hand(22, 24, 600, const Color(0xFF534AB7)),
    printed: const Color(0xFF5B5480),
    cursor: const Color(0xFF534AB7),
    empty: const Color(0xFFD9D3BF),
    rule: const Color(0xFF26215C),
    slant: 1,
  );

  /// How a caption is written on the front, and a note on the back, on its
  /// ruled lines.
  final TextStyle caption;
  final TextStyle note;

  /// The link's host, the top line of the back, and who sent the card.
  final TextStyle host;
  final TextStyle heading;
  final TextStyle sender;

  /// Sets hints and defaults apart from what someone wrote.
  final Color printed;
  final Color cursor;

  /// What shows where a picture is missing.
  final Color empty;

  /// The line under the top of the back.
  final Color rule;

  /// 1 for a card that lies at its own tilt, 0 for an upright one.
  final double slant;

  /// The line round the picture, if it has one.
  final Color? frame;
}

TextStyle _hand(double size, double line, double weight, Color color) =>
    TextStyle(
      fontFamily: handFont,
      fontSize: size,
      height: line / size,
      fontVariations: [FontVariation('wght', weight)],
      color: color,
    );

TextStyle _pixel(double size, double line, Color color) => TextStyle(
  fontFamily: pixelFont,
  fontFamilyFallback: bodyFontFallback,
  fontSize: size,
  height: line / size,
  color: color,
);

TextStyle _plain(double size, double line, Color color) => TextStyle(
  fontFamily: bodyFont,
  fontFamilyFallback: bodyFontFallback,
  fontSize: size,
  height: line / size,
  color: color,
);

/// The body of either side, with [child] on it.
class CardBody extends StatelessWidget {
  const CardBody({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: const BoxConstraints.tightFor(
      width: cardWidth,
    ).copyWith(minHeight: _minHeight),
    child: switch (context.look.card) {
      CardLook.polaroid => DecoratedBox(
        decoration: _paper,
        child: Padding(padding: const EdgeInsets.all(14), child: child),
      ),
      CardLook.cartridge => CustomPaint(
        painter: CartridgePainter(context.arcade),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(18, 34, 18, 24),
          child: child,
        ),
      ),
    },
  );
}

final BoxDecoration _paper = BoxDecoration(
  color: const Color(0xFFFBF8EC),
  borderRadius: BorderRadius.circular(2),
  boxShadow: const [
    BoxShadow(
      color: Color(0x33000000),
      offset: Offset(0, 8),
      blurRadius: 16,
    ),
    BoxShadow(
      color: Color(0x33000000),
      offset: Offset(0, 2),
      blurRadius: 5,
    ),
  ],
);

/// A game cartridge in squares: a grip at the top, a label in the card colour,
/// and gold contacts at a narrower foot.
class CartridgePainter extends CustomPainter {
  const CartridgePainter(this.t);

  final ArcadeTokens t;

  static const _shell = Color(0xFF3A4388);
  static const _light = Color(0xFF5F6BC0);
  static const _dark = Color(0xFF232A62);
  static const _foot = 14.0;

  @override
  void paint(Canvas canvas, Size size) {
    final Size(:width, :height) = size;
    final paint = Paint()..isAntiAlias = false;
    void box(double left, double top, double right, double bottom, Color color) =>
        canvas.drawRect(
          Rect.fromLTRB(left, top, right, bottom),
          paint..color = color,
        );
    void shape(double inset, Color color) {
      for (final (side, top, bottom) in [
        (8.0, 0.0, 4 + inset),
        (4.0, 4.0, 8 + inset),
        (0.0, 8.0, height - _foot - inset),
        (_foot, height - _foot - 2 * inset, height - inset),
      ]) {
        box(side + inset, top + inset, width - side - inset, bottom, color);
      }
    }

    shape(0, t.border);
    shape(2, _shell);
    box(4, 10, 6, height - 18, _light);
    box(width - 6, 10, width - 4, height - 18, _dark);
    for (var y = 9.0; y < 24; y += 5) {
      box(60, y, width - 60, y + 2, _dark);
      box(60, y + 2, width - 60, y + 3, _light);
    }
    box(10, 27, width - 10, height - 19, _dark);
    box(12, 29, width - 12, height - 21, t.card);
    for (var x = 24.0; x < width - 26; x += 10) {
      box(x, height - 11, x + 6, height - 3, t.button);
    }
  }

  @override
  bool shouldRepaint(CartridgePainter old) => old.t != t;
}
