// app-ui: Calm look. The phone's tabs on the page itself, with no line above
// them. Only the chosen tab names itself, on the accent; the others are read
// out by a screen reader.
import 'package:flutter/material.dart';

import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import 'ball_tab_bar.dart';

class CalmTabBar extends StatelessWidget {
  const CalmTabBar({
    super.key,
    required this.tabs,
    required this.chosen,
    required this.onChosen,
  });

  final List<BallTab> tabs;
  final int chosen;
  final ValueChanged<int> onChosen;

  @override
  Widget build(BuildContext context) => Material(
    color: context.arcade.bg,
    child: SafeArea(
      top: false,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.spaceAround,
          children: [
            for (final (i, tab) in tabs.indexed)
              Flexible(
                key: tab.key,
                // The others take their own width; the rest is the chosen
                // tab's, for its name.
                flex: i == chosen ? 1 : 0,
                child: _Tab(
                  tab: tab,
                  chosen: i == chosen,
                  onTap: () => onChosen(i),
                ),
              ),
          ],
        ),
      ),
    ),
  );
}

class _Tab extends StatefulWidget {
  const _Tab({required this.tab, required this.chosen, required this.onTap});

  final BallTab tab;
  final bool chosen;
  final VoidCallback onTap;

  @override
  State<_Tab> createState() => _TabState();
}

class _TabState extends State<_Tab> {
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final _Tab(:tab, :chosen, :onTap) = widget;
    final focus = filledFocusColors(t, chosen ? t.button : null);
    final fill = _focused
        ? focus.fill
        : chosen
        ? t.button
        : Colors.transparent;
    final ink = _focused
        ? focus.ink
        : chosen
        ? t.onButton
        : t.text;
    return Semantics(
      container: true,
      button: true,
      selected: chosen,
      label: [tab.label, ?tab.note].join(', '),
      onTap: onTap,
      excludeSemantics: true,
      child: Material(
        color: fill,
        shape: const StadiumBorder(),
        child: InkWell(
          customBorder: const StadiumBorder(),
          focusColor: Colors.transparent,
          onFocusChange: (focused) => setState(() => _focused = focused),
          onTap: onTap,
          child: Container(
            constraints: const BoxConstraints(minHeight: 48, minWidth: 48),
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                IconTheme.merge(
                  data: IconThemeData(color: ink, size: 24),
                  child: chosen ? tab.chosenIcon ?? tab.icon : tab.icon,
                ),
                if (chosen) ...[
                  const SizedBox(width: 8),
                  Flexible(
                    child: Text(
                      tab.label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(
                        context,
                      ).textTheme.labelLarge?.copyWith(color: ink),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
