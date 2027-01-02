// app-shell: Bottom navigation. Four destinations over one IndexedStack, so
// each tab keeps its state and scroll while another is shown: Chats, Channels
// (only while the core shows channels), Contacts and Profile, whose icon is the
// user's pet (their round avatar until they have one, a picture of a person
// under Arcade Max; never a gear). A
// conversation opens on top of the shell (the bar hides, like Telegram's), so
// switching tabs never discards a half-typed message.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/push_button.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/tokens.dart';

import '../chat/channels_screen.dart';
import '../chat/chat_list_screen.dart';
import '../chat/chat_model.dart';
import '../core/core_service.dart';
import '../members/contacts_tab.dart';
import '../members/remove_prompt.dart';
import '../pet/pet_picture.dart';
import '../profile/profile_screen.dart';
import 'avatars.dart';
import 'arcade_tab_bar.dart';
import 'ball_tab_bar.dart';
import 'calm_tab_bar.dart';
import 'channels_tab.dart';

/// The tabs, in bar order.
enum ShellTab { chats, channels, contacts, profile }

/// The app's home once this device is in the group.
class HomeShell extends StatefulWidget {
  const HomeShell({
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
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  ShellTab _tab = ShellTab.chats;

  /// How often each tab was opened (Bouncy Balls motion).
  final Map<ShellTab, int> _visits = {ShellTab.chats: 1};
  String _ownName = '';
  late final ChannelsTabModel _channels = ChannelsTabModel(widget.core);
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_ProfileChanged) _loadName();
    });
    _loadName();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    _channels.dispose();
    super.dispose();
  }

  Future<void> _loadName() async {
    final me = widget.core.user.value;
    if (me == null) return;
    final profile = await widget.core.profile(me);
    final display = profile.displayName?.trim();
    if (mounted) {
      setState(
        () => _ownName = display == null || display.isEmpty
            ? me.username
            : display,
      );
    }
  }

  void _choose(ShellTab tab) {
    if (tab == _tab) return;
    setState(() {
      _tab = tab;
      _visits[tab] = (_visits[tab] ?? 0) + 1;
    });
  }

  /// This user's own MANUAL online/offline presence (manual-presence:
  /// Toggle your status on the Profile screen): green when the user set
  /// Online, the error colour when Offline. Driven by the user's chosen
  /// flag, never by the connection. Only the Profile tab shows it; other
  /// NameAvatars are unchanged.
  Widget _ownPresence() => ValueListenableBuilder<PresenceStatus>(
    valueListenable: widget.core.myPresence,
    builder: (context, status, _) => Container(
      key: const Key('profile-presence-dot'),
      width: 11,
      height: 11,
      decoration: presenceDotDecoration(
        context,
        online: status == PresenceStatus.online,
        seed: 23,
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final me = widget.core.user.value;
    final avatarName = _ownName.isEmpty ? (me?.username ?? '?') : _ownName;
    final picture = Stack(
      clipBehavior: Clip.none,
      children: [
        Padding(
          padding: const EdgeInsets.all(1),
          // The pet is the tab's icon once there is one (activity-pet:
          // The pet is the Profile tab's icon); the avatar until then.
          child: PetPicture(
            core: widget.core,
            spriteKey: const Key('tab-pet'),
            fallback: NameAvatar(
              key: const Key('profile-avatar'),
              name: avatarName,
              seed: me?.username,
              radius: 13,
            ),
          ),
        ),
        Positioned(right: -1, bottom: -1, child: _ownPresence()),
      ],
    );
    // Filled tabs: the chosen tab's fill is the accent, on which neither the pet nor
    // the red dash shows, so they keep a disc of the page behind them.
    Widget avatar({required bool selected}) =>
        selected && context.look.tabs == TabsLook.filled
        ? DecoratedBox(
            decoration: ShapeDecoration(
              shape: const CircleBorder(),
              color: context.arcade.bg,
            ),
            child: Padding(padding: const EdgeInsets.all(6), child: picture),
          )
        : picture;
    return RemovePromptHost(
      core: widget.core,
      child: ListenableBuilder(
        listenable: _channels,
        builder: (context, _) => _scaffold(context, avatar),
      ),
    );
  }

  Widget _scaffold(
    BuildContext context,
    Widget Function({required bool selected}) avatar,
  ) {
    final tabs = [
      for (final tab in ShellTab.values)
        if (tab != ShellTab.channels || _channels.shown) tab,
    ];
    final tab = tabs.contains(_tab) ? _tab : ShellTab.chats;
    final pages = [
      ChatListScreen(core: widget.core, chat: widget.chat, admin: widget.admin),
      if (_channels.shown)
        ChannelsScreen(
          core: widget.core,
          chat: widget.chat,
          admin: widget.admin,
          inView: tab == ShellTab.channels,
          onSeen: _channels.refresh,
        )
      else
        const SizedBox.shrink(),
      ContactsTab(
        core: widget.core,
        admin: widget.admin,
        onOpenProfile: () => _choose(ShellTab.profile),
      ),
      ProfileScreen(core: widget.core, embedded: true, admin: widget.admin),
    ];
    final look = context.look;
    if (look.tabs == TabsLook.balls) return _ballShell(tabs, tab, pages, avatar);
    final body = IndexedStack(
      index: tab.index,
      children: [
        // Over a moving backdrop a page that is not shown stands still. The
        // pages keep their place in the tree, and so their state, when the
        // theme changes.
        for (final (i, page) in pages.indexed)
          TickerMode(
            enabled: !look.seeThrough || i == tab.index,
            child: BallPage(
              visit: _visits[ShellTab.values[i]] ?? 0,
              child: page,
            ),
          ),
      ],
    );
    if (look.tabs == TabsLook.filled) {
      return Scaffold(
        body: body,
        bottomNavigationBar: CalmTabBar(
          key: const Key('bottom-nav'),
          chosen: tabs.indexOf(tab),
          onChosen: (i) => _choose(tabs[i]),
          tabs: _roundTabs(tabs, avatar),
        ),
      );
    }
    if (look.tabs == TabsLook.pushButtons) {
      return Scaffold(
        body: body,
        bottomNavigationBar: ArcadeTabBar(
          key: const Key('bottom-nav'),
          chosen: tabs.indexOf(tab),
          onChosen: (i) => _choose(tabs[i]),
          tabs: [for (final t in tabs) _arcadeTab(t)],
        ),
      );
    }
    return Scaffold(
      body: body,
      bottomNavigationBar: DecoratedBox(
        // Hand-drawn lines: the bar's top edge is drawn, not ruled (in front,
        // or the bar's own fill would hide it).
        position: DecorationPosition.foreground,
        decoration: ShapeDecoration(
          shape: SketchEdgeBorder(
            color: Theme.of(context).colorScheme.outline,
            width: context.arcade.ruleWidth,
            top: true,
            seed: 9,
            rough: context.arcade.rough,
          ),
        ),
        child: NavigationBar(
          key: const Key('bottom-nav'),
          selectedIndex: tabs.indexOf(tab),
          onDestinationSelected: (i) => _choose(tabs[i]),
          destinations: [
            const NavigationDestination(
              key: Key('tab-chats'),
              icon: Icon(Icons.chat_bubble_outline),
              selectedIcon: Icon(Icons.chat_bubble),
              label: 'Chats',
            ),
            if (_channels.shown)
              NavigationDestination(
                key: const Key('tab-channels'),
                icon: ChannelsTabIcon(dot: _channels.dot),
                label: 'Channels',
              ),
            const NavigationDestination(
              key: Key('tab-contacts'),
              icon: Icon(Icons.people_outline),
              selectedIcon: Icon(Icons.people),
              label: 'Contacts',
            ),
            NavigationDestination(
              key: const Key('tab-profile'),
              icon: avatar(selected: false),
              selectedIcon: avatar(selected: true),
              label: 'Profile',
            ),
          ],
        ),
      ),
    );
  }

  /// Bouncy Balls look: the pages run under a floating round bar. A page that
  /// is not shown moves nothing.
  Widget _ballShell(
    List<ShellTab> tabs,
    ShellTab tab,
    List<Widget> pages,
    Widget Function({required bool selected}) avatar,
  ) => Scaffold(
    extendBody: true,
    body: UnderBallTabBar(
      child: IndexedStack(
        index: tab.index,
        children: [
          for (final (i, page) in pages.indexed)
            TickerMode(
              enabled: i == tab.index,
              child: BallPage(
                visit: _visits[ShellTab.values[i]] ?? 0,
                child: page,
              ),
            ),
        ],
      ),
    ),
    bottomNavigationBar: BallTabBar(
      key: const Key('bottom-nav'),
      chosen: tabs.indexOf(tab),
      onChosen: (i) => _choose(tabs[i]),
      tabs: _roundTabs(tabs, avatar),
    ),
  );

  /// A tab of the bar with push buttons. Its Profile button has a picture of a person: the
  /// pet walks in the top bar.
  ArcadeTab _arcadeTab(ShellTab tab) => switch (tab) {
    ShellTab.chats => const ArcadeTab(
      key: Key('tab-chats'),
      label: 'Chats',
      picture: PixelPicture.chat,
      color: yellowButton,
    ),
    ShellTab.channels => ArcadeTab(
      key: const Key('tab-channels'),
      label: 'Channels',
      picture: PixelPicture.hash,
      color: cyanButton,
      mark: _channels.dot
          ? const Badge(key: Key('channels-dot'), smallSize: 11)
          : null,
      note: _channels.dot ? 'New channel' : null,
    ),
    ShellTab.contacts => const ArcadeTab(
      key: Key('tab-contacts'),
      label: 'Contacts',
      picture: PixelPicture.people,
      color: pinkButton,
    ),
    ShellTab.profile => ArcadeTab(
      key: const Key('tab-profile'),
      label: 'Profile',
      picture: PixelPicture.person,
      color: greenButton,
      mark: _ownPresence(),
    ),
  };

  /// The tabs of a bar that names only the chosen one.
  List<BallTab> _roundTabs(
    List<ShellTab> tabs,
    Widget Function({required bool selected}) avatar,
  ) => [
    for (final t in tabs)
      switch (t) {
        ShellTab.chats => const BallTab(
          key: Key('tab-chats'),
          label: 'Chats',
          icon: Icon(Icons.chat_bubble_outline),
          chosenIcon: Icon(Icons.chat_bubble),
        ),
        ShellTab.channels => BallTab(
          key: const Key('tab-channels'),
          label: 'Channels',
          icon: ChannelsTabIcon(dot: _channels.dot),
          note: _channels.dot ? 'New channel' : null,
        ),
        ShellTab.contacts => const BallTab(
          key: Key('tab-contacts'),
          label: 'Contacts',
          icon: Icon(Icons.people_outline),
          chosenIcon: Icon(Icons.people),
        ),
        ShellTab.profile => BallTab(
          key: const Key('tab-profile'),
          label: 'Profile',
          icon: avatar(selected: false),
          chosenIcon: avatar(selected: true),
        ),
      },
  ];
}
