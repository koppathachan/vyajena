// app-ui: Bouncy Balls look and Bouncy Balls motion. The balls that drift
// behind every page, the glossy ball an avatar is drawn as, and the drop, hop
// and bounce of a ball. All of it stands still under reduce motion, and none
// of it is used by the other themes.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'motion.dart';
import 'sketch.dart';
import 'tokens.dart';

/// The four ball colours: pink, blue, yellow, green.
const List<Color> ballColors = [
  Color(0xFFFF5C8A),
  Color(0xFF4AA8FF),
  Color(0xFFFFD23F),
  Color(0xFF3ECF8E),
];

/// The ink of a letter or icon on a ball.
const Color ballInk = Color(0xFF221A2B);

/// The height of a page's top bar.
const double ballTopBarHeight = 40;

/// The height of a chat row with one line under its name, and its ball's
/// radius.
const double ballRowHeight = 50;
const double ballRowRadius = 19;

/// How strongly the background balls show over the page.
double ballOpacity(Brightness brightness) =>
    brightness == Brightness.dark ? 0.17 : 0.34;

/// How fast a background ball moves, in points a second.
const double ballSpeed = 17;

/// How often the background balls move.
const Duration ballStep = Duration(milliseconds: 33);

/// One background ball.
class DriftingBall {
  DriftingBall(this.color, this.radius, this.center, double heading)
    : velocity = Offset.fromDirection(heading, ballSpeed);

  final Color color;
  final double radius;
  Offset center;
  Offset velocity;
}

/// The background balls' movement in an [area]: their centres stay inside it
/// and turn back at its edges, and two balls that touch bounce apart.
class BallField {
  BallField(this.area) {
    final s = math
        .min(area.width / _design.width, area.height / _design.height)
        .clamp(0.3, 2.0);
    Offset at(double x, double y) => Offset(
      x / _design.width * area.width,
      y / _design.height * area.height,
    );
    balls = [
      DriftingBall(ballColors[0], 115 * s, at(325, 175), 2.2),
      DriftingBall(ballColors[1], 130 * s, at(40, 380), -0.6),
      DriftingBall(ballColors[2], 105 * s, at(275, 605), 3.9),
      DriftingBall(ballColors[3], 75 * s, at(45, 685), -1.1),
    ];
  }

  static const Size _design = Size(356, 704);

  final Size area;
  late final List<DriftingBall> balls;

  void advance(double seconds) {
    for (final b in balls) {
      b.center += b.velocity * seconds;
    }
    for (var pass = 0; pass < 4; pass++) {
      for (var i = 0; i < balls.length; i++) {
        for (var j = i + 1; j < balls.length; j++) {
          _bounce(balls[i], balls[j]);
        }
      }
      balls.forEach(_keepInside);
    }
  }

  void _bounce(DriftingBall a, DriftingBall b) {
    final between = b.center - a.center;
    final distance = between.distance;
    final overlap = a.radius + b.radius - distance;
    if (overlap <= 0) return;
    final n = distance == 0 ? const Offset(0, 1) : between / distance;
    a.center -= n * (overlap / 2);
    b.center += n * (overlap / 2);
    final closing =
        (a.velocity.dx - b.velocity.dx) * n.dx +
        (a.velocity.dy - b.velocity.dy) * n.dy;
    if (closing <= 0) return;
    a.velocity = _atSpeed(a.velocity - n * closing);
    b.velocity = _atSpeed(b.velocity + n * closing);
  }

  void _keepInside(DriftingBall b) {
    var Offset(:dx, :dy) = b.center;
    var Offset(dx: vx, dy: vy) = b.velocity;
    if (dx < 0) vx = vx.abs();
    if (dx > area.width) vx = -vx.abs();
    if (dy < 0) vy = vy.abs();
    if (dy > area.height) vy = -vy.abs();
    dx = dx.clamp(0, area.width);
    dy = dy.clamp(0, area.height);
    b.center = Offset(dx, dy);
    b.velocity = Offset(vx, vy);
  }

  static Offset _atSpeed(Offset v) =>
      v.distance == 0 ? const Offset(0, ballSpeed) : v / v.distance * ballSpeed;
}

/// The one set of background balls every page draws, so they do not jump when
/// a page opens. It moves only while something listens and the app is in the
/// foreground (design D5).
class BallDrift extends ChangeNotifier {
  BallField? _field;
  Timer? _timer;
  AppLifecycleListener? _lifecycle;
  bool _foreground = true;

  bool get moving => _timer != null;

  BallField fieldFor(Size area) {
    final field = _field;
    if (field != null && field.area == area) return field;
    return _field = BallField(area);
  }

  @override
  void addListener(VoidCallback listener) {
    if (!hasListeners) {
      final state = WidgetsBinding.instance.lifecycleState;
      _foreground = state == null || state == AppLifecycleState.resumed;
      _lifecycle = AppLifecycleListener(
        onStateChange: (state) {
          _foreground = state == AppLifecycleState.resumed;
          _update();
        },
      );
    }
    super.addListener(listener);
    _update();
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    if (!hasListeners) {
      _lifecycle?.dispose();
      _lifecycle = null;
    }
    _update();
  }

  void _update() {
    if (hasListeners && _foreground) {
      _timer ??= Timer.periodic(ballStep, (_) {
        _field?.advance(
          ballStep.inMicroseconds / Duration.microsecondsPerSecond,
        );
        notifyListeners();
      });
    } else {
      _timer?.cancel();
      _timer = null;
    }
  }
}

final BallDrift ballDrift = BallDrift();

/// The page colour with the balls on it, behind [child]. Only [child] under a
/// theme without balls.
class BallBackdrop extends StatelessWidget {
  const BallBackdrop({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    if (!t.bouncy) return child;
    final moves =
        !reducedMotion(context) && TickerMode.valuesOf(context).enabled;
    return Stack(
      fit: StackFit.passthrough,
      children: [
        Positioned.fill(
          child: RepaintBoundary(
            child: CustomPaint(
              painter: _BackdropPainter(
                field: ballDrift.fieldFor(MediaQuery.sizeOf(context)),
                page: t.bg,
                opacity: ballOpacity(t.brightness),
                repaint: moves ? ballDrift : null,
              ),
            ),
          ),
        ),
        child,
      ],
    );
  }
}

class _BackdropPainter extends CustomPainter {
  _BackdropPainter({
    required this.field,
    required this.page,
    required this.opacity,
    super.repaint,
  });

  final BallField field;
  final Color page;
  final double opacity;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..clipRect(Offset.zero & size)
      ..drawColor(page, BlendMode.src);
    for (final b in field.balls) {
      canvas.drawCircle(
        b.center,
        b.radius,
        Paint()..color = b.color.withValues(alpha: opacity),
      );
    }
  }

  @override
  bool shouldRepaint(_BackdropPainter old) =>
      old.field != field || old.page != page || old.opacity != opacity;
}

/// Puts each page on its own [BallBackdrop], inside the platform's usual page
/// transition: the pages are see-through, so without it the page beneath would
/// show through one sliding in (design D4).
class BallPageTransitions extends PageTransitionsBuilder {
  const BallPageTransitions(this.platform);

  final PageTransitionsBuilder platform;

  static PageTransitionsTheme get theme {
    final usual = const PageTransitionsTheme().builders;
    return PageTransitionsTheme(
      builders: {
        for (final p in TargetPlatform.values)
          p: BallPageTransitions(
            usual[p] ?? const ZoomPageTransitionsBuilder(),
          ),
      },
    );
  }

  @override
  Duration get transitionDuration => platform.transitionDuration;

  @override
  Duration get reverseTransitionDuration => platform.reverseTransitionDuration;

  @override
  DelegatedTransitionBuilder? get delegatedTransition =>
      platform.delegatedTransition;

  @override
  Widget buildTransitions<T>(
    PageRoute<T> route,
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) => platform.buildTransitions(
    route,
    context,
    animation,
    secondaryAnimation,
    BallBackdrop(child: child),
  );
}

/// The colour of the ball for [seed]; [next] is the colour after it, for a
/// second ball behind the first.
Color ballColorFor(String seed, {bool next = false}) =>
    ballColors[(sketchSeed(seed) + (next ? 1 : 0)) % ballColors.length];

/// A glossy ball of [color].
BoxDecoration ballDecoration(Color color) => BoxDecoration(
  shape: BoxShape.circle,
  gradient: RadialGradient(
    center: const Alignment(-0.36, -0.48),
    radius: 1,
    colors: [
      Color.lerp(color, Colors.white, 0.85)!,
      Color.lerp(color, Colors.white, 0.85)!,
      color,
    ],
    stops: const [0, 0.09, 0.34],
  ),
);

typedef _Pose = ({double at, double up, double wide, double tall, Curve to});

/// A ball's movement as poses over 0..1: how high it is, how squashed, and the
/// curve that leads on to the next pose.
class BallMotion {
  const BallMotion._(this._poses);

  /// Falls into place, squashes and rebounds once.
  static const drop = BallMotion._([
    (at: 0, up: 46, wide: 1, tall: 1, to: Cubic(0.5, 0, 0.9, 0.6)),
    (at: 0.38, up: 0, wide: 1, tall: 1, to: Curves.ease),
    (at: 0.46, up: 0, wide: 1.18, tall: 0.8, to: Cubic(0.2, 0.6, 0.4, 1)),
    (at: 0.64, up: 13, wide: 0.97, tall: 1.04, to: Cubic(0.6, 0, 0.8, 0.4)),
    (at: 0.82, up: 0, wide: 1.08, tall: 0.92, to: Curves.ease),
    (at: 1, up: 0, wide: 1, tall: 1, to: Curves.linear),
  ]);

  /// One hop, then a rest.
  static const hop = BallMotion._([
    (at: 0, up: 0, wide: 1, tall: 1, to: Curves.ease),
    (at: 0.06, up: 0, wide: 1.14, tall: 0.84, to: Cubic(0.2, 0.6, 0.4, 1)),
    (at: 0.26, up: 10, wide: 0.96, tall: 1.05, to: Cubic(0.6, 0, 0.8, 0.4)),
    (at: 0.44, up: 0, wide: 1.12, tall: 0.87, to: Curves.ease),
    (at: 0.58, up: 0, wide: 1, tall: 1, to: Curves.linear),
    (at: 1, up: 0, wide: 1, tall: 1, to: Curves.linear),
  ]);

  /// The hop of a tab just chosen.
  static const tab = BallMotion._([
    (at: 0, up: 0, wide: 1, tall: 1, to: Curves.easeOut),
    (at: 0.35, up: 10, wide: 0.96, tall: 1.05, to: Curves.easeIn),
    (at: 0.7, up: 0, wide: 1.05, tall: 0.93, to: Curves.ease),
    (at: 1, up: 0, wide: 1, tall: 1, to: Curves.linear),
  ]);

  /// A new message's bubble: up from below, over, and down with a squash.
  static const bubble = BallMotion._([
    (at: 0, up: -18, wide: 0.86, tall: 0.86, to: Curves.easeOut),
    (at: 0.32, up: 9, wide: 0.98, tall: 1.04, to: Curves.easeIn),
    (at: 0.56, up: 0, wide: 1.04, tall: 0.92, to: Curves.easeOut),
    (at: 0.76, up: 3, wide: 0.99, tall: 1.02, to: Curves.easeIn),
    (at: 1, up: 0, wide: 1, tall: 1, to: Curves.linear),
  ]);

  final List<_Pose> _poses;

  /// How high the ball is at [t].
  double heightAt(double t) => _at(t).up;

  ({double up, double wide, double tall}) _at(double t) {
    var i = 0;
    while (i < _poses.length - 2 && t >= _poses[i + 1].at) {
      i++;
    }
    final (a, b) = (_poses[i], _poses[i + 1]);
    final k = a.to.transform(((t - a.at) / (b.at - a.at)).clamp(0.0, 1.0));
    double mix(double x, double y) => x + (y - x) * k;
    return (
      up: mix(a.up, b.up),
      wide: mix(a.wide, b.wide),
      tall: mix(a.tall, b.tall),
    );
  }

  Matrix4 matrixAt(double t) {
    final p = _at(t);
    return Matrix4.translationValues(0, -p.up, 0)
      ..scaleByDouble(p.wide, p.tall, 1, 1);
  }
}

const Duration ballDropDuration = Duration(milliseconds: 900);
const Duration ballDropStagger = Duration(milliseconds: 70);
const Duration ballHopDuration = Duration(milliseconds: 1500);
const Duration ballBounceDuration = Duration(milliseconds: 750);
const Duration ballBubbleDuration = Duration(milliseconds: 600);
const Duration ballTabDuration = Duration(milliseconds: 500);

/// Tells the balls inside a row when to drop in: [ArcadeEntrance] puts one
/// around each row under this theme.
class BallEntrance extends InheritedWidget {
  const BallEntrance({super.key, required this.drop, required super.child});

  final Animation<double> drop;

  static Animation<double>? of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<BallEntrance>()?.drop;

  @override
  bool updateShouldNotify(BallEntrance old) => old.drop != drop;
}

/// [child] as a ball: it drops in with its row, keeps hopping while [hopping],
/// and bounces when touched. Only [child] under reduce motion.
class BouncingBall extends StatefulWidget {
  const BouncingBall({
    super.key,
    this.hopping = false,
    this.phase = 0,
    required this.child,
  });

  final bool hopping;

  /// Where in its rest it starts (0..1), so rows do not hop in step.
  final double phase;
  final Widget child;

  @override
  State<BouncingBall> createState() => _BouncingBallState();
}

class _BouncingBallState extends State<BouncingBall>
    with TickerProviderStateMixin {
  late final AnimationController _hop = AnimationController(
    vsync: this,
    duration: ballHopDuration,
  );
  late final AnimationController _bounce = AnimationController(
    vsync: this,
    duration: ballBounceDuration,
  );

  Animation<double>? _drop;

  /// The ball lands once and rests before it starts to hop, so a row coming in
  /// does not look like two bounces.
  void _update() {
    final landed = _drop?.isCompleted ?? true;
    if (widget.hopping && landed && !reducedMotion(context)) {
      if (!_hop.isAnimating) _hop.repeat();
    } else {
      _hop
        ..stop()
        ..value = 0;
    }
  }

  void _onDrop(AnimationStatus status) => _update();

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final drop = BallEntrance.of(context);
    if (drop != _drop) {
      _drop?.removeStatusListener(_onDrop);
      _drop = drop?..addStatusListener(_onDrop);
    }
    _update();
  }

  @override
  void didUpdateWidget(BouncingBall old) {
    super.didUpdateWidget(old);
    _update();
  }

  @override
  void dispose() {
    _drop?.removeStatusListener(_onDrop);
    _hop.dispose();
    _bounce.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (reducedMotion(context)) return widget.child;
    final drop = _drop;
    return Listener(
      onPointerDown: (_) => _bounce.forward(from: 0),
      child: AnimatedBuilder(
        animation: Listenable.merge([_hop, _bounce, ?drop]),
        child: RepaintBoundary(child: widget.child),
        builder: (context, child) {
          final dropping = drop != null && drop.value < 1;
          final matrix = dropping
              ? BallMotion.drop.matrixAt(drop.value)
              : _bounce.isAnimating
              ? BallMotion.hop.matrixAt(_bounce.value)
              : _hop.isAnimating
              ? BallMotion.hop.matrixAt(
                  (_hop.value + 0.58 + 0.42 * widget.phase) % 1,
                )
              : Matrix4.identity();
          return Opacity(
            opacity: dropping ? (drop.value / 0.38).clamp(0.0, 1.0) : 1,
            child: Transform(
              transform: matrix,
              alignment: Alignment.bottomCenter,
              child: child,
            ),
          );
        },
      ),
    );
  }
}

/// [child] hopping once each time [chosen] turns true.
class TabHop extends StatefulWidget {
  const TabHop({super.key, required this.chosen, required this.child});

  final bool chosen;
  final Widget child;

  @override
  State<TabHop> createState() => _TabHopState();
}

class _TabHopState extends State<TabHop> with SingleTickerProviderStateMixin {
  late final AnimationController _hop = AnimationController(
    vsync: this,
    duration: ballTabDuration,
    value: 1,
  );

  @override
  void didUpdateWidget(TabHop old) {
    super.didUpdateWidget(old);
    if (widget.chosen && !old.chosen && !reducedMotion(context)) {
      _hop.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _hop.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: _hop,
    child: widget.child,
    builder: (context, child) => Transform(
      transform: BallMotion.tab.matrixAt(_hop.value),
      alignment: Alignment.bottomCenter,
      child: child,
    ),
  );
}

/// [child], a message's tile, bouncing in once if it is [fresh] when first
/// shown. Only [child] under the other themes and under reduce motion.
class BubbleBounce extends StatefulWidget {
  const BubbleBounce({
    super.key,
    required this.fresh,
    required this.own,
    required this.child,
  });

  final bool fresh;

  /// Whether the bubble sits on the right.
  final bool own;
  final Widget child;

  @override
  State<BubbleBounce> createState() => _BubbleBounceState();
}

class _BubbleBounceState extends State<BubbleBounce>
    with SingleTickerProviderStateMixin {
  AnimationController? _bounce;
  bool _shown = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_shown) return;
    _shown = true;
    if (!widget.fresh || !context.arcade.bouncy || reducedMotion(context)) {
      return;
    }
    _bounce = AnimationController(vsync: this, duration: ballBubbleDuration)
      ..forward();
  }

  @override
  void dispose() {
    _bounce?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final bounce = _bounce;
    if (bounce == null) return widget.child;
    return AnimatedBuilder(
      animation: bounce,
      child: widget.child,
      builder: (context, child) => Transform(
        transform: BallMotion.bubble.matrixAt(bounce.value),
        alignment: widget.own ? Alignment.bottomRight : Alignment.bottomLeft,
        child: child,
      ),
    );
  }
}
