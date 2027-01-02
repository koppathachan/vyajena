// app-ui: Bouncy Balls look and Arcade fire. What a theme with see-through
// pages draws behind each of them.
import 'package:flutter/material.dart';

import 'balls.dart';
import 'fire.dart';
import 'tokens.dart';

/// [child], a page, on its theme's moving background; only [child] under a
/// theme without one.
class PageBackdrop extends StatelessWidget {
  const PageBackdrop({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => context.look.backdrop == BackdropLook.fire
      ? FireBackdrop(strength: pageFire, child: child)
      : BallBackdrop(child: child);
}

/// Puts each page on its own [PageBackdrop], inside the platform's usual page
/// transition: the pages are see-through, so without it the page beneath would
/// show through one sliding in (bouncy-balls-theme design D4).
class BackdropPageTransitions extends PageTransitionsBuilder {
  const BackdropPageTransitions(this.platform);

  final PageTransitionsBuilder platform;

  static PageTransitionsTheme get theme {
    final usual = const PageTransitionsTheme().builders;
    return PageTransitionsTheme(
      builders: {
        for (final p in TargetPlatform.values)
          p: BackdropPageTransitions(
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
    PageBackdrop(child: child),
  );
}
