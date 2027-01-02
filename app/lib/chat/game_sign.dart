// app-ui: Hanging game sign. What a game going on in a chat is shown as above
// the chat, in the part the pack chooses: a chip, or a sign that hangs from the
// chain under the top bar and sways with it.
import 'package:flutter/material.dart';

import '../app/arcade/chain.dart';
import '../app/arcade/moving_background.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';

/// The side of one square of the links a sign hangs from.
const double signCell = 2;

/// How far a sign hangs under the chain.
const double signDrop = 14;

/// How far a sign sways to each side, in points.
const double signSway = 4;

/// The widest text of a sign; a longer one is cut.
const double _widestText = 220;

/// One game in the pinned bar: its [icon] and [label], lit while it is this
/// user's turn. [keyed] finds it in either look.
class GameEntry extends StatelessWidget {
  const GameEntry({
    super.key,
    required this.keyed,
    required this.icon,
    required this.label,
    required this.onPressed,
    this.lit = false,
  });

  final Key keyed;
  final IconData icon;
  final String label;
  final bool lit;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    if (context.look.games == GamesLook.hangingSign) {
      return HangingSign(
        key: keyed,
        icon: icon,
        label: label,
        lit: lit,
        onPressed: onPressed,
      );
    }
    final scheme = Theme.of(context).colorScheme;
    return ActionChip(
      key: keyed,
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      labelPadding: const EdgeInsets.symmetric(horizontal: 2),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      avatar: Icon(
        icon,
        size: 15,
        color: lit ? scheme.onPrimary : scheme.primary,
      ),
      backgroundColor: lit ? scheme.primary : null,
      labelStyle: asTyped(
        context,
        Theme.of(
          context,
        ).textTheme.labelMedium?.copyWith(color: lit ? scheme.onPrimary : null),
      ),
      label: Text(label),
      onPressed: onPressed,
    );
  }
}

/// A sign on two links under the chain of the top bar. With [onRemoved] it
/// ends in a button that takes it away, named [removeTooltip].
class HangingSign extends StatelessWidget {
  const HangingSign({
    super.key,
    required this.icon,
    required this.label,
    this.lit = false,
    this.onPressed,
    this.onRemoved,
    this.removeTooltip,
  });

  final IconData icon;
  final String label;
  final bool lit;
  final VoidCallback? onPressed;
  final VoidCallback? onRemoved;
  final String? removeTooltip;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final ink = lit ? t.onButton : t.text;
    final board = Semantics(
      button: onPressed != null,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onPressed,
        child: CustomPaint(
          painter: _LinksPainter(t.border),
          child: Padding(
            padding: const EdgeInsets.only(top: signDrop),
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: lit ? t.button : t.card,
                border: Border.all(
                  color: lit ? t.text : t.border,
                  width: signCell,
                ),
              ),
              child: Padding(
                padding: EdgeInsets.only(
                  left: 12,
                  right: onRemoved == null ? 12 : 0,
                ),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(minHeight: 36),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(icon, size: 16, color: ink),
                      const SizedBox(width: 8),
                      ConstrainedBox(
                        constraints: const BoxConstraints(
                          maxWidth: _widestText,
                        ),
                        child: Text(
                          label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: asTyped(
                            context,
                            Theme.of(
                              context,
                            ).textTheme.labelLarge?.copyWith(color: ink),
                          ),
                        ),
                      ),
                      if (onRemoved != null)
                        IconButton(
                          icon: const Icon(Icons.close),
                          iconSize: 16,
                          color: ink,
                          tooltip: removeTooltip,
                          onPressed: onRemoved,
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    return MayMove(
      builder: (context, moves) => moves
          ? ListenableBuilder(
              listenable: wind,
              child: board,
              builder: (context, child) => Transform.translate(
                offset: Offset(signSwayAt(wind.elapsed), 0),
                child: child,
              ),
            )
          : board,
    );
  }
}

/// How far to the side a sign hangs [elapsed] into the wind, in whole squares.
double signSwayAt(Duration elapsed) =>
    (windAt(elapsed.inMilliseconds / 1000) * signSway / signCell)
        .roundToDouble() *
    signCell;

class _LinksPainter extends CustomPainter {
  const _LinksPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = signCell
      ..isAntiAlias = false;
    const link = 4 * signCell;
    for (final part in [0.2, 0.8]) {
      final left = (size.width * part / signCell).round() * signCell - link / 2;
      for (var bottom = signDrop; bottom > -link; bottom -= link - signCell) {
        canvas.drawRect(
          Rect.fromLTWH(left, bottom - link, link, link).deflate(signCell / 2),
          paint,
        );
      }
    }
  }

  @override
  bool shouldRepaint(_LinksPainter old) => old.color != color;
}
