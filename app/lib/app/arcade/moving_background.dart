// app-ui: Bouncy Balls motion and Arcade fire. A background every page shares,
// so it does not jump when a page opens.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../theme_mode.dart';
import 'motion.dart';

/// Moves one [step] at a time, only while something listens and the app is in
/// the foreground.
abstract class MovingBackground extends ChangeNotifier {
  MovingBackground(this.step);

  final Duration step;
  Timer? _timer;
  AppLifecycleListener? _lifecycle;
  bool _foreground = true;

  /// How long it has moved in this run.
  Duration elapsed = Duration.zero;

  bool get moving => _timer != null;

  /// Moves it on by one [step].
  void advance();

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
      _timer ??= Timer.periodic(step, (_) {
        elapsed += step;
        advance();
        notifyListeners();
      });
    } else {
      _timer?.cancel();
      _timer = null;
    }
  }
}

/// Counts the steps the small moving things of Arcade Max share: the flames on
/// icons, walking pets and lit buttons.
class SpriteClock extends MovingBackground {
  SpriteClock() : super(spriteStep);

  /// How many steps have passed.
  int get steps => elapsed.inMilliseconds ~/ step.inMilliseconds;

  double get seconds => elapsed.inMilliseconds / 1000;

  @override
  void advance() {}
}

/// How often a sprite moves.
const Duration spriteStep = Duration(milliseconds: 80);

final SpriteClock spriteClock = SpriteClock();

/// Tells [builder] whether a moving background may move here: not under reduce
/// motion, on a hidden page, or when the user turned it off.
class MayMove extends StatelessWidget {
  const MayMove({super.key, required this.builder});

  final Widget Function(BuildContext context, bool moves) builder;

  @override
  Widget build(BuildContext context) {
    final may = !reducedMotion(context) && TickerMode.valuesOf(context).enabled;
    final wanted = ThemeModeScope.maybeOf(context)?.movingBackground;
    return wanted == null
        ? builder(context, may)
        : ValueListenableBuilder<bool>(
            valueListenable: wanted,
            builder: (context, on, _) => builder(context, may && on),
          );
  }
}
