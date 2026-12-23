// app-ui: Bouncy Balls look. The phone's tabs as a round bar that floats over
// the lists. Only the chosen tab names itself; the others are read out by a
// screen reader and stay round.
import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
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

/// The floating bar of [tabs].
class BallTabBar extends StatelessWidget {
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
            child: Row(
              mainAxisSize: MainAxisSize.min,
              spacing: 4,
              children: [
                for (final (i, tab) in tabs.indexed)
                  Flexible(
                    flex: i == chosen ? 1 : 0,
                    child: _tab(context, tab, i == chosen, () => onChosen(i)),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _tab(
    BuildContext context,
    BallTab tab,
    bool chosen,
    VoidCallback onTap,
  ) {
    final t = context.arcade;
    final color = chosen ? t.onButton : t.text;
    return Semantics(
      key: tab.key,
      container: true,
      button: true,
      selected: chosen,
      label: [tab.label, ?tab.note].join(', '),
      onTap: onTap,
      excludeSemantics: true,
      child: TabHop(
        chosen: chosen,
        child: Material(
          color: chosen ? t.button : Colors.transparent,
          shape: const StadiumBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            child: ConstrainedBox(
              constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  spacing: 7,
                  children: [
                    IconTheme.merge(
                      data: IconThemeData(color: color, size: 22),
                      child: chosen ? tab.chosenIcon ?? tab.icon : tab.icon,
                    ),
                    if (chosen)
                      Flexible(
                        child: Text(
                          tab.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(
                            context,
                          ).textTheme.labelMedium?.copyWith(color: color),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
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
    context.arcade.bouncy
    ? padding.copyWith(
        bottom: padding.bottom + MediaQuery.paddingOf(context).bottom,
      )
    : padding;
