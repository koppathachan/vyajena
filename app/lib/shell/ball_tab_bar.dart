// app-ui: Bouncy Balls look. The phone's tabs as a round bar that floats over
// the lists. Only the chosen tab names itself; the others are read out by a
// screen reader and stay round.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/tokens.dart';

/// The space between the floating bar and the bottom of the screen (or the
/// phone's own home bar).
const double ballTabBarGap = 14;

/// One tab of [BallTabBar].
class BallTab {
  const BallTab({
    required this.key,
    required this.label,
    required this.icon,
    this.chosenIcon,
    this.note,
  });

  final Key key;
  final String label;
  final Widget icon;
  final Widget? chosenIcon;

  /// What a screen reader adds after the name (a mark on the icon).
  final String? note;
}

/// The bar's parts, in points.
const double _ballSize = 48;
const double _tabGap = 4;
const double _labelGap = 7;
const double _labelEnd = 6;
const double _iconSize = 22;

/// How long the chosen tab's blob takes to stretch over to the next one.
const Duration ballTabStretch = Duration(milliseconds: 450);

/// The floating bar of [tabs]. The blob behind the chosen one stretches over
/// to the next, lets go of the old one and wobbles into place; at rest the
/// whole bar bounces now and then.
class BallTabBar extends StatefulWidget {
  const BallTabBar({
    super.key,
    required this.tabs,
    required this.chosen,
    required this.onChosen,
  });

  final List<BallTab> tabs;
  final int chosen;
  final ValueChanged<int> onChosen;

  @override
  State<BallTabBar> createState() => _BallTabBarState();
}

class _BallTabBarState extends State<BallTabBar> with TickerProviderStateMixin {
  late final AnimationController _stretch = AnimationController(
    vsync: this,
    duration: ballTabStretch,
    value: 1,
  );
  late final AnimationController _bounce = AnimationController(
    vsync: this,
    duration: ballBarDuration,
    value: 1,
  );
  late final IdleBeat _idle = IdleBeat(() {
    if (!_stretch.isAnimating) _bounce.forward(from: 0);
  });

  /// How open each tab is (0: a ball, 1: with its name) when the stretch
  /// began, and where the blob was.
  late List<double> _openFrom = _rested();
  (double, double)? _blobFrom;

  /// As last laid out.
  List<double> _open = const [];
  (double, double) _blob = (0, 0);

  static const _opening = Interval(0.12, 0.72, curve: Curves.easeInOutCubic);
  static const _ahead = Interval(0, 0.5, curve: Curves.easeOutCubic);
  static const _behind = Interval(0.26, 0.76, curve: Curves.easeInOutCubic);

  /// The blob's height as it stretches thin, snaps in and settles.
  static final _tall = TweenSequence([
    TweenSequenceItem(
      tween: Tween(
        begin: 1.0,
        end: 0.7,
      ).chain(CurveTween(curve: Curves.easeOut)),
      weight: 34,
    ),
    TweenSequenceItem(
      tween: Tween(
        begin: 0.7,
        end: 1.1,
      ).chain(CurveTween(curve: Curves.easeInOut)),
      weight: 36,
    ),
    TweenSequenceItem(
      tween: Tween(
        begin: 1.1,
        end: 0.94,
      ).chain(CurveTween(curve: Curves.easeInOut)),
      weight: 15,
    ),
    TweenSequenceItem(
      tween: Tween(
        begin: 0.94,
        end: 1.0,
      ).chain(CurveTween(curve: Curves.easeInOut)),
      weight: 15,
    ),
  ]);

  List<double> _rested() => [
    for (var i = 0; i < widget.tabs.length; i++) i == widget.chosen ? 1 : 0,
  ];

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _idle.on = ballsMayMove(context);
  }

  @override
  void didUpdateWidget(BallTabBar old) {
    super.didUpdateWidget(old);
    if (widget.tabs.length != old.tabs.length) {
      _openFrom = _rested();
      _blobFrom = null;
      _stretch.value = 1;
    } else if (widget.chosen != old.chosen) {
      _openFrom = _open;
      _blobFrom = _blob;
      if (reducedMotion(context)) {
        _stretch.value = 1;
      } else {
        _bounce.value = 1;
        _stretch.forward(from: 0);
      }
    }
  }

  @override
  void dispose() {
    _idle.on = false;
    _stretch.dispose();
    _bounce.dispose();
    super.dispose();
  }

  static double _mix(double a, double b, double t) => a + (b - a) * t;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final home = MediaQuery.viewPaddingOf(context).bottom;
    return Padding(
      padding: EdgeInsets.only(
        left: 12,
        right: 12,
        bottom: home > ballTabBarGap ? home : ballTabBarGap,
      ),
      child: Center(
        heightFactor: 1,
        child: AnimatedBuilder(
          animation: _bounce,
          builder: (context, child) => Transform(
            transform: BallMotion.bar.matrixAt(_bounce.value),
            alignment: Alignment.bottomCenter,
            child: child,
          ),
          child: DecoratedBox(
            decoration: ShapeDecoration(
              color: t.bar,
              shape: const StadiumBorder(),
              shadows: const [
                BoxShadow(
                  color: Color(0x2E000000),
                  offset: Offset(0, 6),
                  blurRadius: 22,
                ),
              ],
            ),
            child: Padding(
              padding: const EdgeInsets.all(5),
              child: LayoutBuilder(
                builder: (context, constraints) =>
                    _row(context, constraints.maxWidth),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _row(BuildContext context, double available) {
    final style = Theme.of(context).textTheme.labelMedium!;
    final scaler = MediaQuery.textScalerOf(context);
    final count = widget.tabs.length;
    final room = available - count * _ballSize - (count - 1) * _tabGap;
    final names = [
      for (final tab in widget.tabs) _nameWidth(tab.label, style, scaler, room),
    ];
    return AnimatedBuilder(
      animation: _stretch,
      builder: (context, _) {
        final at = _stretch.value;
        final k = _opening.transform(at);
        final rested = _rested();
        _open = [
          for (var i = 0; i < count; i++) _mix(_openFrom[i], rested[i], k),
        ];
        final lefts = <double>[];
        var x = 0.0;
        for (var i = 0; i < count; i++) {
          lefts.add(x);
          x += _ballSize + names[i] * _open[i] + _tabGap;
        }
        double width(int i) => _ballSize + names[i] * _open[i];
        final left = lefts[widget.chosen];
        final right = left + width(widget.chosen);
        final from = _blobFrom ?? (left, right);
        final toRight = left > from.$1;
        final ahead = _ahead.transform(at);
        final behind = _behind.transform(at);
        _blob = (
          _mix(from.$1, left, toRight ? behind : ahead),
          _mix(from.$2, right, toRight ? ahead : behind),
        );
        final tall = _ballSize * _tall.transform(at);
        return SizedBox(
          width: x - _tabGap,
          height: _ballSize,
          child: Stack(
            clipBehavior: Clip.none,
            children: [
              Positioned(
                key: const Key('tab-blob'),
                left: _blob.$1,
                width: _blob.$2 - _blob.$1,
                top: (_ballSize - tall) / 2,
                height: tall,
                child: DecoratedBox(
                  decoration: ShapeDecoration(
                    color: context.arcade.button,
                    shape: const StadiumBorder(),
                  ),
                ),
              ),
              for (final (i, tab) in widget.tabs.indexed)
                Positioned(
                  left: lefts[i],
                  width: width(i),
                  top: 0,
                  height: _ballSize,
                  child: _tab(
                    context,
                    tab,
                    i,
                    names[i],
                    style,
                    _covered(lefts[i]),
                  ),
                ),
            ],
          ),
        );
      },
    );
  }

  /// How much of the icon of the tab at [left] the blob is under (0..1).
  double _covered(double left) {
    final overlap =
        math.min(_blob.$2, left + _ballSize) - math.max(_blob.$1, left);
    return (overlap / _ballSize).clamp(0, 1);
  }

  static double _nameWidth(
    String name,
    TextStyle style,
    TextScaler scaler,
    double room,
  ) {
    final painter = TextPainter(
      text: TextSpan(text: name, style: style),
      textScaler: scaler,
      textDirection: TextDirection.ltr,
      maxLines: 1,
    )..layout();
    final width = painter.width.ceilToDouble() + _labelGap + _labelEnd;
    painter.dispose();
    return width.clamp(0, room < 0 ? 0 : room);
  }

  Widget _tab(
    BuildContext context,
    BallTab tab,
    int i,
    double name,
    TextStyle style,
    double covered,
  ) {
    final t = context.arcade;
    final chosen = i == widget.chosen;
    final color = Color.lerp(t.text, t.onButton, covered)!;
    void choose() => widget.onChosen(i);
    return Semantics(
      key: tab.key,
      container: true,
      button: true,
      selected: chosen,
      label: [tab.label, ?tab.note].join(', '),
      onTap: choose,
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: choose,
        child: Row(
          children: [
            SizedBox(
              width: _ballSize,
              child: Center(
                child: BallPop(
                  of: chosen,
                  child: IconTheme.merge(
                    data: IconThemeData(color: color, size: _iconSize),
                    child: chosen ? tab.chosenIcon ?? tab.icon : tab.icon,
                  ),
                ),
              ),
            ),
            if (_open[i] > 0)
              Expanded(
                child: ClipRect(
                  child: OverflowBox(
                    alignment: Alignment.centerLeft,
                    minWidth: 0,
                    maxWidth: name,
                    child: Padding(
                      padding: const EdgeInsets.only(right: _labelEnd),
                      child: Opacity(
                        opacity: _open[i],
                        child: Text(
                          tab.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: style.copyWith(color: color),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// A tab's page under the floating bar: what floats on the page (its `+`
/// button) keeps clear of the bar as the page's lists do.
class UnderBallTabBar extends StatelessWidget {
  const UnderBallTabBar({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final media = MediaQuery.of(context);
    return MediaQuery(
      data: media.copyWith(
        viewPadding: media.viewPadding.copyWith(bottom: media.padding.bottom),
      ),
      child: child,
    );
  }
}

/// [padding] with room at the end for what floats over the list.
EdgeInsets clearOfBar(BuildContext context, EdgeInsets padding) =>
    context.look.tabs == TabsLook.balls
    ? padding.copyWith(
        bottom: padding.bottom + MediaQuery.paddingOf(context).bottom,
      )
    : padding;
