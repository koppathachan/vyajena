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

/// A name with [subtitle] inline beside it, on one line. The name takes the
/// room it needs up to [nameShare] of the width; the subtitle gets the rest
/// and ellipsises. [leading] marks (a group mark, a mute bell) sit before the
/// name.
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
    final nameText = Text(
      name,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: nameStyle,
    );
    // A name alone may use the whole line; beside a subtitle it takes what it
    // needs up to [nameShare].
    if (sub == null) {
      return Row(children: [...leading, Flexible(child: nameText)]);
    }
    return LayoutBuilder(
      builder: (context, box) => Row(
        children: [
          ...leading,
          ConstrainedBox(
            constraints: BoxConstraints(maxWidth: box.maxWidth * nameShare),
            child: nameText,
          ),
          const SizedBox(width: 8),
          Expanded(child: sub),
        ],
      ),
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
