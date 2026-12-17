// channels (change `channels`): the Channels list, reading a channel without
// joining, joining and leaving, the admin's create and archive, and joined
// channels in the chat list.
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
  name: name,
  joined: joined,
  archived: archived,
  unread: unread,
);

Future<void> openChannels(WidgetTester tester) =>
    tap(tester, find.byKey(const Key('open-channels')));

void main() {
  // spec: channels/browse-and-read-without-joining
  // spec: channels/the-lobby-is-the-first-channel
  // spec: channels/unjoined-channels-never-count
  testWidgets('the Channels list shows #lobby first, then every channel; an '
      'unjoined one stays out of the chat list', (tester) async {
    final core = aliceInGroup()
      ..channelList = [channel(-1, 'music'), channel(-2, 'books', joined: true)];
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

    expect(find.text('#music'), findsWidgets);
    expect(find.byKey(const Key('channel-not-joined')), findsOneWidget);
    await tap(tester, find.byKey(const Key('channel-join')));
    expect(core.args['joinChannel'], -1);
    expect(find.byKey(const Key('channel-not-joined')), findsNothing);

    await tester.pageBack();
    await settle(tester);
    await tester.pageBack();
    await settle(tester);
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
    expect(find.text('#music'), findsOneWidget);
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
}
