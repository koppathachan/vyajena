// app-ui: An unsent message always offers Delete (change
// `clear-failed-deletes`).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const _refused = SendState.failed(reason: 'REJECTION_REASON_POLICY_VIOLATION');

FakeCoreService _coreWith(ChatBody body, SendState status) =>
    FakeCoreService(storedUser: alice)
      ..messages = [
        ChatMessage(
          id: 1,
          chatId: 0,
          sender: alice,
          senderDevice: '02',
          outgoing: true,
          ownUser: true,
          body: body,
          mentions: const [],
          mentionsMe: false,
          sentAtMs: 1,
          status: status,
        ),
      ]
      ..readMarks[0] = 1;

Future<void> _openSheet(WidgetTester tester) async {
  final bubble = find.descendant(
    of: find.byType(MessageTile),
    matching: find.byType(Card),
  );
  await tester.longPressAt(
    tester.getTopLeft(bubble.first) + const Offset(20, 12),
  );
  await settle(tester);
}

void main() {
  final bodies = <String, ChatBody>{
    'a text': ChatBody.text(text: 'hi'),
    'a tombstone': const ChatBody.deleted(byAdmin: false),
    'an unknown body': const ChatBody.unsupported(),
    'a game': ChatBody.game(
      gameId: Uint8List(16),
      result: false,
      game: GameName.pipopipette,
    ),
  };
  const unsent = <String, SendState>{
    'sending': SendState.sending(),
    'failed': _refused,
    'out of sync': SendState.outOfSync(),
  };
  for (final MapEntry(key: what, value: body) in bodies.entries) {
    for (final MapEntry(key: state, value: status) in unsent.entries) {
      // spec: app-ui/an-unsent-message-always-offers-delete
      testWidgets('$what that is $state can be cleared by a member', (
        tester,
      ) async {
        final core = _coreWith(body, status);
        await openApp(tester, core);
        await _openSheet(tester);
        await tap(tester, find.byKey(const Key('delete')));
        await settle(tester);
        expect(find.byType(MessageTile), findsNothing);
      });
    }
  }

  // spec: app-ui/an-unsent-message-always-offers-delete
  testWidgets('a waiting delete reads "Cancel delete", a failed one "Delete"', (
    tester,
  ) async {
    final core = _coreWith(
      const ChatBody.deleted(byAdmin: false),
      const SendState.sending(),
    );
    await openApp(tester, core);
    await _openSheet(tester);
    expect(find.text(cancelDeleteLabel), findsOneWidget);
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);

    core.setStatus(1, _refused);
    await settle(tester);
    await _openSheet(tester);
    expect(find.text(cancelDeleteLabel), findsNothing);
    expect(find.text(deleteLabel), findsOneWidget);
  });

  // spec: app-ui/an-unsent-message-always-offers-delete
  testWidgets('a removed device still clears its failed message', (
    tester,
  ) async {
    final core = _coreWith(ChatBody.text(text: 'hi'), _refused);
    await openApp(tester, core);
    core.emit(const CoreEvent.removed());
    await settle(tester);
    await _openSheet(tester);
    await tap(tester, find.text(deleteLabel));
    await settle(tester);
    expect(find.byType(MessageTile), findsNothing);
  });

  // spec: app-ui/an-unsent-message-always-offers-delete
  testWidgets('a delivered tombstone offers no Delete', (tester) async {
    final core = _coreWith(
      const ChatBody.deleted(byAdmin: false),
      const SendState.accepted(),
    )..admin = true;
    await openApp(tester, core);
    await _openSheet(tester);
    expect(find.byKey(const Key('delete')), findsNothing);
  });

  // spec: app-ui/an-unsent-message-always-offers-delete
  testWidgets('a refused delete is said in plain words', (tester) async {
    final core = _coreWith(
      ChatBody.text(text: 'hi'),
      const SendState.accepted(),
    )..admin = true;
    await openApp(tester, core);
    await _openSheet(tester);
    await tap(tester, find.text(deleteLabel));
    await settle(tester);

    core.emit(
      CoreEvent.sendStatus(id: core.lastQueuedDelete!, status: _refused),
    );
    await settle(tester);
    expect(find.text('Not deleted: the server refused it'), findsOneWidget);
  });
}
