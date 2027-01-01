// app-ui: Arcade buttons. The phone's tabs as four push buttons under Arcade
// Max, each in a colour of its own; the chosen one is down and lit.
import 'package:flutter/material.dart';

import '../app/arcade/cabinet.dart';
import '../app/arcade/push_button.dart';
import '../app/arcade/tokens.dart';

/// How large a tab's button is.
const double tabButtonSize = 52;

/// One tab of [ArcadeTabBar].
class ArcadeTab {
  const ArcadeTab({
    required this.key,
    required this.label,
    required this.picture,
    required this.color,
    this.mark,
    this.note,
  });

  final Key key;
  final String label;
  final PixelPicture picture;
  final Color color;

  /// A small mark on the button's corner.
  final Widget? mark;

  /// What a screen reader adds after the name (for a mark).
  final String? note;
}

class ArcadeTabBar extends StatelessWidget {
  const ArcadeTabBar({
    super.key,
    required this.tabs,
    required this.chosen,
    required this.onChosen,
  });

  final List<ArcadeTab> tabs;
  final int chosen;
  final ValueChanged<int> onChosen;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final label = Theme.of(context).navigationBarTheme.labelTextStyle!;
    return DecoratedBox(
      decoration: ShapeDecoration(
        color: t.card,
        shape: cabinetBar(t, top: true),
      ),
      child: SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(4, 8, 4, 4),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final (i, tab) in tabs.indexed)
                Expanded(
                  child: PushButton(
                    key: tab.key,
                    picture: tab.picture,
                    color: i == chosen
                        ? tab.color
                        : Color.lerp(tab.color, Colors.black, 0.25)!,
                    semanticLabel: [tab.label, ?tab.note].join(', '),
                    onPressed: () => onChosen(i),
                    size: tabButtonSize,
                    label: tab.label,
                    labelStyle: label.resolve({
                      if (i == chosen) WidgetState.selected,
                    }),
                    lit: i == chosen,
                    selected: i == chosen,
                    mark: tab.mark,
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}
