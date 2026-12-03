// app-shell: Chats list / Contacts tab. The shared single-line row treatment:
// the name, then — inline beside it, muted and ellipsised — a subtitle (the
// last-message preview, a contact's `about`), and one compact density for both
// lists (change `chat-list-activity-order`; reused by `contacts-inline-about-
// badges`).
import 'package:flutter/material.dart';

/// The compact row density shared by the Chats list and the Contacts tab (a
/// tuning token: the demo explored a very tight list).
const compactRowDensity = VisualDensity(vertical: -2);

/// The least vertical padding of a compact row's tile.
const compactRowPadding = 2.0;

/// The radius of a compact row's avatar (smaller than a default list avatar).
const compactAvatarRadius = 18.0;

/// The least room the inline subtitle needs after a wrapped name's last line;
/// with less, it moves to a line of its own under the name.
const inlineSubtitleMinWidth = 64.0;

/// A name with [subtitle] inline beside it. A name that fits within
/// [nameShare] of the width stays on one line with the subtitle beside it,
/// ellipsised. A longer name is shown whole on up to two lines and the
/// subtitle flows on after its last line (or under it when that line leaves no
/// room). [leading] marks (a group mark, a mute bell) sit before the name.
class InlineTitle extends StatelessWidget {
  const InlineTitle({
    super.key,
    required this.name,
    this.nameStyle,
    this.subtitle,
    this.leading = const [],
    this.nameShare = 0.6,
  });

  /// The name shown (also what a test reads back).
  final String name;
  final TextStyle? nameStyle;

  /// The inline subtitle, or null for a name alone (a blank subtitle).
  final Widget? subtitle;
  final List<Widget> leading;
  final double nameShare;

  @override
  Widget build(BuildContext context) {
    final sub = subtitle;
    Text nameText(int lines) => Text(
      name,
      maxLines: lines,
      overflow: TextOverflow.ellipsis,
      style: nameStyle,
    );
    // A name alone may use the whole width, on up to two lines.
    if (sub == null) {
      return Row(
        children: [
          ...leading,
          Flexible(child: nameText(2)),
        ],
      );
    }
    final style = DefaultTextStyle.of(context).style.merge(nameStyle);
    final direction = Directionality.of(context);
    final scaler = MediaQuery.textScalerOf(context);
    return Row(
      children: [
        ...leading,
        Expanded(
          child: LayoutBuilder(
            builder: (context, box) {
              final painter = TextPainter(
                text: TextSpan(text: name, style: style),
                textDirection: direction,
                textScaler: scaler,
                maxLines: 2,
                ellipsis: '…',
              )..layout(maxWidth: box.maxWidth);
              final lines = painter.computeLineMetrics();
              final exceeded = painter.didExceedMaxLines;
              painter.dispose();
              // Short enough: the name and the subtitle side by side.
              if (lines.length == 1 &&
                  lines.single.width <= box.maxWidth * nameShare) {
                return Row(
                  children: [
                    nameText(1),
                    const SizedBox(width: 8),
                    Expanded(child: sub),
                  ],
                );
              }
              // Long: the whole name on up to two lines, the subtitle after
              // its last line — or under it when that line leaves no room.
              final last = lines.last;
              final room = box.maxWidth - last.width - 8;
              if (exceeded || room < inlineSubtitleMinWidth) {
                return Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [nameText(2), sub],
                );
              }
              return Stack(
                children: [
                  nameText(2),
                  Positioned(
                    left: last.width + 8,
                    right: 0,
                    top: last.baseline - last.ascent,
                    height: last.height,
                    child: Align(alignment: Alignment.centerLeft, child: sub),
                  ),
                ],
              );
            },
          ),
        ),
      ],
    );
  }
}

/// The muted, one-line style of an inline subtitle.
TextStyle inlineSubtitleStyle(BuildContext context, {bool italic = false}) {
  final theme = Theme.of(context);
  return (theme.textTheme.bodySmall ?? const TextStyle()).copyWith(
    color: theme.colorScheme.onSurfaceVariant,
    fontStyle: italic ? FontStyle.italic : FontStyle.normal,
  );
}

/// A contact's `about` as an inline subtitle: muted, italic, one line.
class InlineAbout extends StatelessWidget {
  const InlineAbout(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Text(
    text,
    maxLines: 1,
    overflow: TextOverflow.ellipsis,
    style: inlineSubtitleStyle(context, italic: true),
  );
}
