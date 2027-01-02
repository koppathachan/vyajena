// app-ui: Arcade power ball. Sending a message under Arcade Max: a ball of fire
// charges at the send button, flies to the message's place and bursts there,
// and the message is shown.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'fire.dart';
import 'motion.dart';
import 'tokens.dart';

/// How long the whole shot takes unless the pack says otherwise.
const Duration powerBallDuration = Duration(milliseconds: 600);

/// When in the shot the ball leaves the button and when it lands.
const double powerBallFlies = 0.35;
const double powerBallLands = 0.72;

/// The side of one square of the ball.
const double _cell = 3;

/// [child], the tile of a message, hidden until the power ball shot from
/// [button] lands on it if it is [fresh] when first shown. Only [child] under
/// the other themes and under reduce motion. Screen readers have it at once.
class PowerBall extends StatefulWidget {
  const PowerBall({
    super.key,
    required this.fresh,
    required this.button,
    required this.child,
  });

  final bool fresh;

  /// The send button.
  final GlobalKey button;
  final Widget child;

  @override
  State<PowerBall> createState() => _PowerBallState();
}

class _PowerBallState extends State<PowerBall>
    with SingleTickerProviderStateMixin {
  AnimationController? _shot;
  OverlayEntry? _entry;
  bool _shown = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_shown) return;
    _shown = true;
    if (!widget.fresh || context.look.sent != SentLook.powerBall || reducedMotion(context)) {
      return;
    }
    final shot = _shot = AnimationController(
      vsync: this,
      duration: context.look.sentTime ?? powerBallDuration,
    );
    WidgetsBinding.instance.addPostFrameCallback((_) => _fire(shot));
  }

  void _fire(AnimationController shot) {
    if (!mounted) return;
    final overlay = Overlay.maybeOf(context);
    final space = overlay?.context.findRenderObject();
    final from = _center(widget.button.currentContext, space);
    if (overlay == null || from == null) {
      shot.value = 1;
      return;
    }
    // Followed between frames, where the layout can be read.
    var to = _center(_bubble(), space) ?? from;
    shot.addListener(() => to = _center(_bubble(), space) ?? to);
    final entry = _entry = OverlayEntry(
      builder: (_) => Positioned.fill(
        child: IgnorePointer(
          child: AnimatedBuilder(
            animation: shot,
            builder: (_, _) => CustomPaint(
              painter: PowerBallPainter(
                at: shot.value,
                from: from,
                to: to,
              ),
            ),
          ),
        ),
      ),
    );
    overlay.insert(entry);
    shot.forward().whenCompleteOrCancel(_remove);
  }

  /// The message's box in the tile, or the tile.
  BuildContext? _bubble() {
    if (!mounted) return null;
    BuildContext? box;
    void look(Element element) {
      if (box != null) return;
      if (element.widget is Card) {
        box = element;
      } else {
        element.visitChildren(look);
      }
    }

    context.visitChildElements(look);
    return box ?? context;
  }

  Offset? _center(BuildContext? of, RenderObject? space) {
    final box = of?.findRenderObject();
    if (box is! RenderBox || !box.attached || !box.hasSize) return null;
    if (space is! RenderBox || !space.attached) return null;
    return box.localToGlobal(box.size.center(Offset.zero), ancestor: space);
  }

  void _remove() {
    _entry?.remove();
    _entry?.dispose();
    _entry = null;
  }

  @override
  void dispose() {
    _shot?.dispose();
    _remove();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final shot = _shot;
    if (shot == null) return widget.child;
    return AnimatedBuilder(
      animation: shot,
      child: widget.child,
      builder: (context, child) => Opacity(
        opacity: shot.value < powerBallLands ? 0 : 1,
        alwaysIncludeSemantics: true,
        child: child,
      ),
    );
  }
}

/// The shot at moment [at] (0..1).
class PowerBallPainter extends CustomPainter {
  const PowerBallPainter({
    required this.at,
    required this.from,
    required this.to,
  });

  final double at;
  final Offset from;
  final Offset to;

  @override
  void paint(Canvas canvas, Size size) {
    if (at >= 1) return;
    // It charges over the button, not under the finger.
    final start = from - const Offset(0, 36);
    if (at < powerBallFlies) {
      final t = at / powerBallFlies;
      _ball(canvas, start, 1 + (t * 6).round());
      for (var i = 0; i < 8; i++) {
        final spark = Offset.fromDirection(
          i * math.pi / 4 + at * 14,
          (14 - 8 * t) * _cell,
        );
        _square(canvas, start + spark, 1, fireColors[2]);
      }
    } else if (at < powerBallLands) {
      final t = (at - powerBallFlies) / (powerBallLands - powerBallFlies);
      for (var i = 3; i >= 0; i--) {
        final behind = math.max(0.0, t - 0.08 * i);
        _ball(
          canvas,
          Offset.lerp(start, to, behind)!,
          6 - i,
          alpha: i == 0 ? 1 : 0.5 / i,
        );
      }
    } else {
      final t = (at - powerBallLands) / (1 - powerBallLands);
      for (var i = 0; i < 14; i++) {
        final spark = Offset.fromDirection(
          i * math.pi / 7,
          t * (10 + (i % 3) * 5) * _cell,
        );
        _square(
          canvas,
          to + Offset(spark.dx, spark.dy * 0.7),
          t < 0.5 ? 2 : 1,
          fireColors[1 + i % 3],
        );
      }
    }
  }

  void _square(Canvas canvas, Offset at, int cells, Color color) =>
      canvas.drawRect(
        Offset(
              (at.dx / _cell).round() * _cell,
              (at.dy / _cell).round() * _cell,
            ) &
            Size.square(cells * _cell),
        Paint()..color = color,
      );

  void _ball(Canvas canvas, Offset at, int radius, {double alpha = 1}) {
    final full = radius * radius;
    for (var y = -radius; y <= radius; y++) {
      for (var x = -radius; x <= radius; x++) {
        final d = x * x + y * y;
        if (d > full) continue;
        final color = d < full * 0.3
            ? fireColors[3]
            : d < full * 0.65
            ? fireColors[2]
            : fireColors[1];
        _square(
          canvas,
          at + Offset(x * _cell, y * _cell),
          1,
          color.withValues(alpha: alpha),
        );
      }
    }
  }

  @override
  bool shouldRepaint(PowerBallPainter old) =>
      old.at != at || old.from != from || old.to != to;
}
