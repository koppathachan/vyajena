// self-rejoin: A waiting return never blocks the user; A device returns without
// help (change `quiet-devices-self-rejoin`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/chat_screen.dart';
import 'package:vyajena/chat/notice_tile.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');
const _offline = CoreEvent.connection(status: ConnectionStatus.disconnected);

FakeCoreService bobInTrip() =>
    FakeCoreService(storedUser: bob)
      ..groupChats = const [
        ChatSummary(
          chatId: 100,
          kind: ChatKindInfo.group(name: 'Trip', closed: false),
          unread: 0,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ];

Future<void> openTrip(WidgetTester tester, FakeCoreService core) async {
  await openHome(tester, core);
  await tap(tester, find.byKey(const ValueKey('chat-100')));
}

final banner = find.byKey(const Key('out-of-sync'));
final dismiss = find.byKey(const Key('coming-back-dismiss'));

void main() {
  // spec: self-rejoin/a-waiting-return-never-blocks-the-user
  testWidgets('Cleared offline: the banner and the held message leave at once, '
      'the old messages stay', (tester) async {
    final core = bobInTrip();
    await openTrip(tester, core);
    core.receive(akira, 'old one', chatId: 100);
    core.emit(_offline);
    await tester.enterText(find.byKey(const Key('composer')), 'see you');
    await settle(tester);
    await tap(tester, find.byIcon(Icons.send));
    final held = core.messages.last;
    core.emit(const CoreEvent.outOfSync(chatId: 100));
    core.setStatus(held.id, const SendState.outOfSync());
    await settle(tester);
    expect(banner, findsOneWidget);
    expect(find.text(outOfSyncText), findsOneWidget);
    expect(find.byType(AlertDialog), findsNothing);

    await tap(tester, dismiss);
    expect(core.args['dismissWaitingReturn'], 100);
    expect(banner, findsNothing);
    // It says so again on the next connection: the banner stays away.
    core.emit(const CoreEvent.outOfSync(chatId: 100));
    await settle(tester);
    expect(banner, findsNothing);

    await tester.longPress(find.text('see you'));
    await settle(tester);
    await tap(tester, find.text('Delete').last);
    if (find.byType(AlertDialog).evaluate().isNotEmpty) {
      await tap(
        tester,
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.byType(FilledButton),
        ),
      );
    }
    expect(core.calls, contains('deleteMessage'));
    expect(find.text('see you'), findsNothing);
    expect(find.text('old one'), findsOneWidget);
  });

  // spec: self-rejoin/return-limit
  testWidgets('the banner says when a person must agree, as soon as the core '
      'knows', (tester) async {
    final core = bobInTrip()
      ..waitingReturns[100] = const WaitingReturnView(needsApproval: false);
    await openTrip(tester, core);
    expect(find.text(outOfSyncText), findsOneWidget);

    core.waitingReturns[100] = const WaitingReturnView(needsApproval: true);
    core.emit(const CoreEvent.readdRequested(outcome: ReaddAnswer.asked));
    await settle(tester);
    expect(find.text(needsApprovalText()), findsOneWidget);
    expect(needsApprovalText(peer: 'Alice'), contains('Alice, or you on'));
    await tap(tester, dismiss);
    expect(banner, findsNothing);
  });

  // spec: self-rejoin/a-device-returns-without-help
  testWidgets('back in the chat, the banner is gone', (tester) async {
    final core = bobInTrip()
      ..waitingReturns[100] = const WaitingReturnView(needsApproval: false);
    await openTrip(tester, core);
    expect(banner, findsOneWidget);
    core.waitingReturns.clear();
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);
    expect(banner, findsNothing);
  });

  // spec: self-rejoin/a-device-returns-without-help
  testWidgets('Somebody joined meanwhile: the group shows it as any joining, '
      'and no other chat does', (tester) async {
    final core = bobInTrip();
    await openTrip(tester, core);
    core.emit(const CoreEvent.peopleJoined(chatId: 100, users: [carol, alice]));
    core.emit(const CoreEvent.peopleJoined(chatId: 101, users: [akira]));
    await settle(tester);
    expect([
      for (final tile in tester.widgetList<NoticeTile>(find.byType(NoticeTile)))
        tile.text,
    ], unorderedEquals(['carol joined', 'alice joined']));
  });
}
