// desktop-macos-shell: Two-pane desktop layout. The desktop shell puts this
// above its list and detail panes, so a member profile or a DM opened from the
// Contacts list shows in the detail pane instead of a full-window route. On the
// phone there is none, and the same taps push as before.
import 'package:flutter/widgets.dart';

import '../core/core_service.dart';
import '../members/member.dart';

/// Shows a chat in the desktop shell's detail pane while the shell is on
/// screen; null otherwise. A tapped notification uses it (open_conversation.dart),
/// as it is opened from above the shell, where [DesktopPane] cannot be seen.
ValueChanged<ChatSummary>? desktopOpenChat;

/// The desktop shell's detail pane, as the list panes reach it.
class DesktopPane extends InheritedWidget {
  const DesktopPane({
    super.key,
    required this.openMember,
    required this.openDm,
    required this.openChannel,
    required super.child,
  });

  /// Shows [MemberUser]'s profile in the detail pane.
  final ValueChanged<MemberUser> openMember;

  /// Shows the DM `chatId` with `peer` in the detail pane.
  final void Function(int chatId, UserRef peer) openDm;

  /// Shows the channel `chatId` in the detail pane.
  final ValueChanged<int> openChannel;

  /// The pane above [context], if it is inside the desktop shell.
  static DesktopPane? maybeOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<DesktopPane>();

  @override
  bool updateShouldNotify(DesktopPane oldWidget) => false;
}
