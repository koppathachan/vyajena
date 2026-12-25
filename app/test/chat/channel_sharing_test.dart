// Change `channel-sharing`: the `#` picker, people outside the chat in the `@`
// picker, names that open what they name, and Share.
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/channel_screen.dart';
import 'package:vyajena/chat/mentions.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/member_profile_screen.dart';
import 'package:vyajena/profile/profile_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'channels_test.dart' show channel, openChannels;
import 'dms_test.dart' show aliceInGroup, dmWithBob;
import 'mentions_test.dart' show composer, composerText, spanOf;

const carol = UserRef(username: 'carol', serverId: 'chat');
final picker = find.byKey(const Key('mention-picker'));

/// Alice's phone with akira, bob and carol in the lobby, a DM with Bob, and
/// the channels `music` (not joined) and `old` (archived).
FakeCoreService alicesPhone() {
  final core = aliceInGroup()
    ..dmChats = [dmWithBob()]
    ..channelList = [
      channel(-1, 'music'),
      channel(-2, 'old', archived: true),
    ];
  core.memberDevices = [
    ...core.memberDevices,
    const MemberDevice(user: carol, device: '04'),
  ];
  return core;
}

MentionSpan toChannel(int chatId, int start, int length) => MentionSpan(
  target: MentionTarget.channel(channelId: 'channel$chatId'),
  start: start,
  length: length,
);

MentionSpan toUser(UserRef user, int start, int length) => MentionSpan(
  target: MentionTarget.user(user: user),
  start: start,
  length: length,
);

Future<void> openDmWithBob(WidgetTester tester, FakeCoreService core) async {
  await openHome(tester, core);
  await tap(tester, find.byKey(const ValueKey('chat-1')));
}

Future<void> tapName(WidgetTester tester, String name) async {
  final tap = spanOf(tester, name)?.recognizer as TapGestureRecognizer?;
  expect(tap, isNotNull, reason: '$name is tappable');
  tap!.onTap!();
  await settle(tester);
}

({int chatId, String text, List<MentionSpan> mentions}) lastSendIn(
  FakeCoreService core,
) =>
    core.args['sendMessageIn']!
        as ({int chatId, String text, List<MentionSpan> mentions});

void main() {
  // spec: app-ui/channel-picker
  testWidgets('"try #mu" offers music; picking it sends its mention', (
    tester,
  ) async {
    final core = alicesPhone();
    await openDmWithBob(tester, core);
    await tester.enterText(composer, 'try #');
    await settle(tester);
    Finder offered(String name) =>
        find.descendant(of: picker, matching: find.text(name));
    expect(offered('music'), findsOneWidget);
    expect(offered('old'), findsNothing, reason: 'archived');
    expect(offered('Bobby'), findsNothing, reason: 'a person takes @');

    await tester.enterText(composer, 'try #mu');
    await settle(tester);
    await tap(tester, offered('music'));
    expect(composerText(tester), 'try #music ');
    await tap(tester, find.byTooltip('Send'));
    final sent = lastSendIn(core);
    expect(sent.text.trimRight(), 'try #music');
    expect(sent.mentions, [toChannel(-1, 4, 6)]);
  });

  // spec: app-ui/channel-picker
  testWidgets('"we\'re #1" sends no mention, and a device outside the '
      'channels group has no picker', (tester) async {
    final core = alicesPhone()..channelList = [];
    await openDmWithBob(tester, core);
    await tester.enterText(composer, "we're #");
    await settle(tester);
    expect(picker, findsNothing);
    await tester.enterText(composer, "we're #1");
    await tap(tester, find.byTooltip('Send'));
    expect(lastSendIn(core).mentions, isEmpty);
  });

  // spec: app-ui/mention-picker
  testWidgets('a DM with Bob offers Carol marked as not in the chat', (
    tester,
  ) async {
    final core = alicesPhone();
    await openDmWithBob(tester, core);
    await tester.enterText(composer, '@');
    await settle(tester);
    final rows = tester
        .widgetList<ListTile>(
          find.descendant(of: picker, matching: find.byType(ListTile)),
        )
        .map((row) => (row.title! as Text).data)
        .toList();
    expect(rows.first, 'Bobby', reason: 'the chat\'s own members come first');
    expect(rows, isNot(contains('Ali')));

    await tester.enterText(composer, '@car');
    await settle(tester);
    expect(
      find.descendant(of: picker, matching: find.text(notInChatText)),
      findsOneWidget,
    );
    await tap(
      tester,
      find.descendant(of: picker, matching: find.text('carol')),
    );
    await tap(tester, find.byTooltip('Send'));
    expect(lastSendIn(core).mentions, [toUser(carol, 0, 6)]);
  });

  // spec: app-ui/mention-picker
  testWidgets('the picker opens in a channel too', (tester) async {
    final core = alicesPhone();
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const ValueKey('channel--1')));
    await tester.enterText(composer, '@bo');
    await settle(tester);
    expect(tester.takeException(), isNull);
    expect(
      find.descendant(of: picker, matching: find.text('Bobby')),
      findsOneWidget,
    );
    expect(find.text(notInChatText), findsNothing);
  });

  // spec: app-ui/names-in-messages-open-what-they-name
  testWidgets('tapping #music opens it unjoined, with Join', (tester) async {
    final core = alicesPhone();
    core.receive(
      akira,
      'New channel #music',
      mentions: [toChannel(-1, 12, 6)],
      chatId: 1,
      emitEvent: false,
    );
    await openDmWithBob(tester, core);
    await tapName(tester, '#music');
    expect(find.byType(ChannelScreen), findsOneWidget);
    expect(find.byKey(const Key('channel-join')), findsOneWidget);
    expect(core.calls, isNot(contains('joinChannel')));
  });

  // spec: app-ui/names-in-messages-open-what-they-name
  testWidgets('an archived channel opens read-only', (tester) async {
    final core = alicesPhone();
    core.receive(
      bob,
      'see #old',
      mentions: [toChannel(-2, 4, 4)],
      chatId: 1,
      emitEvent: false,
    );
    await openDmWithBob(tester, core);
    await tapName(tester, '#old');
    expect(find.byKey(const Key('channel-archived')), findsOneWidget);
    expect(composer, findsNothing);
  });

  // spec: app-ui/names-in-messages-open-what-they-name
  testWidgets('a channel this device does not know is plain text until the '
      'directory names it', (tester) async {
    final core = alicesPhone();
    core.receive(
      bob,
      'try #films',
      mentions: [toChannel(-3, 4, 6)],
      chatId: 1,
      emitEvent: false,
    );
    await openDmWithBob(tester, core);
    expect(find.textContaining('try #films'), findsOneWidget);
    expect(spanOf(tester, '#films')?.recognizer, isNull);

    core.channelList = [...core.channelList, channel(-3, 'films')];
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);
    expect(spanOf(tester, '#films')?.recognizer, isNotNull);
  });

  // spec: app-ui/names-in-messages-open-what-they-name
  testWidgets('a person opens their profile, your own name opens yours, and '
      'someone who left says so', (tester) async {
    final core = alicesPhone();
    const dave = UserRef(username: 'dave', serverId: 'chat');
    core.receive(
      bob,
      '@carol @alice @dave',
      mentions: [toUser(carol, 0, 6), toUser(alice, 7, 6), toUser(dave, 14, 5)],
      chatId: 1,
      emitEvent: false,
    );
    await openDmWithBob(tester, core);

    await tapName(tester, '@carol');
    expect(find.byType(MemberProfileScreen), findsOneWidget);
    expect(find.byKey(const ValueKey('message-carol')), findsOneWidget);
    await tester.pageBack();
    await settle(tester);

    await tapName(tester, '@dave');
    expect(find.text('dave is no longer a member'), findsOneWidget);
    expect(find.byType(MemberProfileScreen), findsNothing);

    await tapName(tester, '@Ali');
    expect(find.byType(ProfileScreen), findsOneWidget);
  });

  // spec: app-shell/share-a-channel-or-a-person
  testWidgets('Alice shares #music with Bob; a dismissed picker sends '
      'nothing', (tester) async {
    final core = alicesPhone();
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const ValueKey('channel--1')));
    Future<void> share() async {
      await tap(tester, find.byKey(const Key('channel-menu')));
      await tap(tester, find.byKey(const Key('channel-share')));
    }

    await share();
    expect(find.byKey(const Key('forward-to--1')), findsNothing);
    expect(find.byKey(const Key('forward-to--2')), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);
    expect(core.sent, isEmpty);

    await share();
    await tap(tester, find.byKey(const Key('forward-to-1')));
    final sent = lastSendIn(core);
    expect((sent.chatId, sent.text), (1, '#music'));
    expect(sent.mentions, [toChannel(-1, 0, 6)]);
  });

  // spec: app-shell/share-a-channel-or-a-person
  testWidgets('Alice shares Carol into a channel she has not joined', (
    tester,
  ) async {
    final core = alicesPhone();
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    await tap(tester, find.text('carol'));
    await tap(tester, find.byKey(const ValueKey('share-carol')));
    await tap(tester, find.byKey(const Key('forward-to--1')));
    final sent = lastSendIn(core);
    expect((sent.chatId, sent.text), (-1, '@carol'));
    expect(sent.mentions, [toUser(carol, 0, 6)]);
  });

  // spec: app-shell/share-a-channel-or-a-person
  testWidgets('an archived channel offers no Share', (tester) async {
    final core = alicesPhone()
      ..channelList = [channel(-2, 'old', joined: true, archived: true)];
    await openHome(tester, core);
    await openChannels(tester);
    await tap(tester, find.byKey(const ValueKey('channel--2')));
    await tap(tester, find.byKey(const Key('channel-menu')));
    expect(find.byKey(const Key('channel-leave')), findsOneWidget);
    expect(find.byKey(const Key('channel-share')), findsNothing);
  });
}
