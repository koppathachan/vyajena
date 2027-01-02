// app-ui: Arcade buttons. The push buttons of a cabinet under Arcade Max: a
// round face in a black collar, in squares, that goes down under a finger.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'moving_background.dart';
import 'tokens.dart';

/// The side of one square of a button.
const double buttonCell = 2;

/// How long a button stays down at least, so a quick tap shows.
const Duration buttonPress = Duration(milliseconds: 120);

/// The colours of the buttons.
const Color yellowButton = Color(0xFFFFB81A);
const Color cyanButton = Color(0xFF35E0FF);
const Color greenButton = Color(0xFF3DFF6E);
const Color pinkButton = Color(0xFFFF8FE5);
const Color orangeButton = Color(0xFFFF8A1F);

/// The colour of a picture on a button.
const Color buttonInk = Color(0xFF1A0E00);

const Color _collar = Color(0xFF05071C);
const Color _rim = Color(0xFF3A4388);

/// A picture on a button, one `#` for each square.
enum PixelPicture {
  plus([
    '...##...',
    '...##...',
    '...##...',
    '########',
    '########',
    '...##...',
    '...##...',
    '...##...',
  ]),
  down([
    '...##...',
    '...##...',
    '...##...',
    '#..##..#',
    '##.##.##',
    '.######.',
    '..####..',
    '...##...',
  ]),
  invite([
    '..##.....',
    '.####..#.',
    '.####.###',
    '..##...#.',
    '.........',
    '.####....',
    '######...',
    '######...',
  ]),
  mail([
    '##########',
    '##......##',
    '#.##..##.#',
    '#...##...#',
    '#........#',
    '#........#',
    '##########',
  ]),
  people([
    '..##....#..',
    '.####..###.',
    '.####..###.',
    '..##....#..',
    '...........',
    '.####..###.',
    '######.####',
    '######.####',
  ]),
  remove([
    '..##.....',
    '.####....',
    '.####.###',
    '..##.....',
    '.........',
    '.####....',
    '######...',
    '######...',
  ]),
  shield([
    '#########',
    '#########',
    '####.####',
    '###...###',
    '####.####',
    '.#######.',
    '..#####..',
    '....#....',
  ]),
  chat([
    '#########',
    '#########',
    '#########',
    '#########',
    '#########',
    '..##.....',
    '..#......',
  ]),
  hash([
    '..#..#..',
    '..#..#..',
    '########',
    '..#..#..',
    '..#..#..',
    '########',
    '..#..#..',
    '..#..#..',
  ]),
  person([
    '..####..',
    '..####..',
    '..####..',
    '...##...',
    '.######.',
    '########',
    '########',
    '########',
  ]),
  play([
    '##......',
    '####....',
    '######..',
    '########',
    '########',
    '######..',
    '####....',
    '##......',
  ]),
  open([
    '...#####',
    '......##',
    '##...#.#',
    '#...#..#',
    '#..#...#',
    '#.......',
    '#.....#.',
    '#######.',
  ]);

  const PixelPicture(this.rows);

  final List<String> rows;
}

/// A push button [size] points wide with [picture] on it, over its [label] when
/// it has one. A [lit] one is down and glows.
class PushButton extends StatefulWidget {
  const PushButton({
    super.key,
    required this.picture,
    required this.color,
    required this.semanticLabel,
    required this.onPressed,
    this.size = 64,
    this.label,
    this.labelStyle,
    this.lit = false,
    this.selected,
    this.mark,
  });

  final PixelPicture picture;
  final Color color;
  final String semanticLabel;
  final VoidCallback? onPressed;
  final double size;
  final String? label;
  final TextStyle? labelStyle;
  final bool lit;

  /// Whether it is the chosen one of a row; null when there is no choice.
  final bool? selected;

  /// A small mark at the button's top right or bottom right corner.
  final Widget? mark;

  @override
  State<PushButton> createState() => _PushButtonState();
}

class _PushButtonState extends State<PushButton> {
  Timer? _up;
  bool _down = false;
  bool _focused = false;

  void _press(bool down) {
    _up?.cancel();
    if (down) {
      setState(() => _down = true);
    } else {
      _up = Timer(buttonPress, () => setState(() => _down = false));
    }
  }

  @override
  void dispose() {
    _up?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final label = widget.label;
    final face = SizedBox.square(
      dimension: widget.size,
      child: MayMove(
        builder: (context, moves) => CustomPaint(
          painter: PushButtonPainter(
            picture: widget.picture,
            color: widget.color,
            down: _down || widget.lit,
            lit: widget.lit,
            rim: _focused ? context.arcade.text : _rim,
            clock: spriteClock,
            repaint: moves && widget.lit ? spriteClock : null,
          ),
          child: switch (widget.mark) {
            final Widget mark => Align(
              alignment: Alignment.bottomRight,
              child: mark,
            ),
            null => null,
          },
        ),
      ),
    );
    return Semantics(
      container: true,
      button: true,
      enabled: widget.onPressed != null,
      selected: widget.selected,
      label: widget.semanticLabel,
      onTap: widget.onPressed,
      excludeSemantics: true,
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          onTap: widget.onPressed,
          onHighlightChanged: _press,
          onFocusChange: (focused) => setState(() => _focused = focused),
          splashFactory: NoSplash.splashFactory,
          overlayColor: const WidgetStatePropertyAll(Colors.transparent),
          child: label == null
              ? face
              : Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    face,
                    const SizedBox(height: 4),
                    Text(
                      label,
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: widget.labelStyle,
                    ),
                  ],
                ),
        ),
      ),
    );
  }
}

class PushButtonPainter extends CustomPainter {
  PushButtonPainter({
    required this.picture,
    required this.color,
    required this.down,
    required this.lit,
    required this.rim,
    required this.clock,
    super.repaint,
  }) : moves = repaint != null;

  final PixelPicture picture;
  final Color color;
  final bool down;
  final bool lit;
  final Color rim;
  final SpriteClock clock;
  final bool moves;

  static Color _dark(Color color, double by) =>
      Color.lerp(color, Colors.black, by)!;
  static Color _light(Color color, double by) =>
      Color.lerp(color, Colors.white, by)!;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..save()
      ..scale(buttonCell);
    final paint = Paint()..isAntiAlias = false;
    void square(num x, num y, Color color, [int wide = 1]) => canvas.drawRect(
      Rect.fromLTWH(x.roundToDouble(), y.roundToDouble(), wide.toDouble(), 1),
      paint..color = color,
    );
    void disc(int cx, int cy, int radius, Color color) {
      for (var y = -radius; y <= radius; y++) {
        final half = math.sqrt(radius * radius - y * y).round();
        if (half > 0) square(cx - half, cy + y, color, half * 2);
      }
    }

    final grid = (size.shortestSide / buttonCell).floor();
    final radius = (grid - 7) ~/ 2;
    final cx = grid ~/ 2;
    final cy = radius + 2;
    disc(cx, cy + 2, radius + 3, _collar);
    disc(cx, cy + 1, radius + 2, rim);
    disc(cx, cy + 1, radius + 1, _collar);
    if (!down) disc(cx, cy + 1, radius, _dark(color, 0.5));
    final face = cy + (down ? 1 : -2);
    // A slow lamp: one breath in about three seconds.
    final lamp = !lit
        ? 0.0
        : moves
        ? 0.5 + 0.4 * math.sin(clock.seconds * 2)
        : 0.5;
    if (lit) {
      disc(cx, face, radius + 4, color.withValues(alpha: 0.16 + 0.2 * lamp));
    }
    disc(cx, face, radius, _dark(color, 0.22));
    disc(cx, face - 1, radius - 1, _light(color, 0.45 * lamp));
    for (var a = 3.5; a < 4.9; a += 0.13) {
      square(
        cx + math.cos(a) * (radius - 3),
        face - 1 + math.sin(a) * (radius - 3),
        _light(color, 0.7),
      );
    }
    final rows = picture.rows;
    final left = (cx - rows.first.length / 2).round();
    final top = (face - 0.5 - rows.length / 2).round();
    for (final (y, row) in rows.indexed) {
      for (var x = 0; x < row.length; x++) {
        if (row[x] == '#') square(left + x, top + y, buttonInk);
      }
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(PushButtonPainter old) =>
      old.picture != picture ||
      old.color != color ||
      old.down != down ||
      old.lit != lit ||
      old.rim != rim ||
      old.moves != moves;
}

/// The round action over a page: a push button, or the theme's
/// floating button elsewhere.
class PageAction extends StatelessWidget {
  const PageAction({
    super.key,
    required this.icon,
    required this.picture,
    required this.tooltip,
    required this.onPressed,
    this.heroTag,
    this.small = false,
  });

  final IconData icon;
  final PixelPicture picture;
  final String tooltip;
  final VoidCallback onPressed;

  /// Sets it apart from another page's button that is on screen with it.
  final Object? heroTag;
  final bool small;

  @override
  Widget build(BuildContext context) {
    if (context.look.actions == ActionLook.pushButton) {
      return Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        child: PushButton(
          picture: picture,
          color: yellowButton,
          semanticLabel: tooltip,
          onPressed: onPressed,
          size: small ? 48 : 64,
        ),
      );
    }
    final tag = heroTag;
    final child = Icon(icon);
    if (small) {
      return FloatingActionButton.small(
        tooltip: tooltip,
        onPressed: onPressed,
        child: child,
      );
    }
    return tag == null
        ? FloatingActionButton(
            tooltip: tooltip,
            onPressed: onPressed,
            child: child,
          )
        : FloatingActionButton(
            heroTag: tag,
            tooltip: tooltip,
            onPressed: onPressed,
            child: child,
          );
  }
}
