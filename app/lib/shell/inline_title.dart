// app-shell: Chats list / Contacts tab. The shared row treatment: the name on
// its own line, then — on its own line under the name, muted and ellipsised —
// a subtitle (the last-message preview, a contact's `about`), and one compact
// density for both lists. The subtitle sits under the name in the conventional
// chat-list layout (change `contact-about-visibility`, superseding the
// inline-beside-name placement of `chat-list-activity-order` /
// `contacts-inline-about-badges`).
import 'package:flutter/material.dart';

import '../app/arcade/tokens.dart';
import '../app/theme.dart';

/// The compact row density shared by the Chats list and the Contacts tab (a
/// tuning token: the demo explored a very tight list).
const compactRowDensity = VisualDensity(vertical: -2);

/// The least vertical padding of a compact row's tile.
const compactRowPadding = 2.0;

/// The radius of a compact row's avatar (smaller than a default list avatar).
const compactAvatarRadius = 18.0;

/// The same under Calm, whose text is larger.
const calmRowAvatarRadius = 20.0;

/// A name with [subtitle] on its own line beneath it — the conventional
/// chat-list row. The name is one line, ellipsised; the subtitle (which caps
/// itself at one or two lines) sits under it, muted. A name alone (no
/// subtitle) uses the row on its own. [leading] marks (a group mark, a mute
/// bell) sit before the name.
class InlineTitle extends StatelessWidget {
  const InlineTitle({
    super.key,
    required this.name,
    this.nameStyle,
    this.subtitle,
    this.leading = const [],
    this.trailing = const [],
    this.end,
  });

  /// The name shown (also what a test reads back).
  final String name;
  final TextStyle? nameStyle;

  /// The subtitle shown under the name, or null for a name alone.
  final Widget? subtitle;
  final List<Widget> leading;

  /// Marks right after the name (a contact's YOU and ADMIN); a long name gives
  /// way to them.
  final List<Widget> trailing;

  /// What ends the row, centred on both lines (a chat's time, marks and pet).
  /// Not `ListTile.trailing`: a tile caps that at a height (40 in a compact
  /// row) that follows neither the row nor the text size, while its title sets
  /// the row's height.
  final Widget? end;

  @override
  Widget build(BuildContext context) {
    final sub = subtitle;
    final nameRow = Row(
      children: [
        ...leading,
        Flexible(
          child: Text(
            name,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            // A dense row would shrink the name to 13.
            style: context.arcade.lineless
                ? asTyped(
                    context,
                    Theme.of(context).textTheme.titleSmall?.merge(nameStyle),
                  )
                : nameStyle,
          ),
        ),
        ...trailing,
      ],
    );
    final lines = sub == null
        ? nameRow
        : Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [nameRow, sub],
          );
    final end = this.end;
    if (end == null) return lines;
    return Row(
      children: [
        Expanded(child: lines),
        const SizedBox(width: 16),
        end,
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

/// A contact's `about` as a subtitle under the name: muted, italic, wrapping
/// to at most two lines before it ellipsises.
class InlineAbout extends StatelessWidget {
  const InlineAbout(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Text(
    text,
    maxLines: 2,
    overflow: TextOverflow.ellipsis,
    style: asTyped(context, inlineSubtitleStyle(context, italic: true)),
  );
}
