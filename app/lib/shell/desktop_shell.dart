// desktop-macos (two-pane desktop layout): the macOS home. Instead of the
// phone's 3-tab bottom navigation (see home_shell.dart), the desktop shows a
// slim navigation rail (Chats / Contacts / Profile) beside a two-pane body:
// the list on the left and the open conversation on the right. Selecting a chat
// updates the detail pane in place — the list stays visible, no full-screen
// push (desktop-macos-shell: Two-pane desktop layout).
//
// It reaches the core only through the same `CoreService` door as the phone;
// nothing here opens a connection or persists plaintext (desktop-macos-shell:
// Desktop UI preserves the view-only invariant).
import 'package:flutter/material.dart';

import '../chat/chat_list_screen.dart';
import '../chat/chat_model.dart';
import '../chat/chat_screen.dart';
import '../chat/dm_screen.dart';
import '../chat/channel_screen.dart';
import '../chat/group_screen.dart';
import '../core/core_service.dart';
import '../members/contacts_tab.dart';
import '../profile/profile_screen.dart';

/// The rail destinations (the phone's three tabs, as a desktop rail).
enum _Rail { chats, contacts, profile }

/// The app's home on macOS once this device is in the group.
class DesktopShell extends StatefulWidget {
  const DesktopShell({
    super.key,
    required this.core,
    required this.chat,
    required this.admin,
  });

  final CoreService core;

  /// The app-level chat model (the lobby's).
  final ChatModel chat;

  /// Whether this device's user is the admin.
  final bool admin;

  @override
  State<DesktopShell> createState() => _DesktopShellState();
}

class _DesktopShellState extends State<DesktopShell> {
  _Rail _rail = _Rail.chats;

  /// The chat open in the detail pane, if any. Kept while the user switches
  /// rail destinations, so the conversation stays put.
  ChatSummary? _open;

  void _select(ChatSummary chat) => setState(() => _open = chat);

  Widget _list() {
    switch (_rail) {
      case _Rail.chats:
        return ChatListScreen(
          core: widget.core,
          chat: widget.chat,
          admin: widget.admin,
          onOpenChat: _select,
        );
      case _Rail.contacts:
        return ContactsTab(
          core: widget.core,
          admin: widget.admin,
          onOpenProfile: () => setState(() => _rail = _Rail.profile),
        );
      case _Rail.profile:
        return ProfileScreen(
          core: widget.core,
          embedded: true,
          admin: widget.admin,
        );
    }
  }

  Widget _detail() {
    final open = _open;
    if (open == null) {
      return const Center(
        child: Text('Pick a conversation', key: Key('desktop-detail-empty')),
      );
    }
    // The same conversation widgets the phone pushes full-screen, rendered in
    // place in the detail pane. Keyed by chat id so switching chats rebuilds.
    final key = ValueKey('desktop-detail-${open.chatId}');
    return switch (open.kind) {
      ChatKindInfo_Lobby() => ChatScreen(
        key: key,
        core: widget.core,
        chat: widget.chat,
        admin: widget.admin,
      ),
      ChatKindInfo_Group() => GroupScreen(
        key: key,
        core: widget.core,
        chatId: open.chatId,
        admin: widget.admin,
      ),
      ChatKindInfo_Channel() => ChannelScreen(
        key: key,
        core: widget.core,
        chatId: open.chatId,
        admin: widget.admin,
      ),
      ChatKindInfo_Dm(:final peer) => DmScreen(
        key: key,
        core: widget.core,
        chatId: open.chatId,
        peer: peer,
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Row(
        children: [
          NavigationRail(
            key: const Key('desktop-rail'),
            selectedIndex: _rail.index,
            onDestinationSelected: (i) =>
                setState(() => _rail = _Rail.values[i]),
            labelType: NavigationRailLabelType.all,
            destinations: const [
              NavigationRailDestination(
                icon: Icon(Icons.chat_bubble_outline),
                selectedIcon: Icon(Icons.chat_bubble),
                label: Text('Chats'),
              ),
              NavigationRailDestination(
                icon: Icon(Icons.people_outline),
                selectedIcon: Icon(Icons.people),
                label: Text('Contacts'),
              ),
              NavigationRailDestination(
                icon: Icon(Icons.person_outline),
                selectedIcon: Icon(Icons.person),
                label: Text('Profile'),
              ),
            ],
          ),
          const VerticalDivider(width: 1),
          // The list pane: a fixed-width column that stays visible.
          SizedBox(
            width: 340,
            child: _list(),
          ),
          const VerticalDivider(width: 1),
          // The detail pane: the open conversation, updated in place.
          Expanded(child: _detail()),
        ],
      ),
    );
  }
}
