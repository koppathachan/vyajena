// group-membership: Approved devices return without a person. What is left for a
// person to answer: a row on the Chats list and its screen, no dialog (change
// `quiet-devices-self-rejoin`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const _offline = CoreError(kind: CoreErrorKind.offline, message: 'offline');

ReaddQuestionView question({
  int chatId = 100,
  UserRef user = bob,
  String device = 'b0b0',
  bool agreed = false,
}) => ReaddQuestionView(
  chatId: chatId,
  user: user,
  device: device,
  agreed: agreed,
  askedAtMs: 1,
);

FakeCoreService aliceAdmin(List<ReaddQuestionView> questions) =>
    FakeCoreService(storedUser: alice)
      ..groupChats = [
        const ChatSummary(
          chatId: 100,
          kind: ChatKindInfo.group(name: 'Weekend', closed: false),
          unread: 0,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ]
      ..profiles = {'bob@chat': const ProfileInfo(displayName: 'Bob')}
      ..readdQuestionList = questions;

final entry = find.byKey(const Key('readd-questions-entry'));

void main() {
  // spec: group-membership/approved-devices-return-without-a-person
  testWidgets('a question is a row on the Chats list, never a dialog over the '
      'screen in use', (tester) async {
    final core = aliceAdmin([]);
    await openHome(tester, core);
    expect(entry, findsNothing);

    await tap(tester, find.byKey(const ValueKey('chat-100')));
    core.readdQuestionList = [question()];
    core.emit(
      const CoreEvent.readdPrompt(chatId: 100, user: bob, device: 'b0b0'),
    );
    await settle(tester);
    expect(find.byType(Dialog), findsNothing);
    expect(find.byType(AlertDialog), findsNothing);
    expect(find.byType(SnackBar), findsNothing);
    expect(core.calls.where((c) => c.startsWith('confirmReadd')), isEmpty);

    await tester.pageBack();
    await settle(tester);
    expect(find.text('1 device is asking to come back'), findsOneWidget);
    await tap(tester, entry);
    expect(
      find.text("Bob's device wants to come back to Weekend"),
      findsOneWidget,
    );
  });

  // spec: self-rejoin/return-limit
  testWidgets('Agree tells the core and says when the device is added; it can '
      'be taken back', (tester) async {
    final core = aliceAdmin([question()]);
    await openHome(tester, core);
    await tap(tester, entry);
    await tap(tester, find.byKey(const Key('readd-agree-100-b0b0')));
    expect(core.calls, contains('confirmReadd chat=100 device=b0b0'));
    expect(
      find.text('You agreed. It is added once you are connected.'),
      findsOneWidget,
    );
    expect(find.byKey(const Key('readd-agree-100-b0b0')), findsNothing);

    await tap(tester, find.byKey(const Key('readd-dismiss-100-b0b0')));
    expect(core.args['dismissReadd'], [100, 'b0b0']);
    expect(find.text('No device is asking to come back.'), findsOneWidget);
  });

  // spec: group-membership/approved-devices-return-without-a-person
  testWidgets('Dismissed offline: it leaves the screen at once and nothing is '
      'committed', (tester) async {
    final core = aliceAdmin([question()]);
    await openHome(tester, core);
    core.emit(
      const CoreEvent.connection(status: ConnectionStatus.disconnected),
    );
    await settle(tester);
    await tap(tester, entry);
    await tap(tester, find.byKey(const Key('readd-dismiss-100-b0b0')));
    expect(find.byKey(const Key('readd-100-b0b0')), findsNothing);
    expect(core.calls.where((c) => c.startsWith('confirmReadd')), isEmpty);

    core.emit(const CoreEvent.readdQuestionsChanged());
    await tester.pageBack();
    await settle(tester);
    expect(entry, findsNothing);
  });

  // spec: self-rejoin/return-limit
  testWidgets('Bob agrees himself: his own device is called his, by its name', (
    tester,
  ) async {
    final core =
        aliceAdmin([
            question(user: alice, device: 'a1'),
            question(chatId: 0, user: alice, device: 'a2'),
          ])
          ..ownDeviceList = const [
            OwnDeviceView(
              device: 'a1',
              name: 'Old tablet',
              thisDevice: false,
              paused: true,
            ),
          ];
    await openHome(tester, core);
    expect(find.text('2 devices are asking to come back'), findsOneWidget);
    await tap(tester, entry);
    expect(
      find.text('Your device “Old tablet” wants to come back to Weekend'),
      findsOneWidget,
    );
    expect(
      find.text('A device of yours wants to come back to #lobby'),
      findsOneWidget,
    );
  });

  // spec: group-membership/approved-devices-return-without-a-person
  testWidgets('a failed agreement says why and keeps the question', (
    tester,
  ) async {
    final core = aliceAdmin([question()])..confirmReaddError = _offline;
    await openHome(tester, core);
    await tap(tester, entry);
    await tap(tester, find.byKey(const Key('readd-agree-100-b0b0')));
    expect(find.text('Not connected to the server right now.'), findsOneWidget);
    expect(find.byKey(const Key('readd-agree-100-b0b0')), findsOneWidget);
  });
}
