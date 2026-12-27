// app-ui: Vyajena is a share target (change `message-actions-share`). Inbound
// shared text opens the chat picker and composes it in the chosen chat; a share
// before onboarding is ignored with a notice. The native intent/extension
// plumbing is verified manually (see the change); here the Dart intake is driven
// with a payload directly.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/platform.dart';
import 'package:vyajena/app/share_intake.dart';
import 'package:vyajena/chat/new_card_screen.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

FakeCoreService group() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ];

/// Pumps a bare app with the keys the intake drives, over [core].
Future<ShareIntake> pumpIntake(
  WidgetTester tester,
  FakeCoreService core,
) async {
  reduceMotion(tester);
  final navigatorKey = GlobalKey<NavigatorState>();
  final messengerKey = GlobalKey<ScaffoldMessengerState>();
  await core.open();
  await tester.pumpWidget(
    MaterialApp(
      navigatorKey: navigatorKey,
      scaffoldMessengerKey: messengerKey,
      home: const Scaffold(body: SizedBox.shrink()),
    ),
  );
  return ShareIntake(
    core: core,
    navigatorKey: navigatorKey,
    messengerKey: messengerKey,
  );
}

void main() {
  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('shared text is composed into the chosen chat', (tester) async {
    final core = group()..dmChats = [];
    final intake = await pumpIntake(tester, core);

    unawaited(intake.deliver(const SharedText('look at this')));
    await settle(tester);

    // The picker opens; choose the lobby (chat 0).
    expect(find.byKey(const Key('forward-picker')), findsOneWidget);
    await tester.tap(find.byKey(const Key('forward-to-0')));
    await settle(tester);

    expect(core.calls, contains('sendText'));
    expect(core.sent, contains('look at this'));
    expect(find.text('Sent to #lobby'), findsOneWidget);
  });

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a shared image is sent as a new attachment', (tester) async {
    final core = group();
    final intake = await pumpIntake(tester, core);
    final bytes = Uint8List.fromList([9, 8, 7, 6]);

    unawaited(intake.deliver(SharedImage(bytes)));
    await settle(tester);

    await tester.tap(find.byKey(const Key('forward-to-0')));
    await settle(tester);

    expect(core.calls, contains('sendImage'));
    expect(core.sentPictures, contains(bytes));
  });

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a share before onboarding is ignored with a notice', (
    tester,
  ) async {
    // No stored user: the core opens unregistered.
    final core = FakeCoreService();
    final intake = await pumpIntake(tester, core);

    unawaited(intake.deliver(const SharedText('hi')));
    await settle(tester);

    expect(find.text(shareBeforeOnboardingText), findsOneWidget);
    expect(find.byKey(const Key('forward-picker')), findsNothing);
    expect(core.calls, isNot(contains('sendText')));
  });

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a share that launches the app waits until the core is open', (
    tester,
  ) async {
    reduceMotion(tester);
    final core = group()..dmChats = [];
    final navigatorKey = GlobalKey<NavigatorState>();
    final messengerKey = GlobalKey<ScaffoldMessengerState>();
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigatorKey,
        scaffoldMessengerKey: messengerKey,
        home: const Scaffold(body: SizedBox.shrink()),
      ),
    );
    final intake = ShareIntake(
      core: core,
      navigatorKey: navigatorKey,
      messengerKey: messengerKey,
    );
    expect(core.state.value, CoreState.opening);
    unawaited(intake.deliver(const SharedText('early')));
    await settle(tester);
    expect(find.text(shareBeforeOnboardingText), findsNothing);

    await core.open();
    await settle(tester);
    await tester.tap(find.byKey(const Key('forward-to-0')));
    await settle(tester);
    expect(core.sent, contains('early'));
  });

  const song = 'https://open.spotify.com/track/1';

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a song shared to a channel opens New card with its link, and '
      'nothing is sent until Post', (tester) async {
    final core = group()
      ..dmChats = []
      ..channelList = const [
        ChannelInfo(
          chatId: -1,
          channelId: 'channel-1',
          name: 'music',
          joined: false,
          archived: false,
          unread: 0,
        ),
      ];
    final intake = await pumpIntake(tester, core);
    unawaited(intake.deliver(const SharedText('Night & Day\n$song')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('forward-to--1')));
    await settle(tester);

    expect(find.byType(NewCardScreen), findsOneWidget);
    expect(core.args['cardFromLink'], song);
    expect(core.calls, isNot(contains('sendCard')));
    await tester.tap(find.byKey(const Key('card-post')));
    await settle(tester);
    final sent = core.args['sendCard']! as dynamic;
    expect(sent.chatId, -1);
    expect(sent.link, song);
    expect(find.text('Posted in #music'), findsOneWidget);
    expect(core.calls, isNot(contains('sendMessageIn')));
  });

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a link shared to a person opens New card too', (tester) async {
    final core = group();
    final intake = await pumpIntake(tester, core);
    final dm = await core.openDm(bob);
    unawaited(intake.deliver(const SharedText(song)));
    await settle(tester);
    await tester.tap(find.byKey(Key('forward-to-$dm')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('card-post')));
    await settle(tester);
    final sent = core.args['sendCard']! as dynamic;
    expect(sent.chatId, dm);
    expect(sent.link, song);
    expect(core.calls, isNot(contains('sendMessageIn')));
  });

  // spec: app-ui/vyajena-is-a-share-target
  testWidgets('a shared link can go out as plain text', (tester) async {
    final core = group()..dmChats = [];
    final intake = await pumpIntake(tester, core);
    unawaited(intake.deliver(const SharedText(song)));
    await settle(tester);
    await tester.tap(find.byKey(const Key('forward-to-0')));
    await settle(tester);
    final plain = find.byKey(const Key('card-plain-text'));
    await tester.scrollUntilVisible(
      plain,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.ensureVisible(plain);
    await settle(tester);
    await tester.tap(plain);
    await settle(tester);

    expect(core.sent, contains(song));
    expect(core.calls, isNot(contains('sendCard')));
  });

  // spec: app-ui/vyajena-is-a-share-target
  test('only a link alone, or a title followed by one, makes a card', () {
    expect(sharedCardLink(song), song);
    expect(sharedCardLink('  A song by B $song '), song);
    for (final text in [
      'look at this',
      'http://example.com/x',
      '$song is great',
      '$song $song',
    ]) {
      expect(sharedCardLink(text), isNull, reason: text);
    }
  });
}
