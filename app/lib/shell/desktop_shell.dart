// desktop-macos (two-pane desktop layout): the macOS home. Instead of the
// phone's 3-tab bottom navigation (see home_shell.dart), the desktop shows a
// slim navigation rail (Chats / Channels / Contacts / Profile) beside a two-pane body:
// the list on the left and the open conversation on the right. Selecting a chat
// updates the detail pane in place — the list stays visible, no full-screen
// push (desktop-macos-shell: Two-pane desktop layout).
//
// It reaches the core only through the same `CoreService` door as the phone;
// nothing here opens a connection or persists plaintext (desktop-macos-shell:
// Desktop UI preserves the view-only invariant).
import 'package:flutter/material.dart';

import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../chat/channels_screen.dart';
import '../chat/chat_list_screen.dart';
import '../chat/chat_model.dart';
import '../chat/chat_screen.dart';
import '../chat/dm_screen.dart';
import '../chat/channel_screen.dart';
import '../chat/group_screen.dart';
import '../core/core_service.dart';
import '../members/contacts_tab.dart';
import '../members/member.dart';
import '../members/member_profile_screen.dart';
import '../profile/profile_screen.dart';
import 'channels_tab.dart';
import 'desktop_pane.dart';

/// The rail destinations (the phone's tabs, as a desktop rail).
enum _Rail { chats, channels, contacts, profile }

/// What the detail pane shows.
sealed class _Detail {
  const _Detail();
}

/// A conversation picked in the chat list.
class _Chat extends _Detail {
  const _Chat(this.chat);
  final ChatSummary chat;
}

/// A channel picked in Channels; 0 is the lobby.
class _Channel extends _Detail {
  const _Channel(this.chatId);
  final int chatId;
}

/// A member's profile, picked in Contacts.
class _Member extends _Detail {
  const _Member(this.member);
  final MemberUser member;
}

/// A DM opened from a member's profile.
class _Dm extends _Detail {
  const _Dm(this.chatId, this.peer);
  final int chatId;
  final UserRef peer;
}

/// The widest a member profile grows in the detail pane, so it is not stretched.
const double _profileMaxWidth = 560;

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
  late final ChannelsTabModel _channels = ChannelsTabModel(widget.core);

  /// What the detail pane shows, if anything. Kept while the user switches
  /// rail destinations, so the conversation stays put.
  _Detail? _open;

  void _select(ChatSummary chat) => setState(() => _open = _Chat(chat));

  @override
  void initState() {
    super.initState();
    desktopOpenChat = (chat) {
      if (mounted) {
        setState(() {
          _rail = _Rail.chats;
          _open = _Chat(chat);
        });
      }
    };
  }

  @override
  void dispose() {
    desktopOpenChat = null;
    _channels.dispose();
    super.dispose();
  }

  Widget _list(_Rail rail) {
    switch (rail) {
      case _Rail.chats:
        return ChatListScreen(
          core: widget.core,
          chat: widget.chat,
          admin: widget.admin,
          onOpenChat: _select,
        );
      case _Rail.channels:
        return ChannelsScreen(
          core: widget.core,
          chat: widget.chat,
          admin: widget.admin,
          inView: true,
          onSeen: _channels.refresh,
          onOpen: (chatId) => setState(() => _open = _Channel(chatId)),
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

  Widget _detail() => switch (_open) {
    null => const Center(
      child: Text('Pick a conversation', key: Key('desktop-detail-empty')),
    ),
    _Chat(:final chat) => _chat(chat),
    _Channel(:final chatId) when chatId == 0 => _lobby(),
    _Channel(:final chatId) => _channel(chatId),
    _Member(:final member) => Align(
      alignment: Alignment.topCenter,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: _profileMaxWidth),
        child: MemberProfileScreen(
          key: ValueKey(
            'desktop-member-${member.user.username}@${member.user.serverId}',
          ),
          core: widget.core,
          member: member,
        ),
      ),
    ),
    _Dm(:final chatId, :final peer) => DmScreen(
      key: ValueKey('desktop-detail-$chatId'),
      core: widget.core,
      chatId: chatId,
      peer: peer,
    ),
  };

  Widget _lobby() => ChatScreen(
    key: const ValueKey('desktop-detail-0'),
    core: widget.core,
    chat: widget.chat,
    admin: widget.admin,
  );

  Widget _channel(int chatId) => ChannelScreen(
    key: ValueKey('desktop-detail-$chatId'),
    core: widget.core,
    chatId: chatId,
    admin: widget.admin,
  );

  Widget _chat(ChatSummary open) {
    // The same conversation widgets the phone pushes full-screen, rendered in
    // place in the detail pane. Keyed by chat id so switching chats rebuilds.
    final key = ValueKey('desktop-detail-${open.chatId}');
    return switch (open.kind) {
      ChatKindInfo_Lobby() => _lobby(),
      ChatKindInfo_Group() => GroupScreen(
        key: key,
        core: widget.core,
        chatId: open.chatId,
        admin: widget.admin,
      ),
      ChatKindInfo_Channel() => _channel(open.chatId),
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
    return DesktopPane(
      openMember: (member) => setState(() => _open = _Member(member)),
      openDm: (chatId, peer) => setState(() => _open = _Dm(chatId, peer)),
      openChannel: (chatId) => setState(() => _open = _Channel(chatId)),
      child: ListenableBuilder(
        listenable: _channels,
        builder: (context, _) => _body(),
      ),
    );
  }

  Widget _body() {
    final rails = [
      for (final rail in _Rail.values)
        if (rail != _Rail.channels || _channels.shown) rail,
    ];
    final rail = rails.contains(_rail) ? _rail : _Rail.chats;
    return Scaffold(
      body: Row(
        children: [
          NavigationRail(
            key: const Key('desktop-rail'),
            selectedIndex: rails.indexOf(rail),
            onDestinationSelected: (i) => setState(() => _rail = rails[i]),
            labelType: NavigationRailLabelType.all,
            destinations: [
              const NavigationRailDestination(
                icon: Icon(Icons.chat_bubble_outline),
                selectedIcon: Icon(Icons.chat_bubble),
                label: Text('Chats'),
              ),
              if (_channels.shown)
                NavigationRailDestination(
                  icon: ChannelsTabIcon(dot: _channels.dot),
                  label: const Text('Channels'),
                ),
              const NavigationRailDestination(
                icon: Icon(Icons.people_outline),
                selectedIcon: Icon(Icons.people),
                label: Text('Contacts'),
              ),
              const NavigationRailDestination(
                icon: Icon(Icons.person_outline),
                selectedIcon: Icon(Icons.person),
                label: Text('Profile'),
              ),
            ],
          ),
          const SketchVerticalDivider(seed: 1),
          // The list pane: a fixed-width column that stays visible.
          SizedBox(width: 340, child: _list(rail)),
          // Filled boxes draw no line, so the two panes stand apart by a wider gap.
          SketchVerticalDivider(
            seed: 2,
            width: context.arcade.fills != null ? 24 : 1,
          ),
          // The detail pane: the open conversation, updated in place.
          Expanded(child: _detail()),
        ],
      ),
    );
  }
}
