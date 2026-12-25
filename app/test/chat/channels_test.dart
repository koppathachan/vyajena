// channels (change `channels`): the Channels list, reading a channel without
// joining, joining and leaving, the admin's create and archive, and joined
// channels in the chat list; the Channels tab and its dot (change
// `channels-tab-and-cards`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import 'dms_test.dart' show aliceInGroup;

ChannelInfo channel(
  int chatId,
  String name, {
  bool joined = false,
  bool archived = false,
  int unread = 0,
}) => ChannelInfo(
  chatId: chatId,
  channelId: 'channel$chatId',
  name: name,
  joined: joined,
  archived: archived,
  unread: unread,
);

Future<void> openChannels(WidgetTester tester) =>
    tap(tester, find.byKey(const Key('tab-channels')));

void main() {
  // spec: channels/browse-and-read-without-joining
  // spec: channels/the-lobby-is-the-first-channel
  // spec: channels/unjoined-channels-never-count
  testWidgets('the Channels list shows #lobby first, then every channel; an '
      'unjoined one stays out of the chat list', (tester) async {
    final core = aliceInGroup()
      ..channelList = [
        channel(-1, 'music'),
        channel(-2, 'books', joined: true),
      ];
    await openHome(tester, core);
    expect(find.byKey(const ValueKey('chat--1')), findsNothing);
    expect(find.byKey(const ValueKey('chat--2')), findsOneWidget);
    expect(find.text('#books'), findsOneWidget);

    await openChannels(tester);
    final lobby = find.byKey(const Key('channel-lobby'));
    final music = find.byKey(const ValueKey('channel--1'));
    expect(lobby, findsOneWidget);
    expect(music, findsOneWidget);
    expect(find.text('#lobby'), findsOneWidget);
    expect(
      tester.getTopLeft(lobby).dy,
      lessThan(tester.getTopLeft(music).dy),
      reason: '#lobby comes first',
    );
    expect(find.byKey(const Key('new-channel-fab')), findsNothing);
  });

  // spec: channels/join-and-leave-a-channel
  // spec: channels/posting-joins-you
  testWidgets('an unjoined channel reads, offers Join, and joining puts it in '
      'the chat list', (tester) async {
    final core = aliceInGroup()..channelList = [channel(-1, 'music')];
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const ValueKey('channel--1')));

    expect(find.text('music'), findsWidgets);
    expect(find.text('#music'), findsNothing);
    expect(find.byKey(const Key('channel-not-joined')), findsOneWidget);
    await tap(tester, find.byKey(const Key('channel-join')));
    expect(core.args['joinChannel'], -1);
    expect(find.byKey(const Key('channel-not-joined')), findsNothing);

    await tester.pageBack();
    await settle(tester);
    await tap(tester, find.byKey(const Key('tab-chats')));
    expect(find.byKey(const ValueKey('chat--1')), findsOneWidget);
  });

  // spec: channels/join-and-leave-a-channel
  testWidgets('a joined channel is left from its chat-list row', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..channelList = [channel(-1, 'music', joined: true)];
    await openHome(tester, core);
    await tester.longPress(find.byKey(const ValueKey('chat--1')));
    await settle(tester);
    expect(find.byKey(const ValueKey('chat-mute-toggle--1')), findsNothing);
    await tap(tester, find.byKey(const ValueKey('chat-leave--1')));

    expect(core.args['leaveChannel'], -1);
    expect(find.byKey(const ValueKey('chat--1')), findsNothing);
  });

  // spec: channels/admin-creates-a-channel
  testWidgets('the admin creates a channel from the Channels list', (
    tester,
  ) async {
    final core = aliceInGroup()..admin = true;
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const Key('new-channel-fab')));
    await tester.enterText(find.byKey(const Key('channel-name')), 'music');
    await tap(tester, find.byKey(const Key('create-channel')));

    expect(core.args['createChannel'], 'music');
    expect(find.text('music'), findsOneWidget);
  });

  // spec: channels/admin-archives-a-channel
  testWidgets('the admin archives a channel; it turns read-only', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..admin = true
      ..channelList = [channel(-1, 'music', joined: true)];
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat--1')));
    await tap(tester, find.byKey(const Key('channel-menu')));
    await tap(tester, find.byKey(const Key('channel-archive')));
    await tap(tester, find.byKey(const Key('archive-channel-confirm')));

    expect(core.args['archiveChannel'], -1);
    expect(find.byKey(const Key('channel-archived')), findsOneWidget);
  });

  // spec: channels/joined-channels-in-the-chat-list
  testWidgets('an archived channel is greyed and listed after the live chats', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..channelList = [channel(-1, 'old', joined: true, archived: true)];
    await openHome(tester, core);
    expect(find.text('This channel was archived'), findsOneWidget);
    await openChannels(tester);
    expect(find.byKey(const ValueKey('channel--1')), findsOneWidget);
  });

  final dot = find.descendant(
    of: find.byKey(const Key('tab-channels')),
    matching: find.byWidgetPredicate((w) => w is Badge && w.isLabelVisible),
  );

  // spec: app-shell/channels-tab
  testWidgets('Join in the list joins and leaves the channel in its place', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..channelList = [
        channel(-1, 'books', joined: true, unread: 3),
        channel(-2, 'music'),
        channel(-3, 'films', joined: true),
      ];
    await openHome(tester, core);
    expect(find.byKey(const Key('open-channels')), findsNothing);
    await openChannels(tester);
    expect(find.byKey(const ValueKey('channel-join--1')), findsNothing);
    expect(find.byKey(const ValueKey('channel-unread--1')), findsOneWidget);
    final music = find.byKey(const ValueKey('channel--2'));
    final at = tester.getTopLeft(music);
    await tap(tester, find.byKey(const ValueKey('channel-join--2')));

    expect(core.args['joinChannel'], -2);
    expect(find.byKey(const ValueKey('channel-join--2')), findsNothing);
    expect(tester.getTopLeft(music), at);
  });

  // spec: app-shell/bottom-navigation
  testWidgets('the tab is there only when the core shows channels', (
    tester,
  ) async {
    final core = aliceInGroup()..channelsOn = false;
    await openHome(tester, core);
    expect(find.byKey(const Key('tab-channels')), findsNothing);
    await tap(tester, find.byKey(const Key('tab-contacts')));

    core.channelsOn = true;
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);
    expect(find.byKey(const Key('tab-channels')), findsOneWidget);
    final bar = tester.widget<NavigationBar>(
      find.byKey(const Key('bottom-nav')),
    );
    expect(bar.selectedIndex, 2, reason: 'still on Contacts');
  });

  // spec: app-shell/a-new-channel-shows-a-dot
  testWidgets('a new channel shows a dot until the list is opened', (
    tester,
  ) async {
    final core = aliceInGroup();
    await openHome(tester, core);
    expect(dot, findsNothing);
    core.channelList = [channel(-1, 'films')];
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);
    expect(dot, findsOneWidget);
    expect(core.seenChannels, isEmpty);

    await openChannels(tester);
    expect(dot, findsNothing);
    expect(core.seenChannels, {-1});
  });

  // spec: app-shell/a-new-channel-shows-a-dot
  testWidgets('a channel that arrives behind an open conversation keeps its '
      'dot until the list is back', (tester) async {
    final core = aliceInGroup()..channelList = [channel(-1, 'films')];
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const ValueKey('channel--1')));
    core.channelList = [...core.channelList, channel(-2, 'books')];
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);
    expect(core.seenChannels, {-1});

    await tester.pageBack();
    await settle(tester);
    expect(core.seenChannels, {-1, -2});
    expect(dot, findsNothing);
  });
}
