// Device-check fixes: a game card sits by its time and carries the server's
// day; a failed send reads plainly and is one tap from Delete; the picture
// viewer has no seam; a game move refreshes the badge.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

final _png = Uint8List.fromList(const [
  0x89,
  0x50,
  0x4e,
  0x47,
  0x0d,
  0x0a,
  0x1a,
  0x0a,
  0x00,
  0x00,
  0x00,
  0x0d,
  0x49,
  0x48,
  0x44,
  0x52,
  0x00,
  0x00,
  0x00,
  0x01,
  0x00,
  0x00,
  0x00,
  0x01,
  0x08,
  0x06,
  0x00,
  0x00,
  0x00,
  0x1f,
  0x15,
  0xc4,
  0x89,
  0x00,
  0x00,
  0x00,
  0x0d,
  0x49,
  0x44,
  0x41,
  0x54,
  0x78,
  0x9c,
  0x63,
  0xf8,
  0xff,
  0xff,
  0x3f,
  0x00,
  0x05,
  0xfe,
  0x02,
  0xfe,
  0xa7,
  0x35,
  0x81,
  0x84,
  0x00,
  0x00,
  0x00,
  0x00,
  0x49,
  0x45,
  0x4e,
  0x44,
  0xae,
  0x42,
  0x60,
  0x82,
]);

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

ChatMessage message(
  int id,
  ChatBody body, {
  int? sent,
  int? accepted,
  bool outgoing = false,
  SendState? status,
}) => ChatMessage(
  id: id,
  chatId: 0,
  sender: outgoing ? alice : bob,
  senderDevice: 'cd34',
  outgoing: outgoing,
  ownUser: outgoing,
  body: body,
  mentions: const [],
  mentionsMe: false,
  sentAtMs: sent,
  acceptedAtMs: accepted,
  status: status,
);

DateTime today(int hour, int minute) {
  final n = DateTime.now();
  return DateTime(n.year, n.month, n.day, hour, minute);
}

int ms(DateTime t) => t.millisecondsSinceEpoch;

void main() {
  // spec: app-ui/game-card-by-time
  testWidgets('a game card the server accepted before an earlier-sent picture '
      'sits below it', (tester) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        message(
          1,
          ChatBody.game(
            gameId: _gameId,
            result: false,
            game: GameName.pipopipette,
          ),
          sent: ms(today(10, 5)),
          accepted: ms(today(10, 5)),
        ),
        message(
          2,
          ChatBody.text(text: 'picture-sent-first'),
          sent: ms(today(10, 0)),
          accepted: ms(today(10, 6)),
        ),
        message(
          3,
          ChatBody.text(text: 'later'),
          sent: ms(today(10, 30)),
          accepted: ms(today(10, 30)),
        ),
      ]
      ..readMarks[0] = 3;
    await openApp(tester, core);
    final card = tester.getTopLeft(find.byType(GameCard)).dy;
    expect(
      tester.getTopLeft(find.text('picture-sent-first')).dy,
      lessThan(card),
    );
    expect(tester.getTopLeft(find.text('later')).dy, greaterThan(card));
  });

  // spec: app-ui/game-card-by-time
  testWidgets('a game card is dated by the server clock, not the sender\'s', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        message(
          1,
          ChatBody.game(
            gameId: _gameId,
            result: true,
            game: GameName.pipopipette,
          ),
          sent: ms(today(0, 0).subtract(const Duration(hours: 30))),
          accepted: ms(today(0, 1)),
        ),
      ]
      ..readMarks[0] = 1;
    await openApp(tester, core);
    expect(find.text('Today'), findsOneWidget);
    expect(find.text('Yesterday'), findsNothing);
  });

  // spec: app-ui/failed-send-is-readable
  test(
    'a rejection reads as plain words and an unknown reason shows as is',
    () {
      expect(
        failureText('REJECTION_REASON_POLICY_VIOLATION'),
        'Not sent: the server refused it',
      );
      expect(
        failureText('the message is too long'),
        'Not sent: the message is too long',
      );
      expect(
        statusText(
          const SendState.failed(reason: 'REJECTION_REASON_TOO_LARGE'),
        ),
        'Not sent: too large for the server',
      );
    },
  );

  // spec: app-ui/failed-send-is-readable
  testWidgets('tapping a failed message opens Delete, which removes it', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        message(
          1,
          ChatBody.text(text: 'Test message'),
          sent: ms(today(10, 0)),
          outgoing: true,
          status: const SendState.failed(
            reason: 'REJECTION_REASON_POLICY_VIOLATION',
          ),
        ),
      ]
      ..readMarks[0] = 1;
    await openApp(tester, core);
    expect(find.text('Not sent: the server refused it'), findsOneWidget);
    final style = tester
        .widget<Text>(find.text('Not sent: the server refused it'))
        .style!;
    expect(
      style.color,
      isNot(
        Theme.of(tester.element(find.byType(Scaffold).first)).colorScheme.error,
      ),
    );

    await tap(tester, find.text('Test message'));
    expect(find.text(deleteLabel), findsOneWidget);
    await tap(tester, find.text(deleteLabel));
    await settle(tester);
    expect(find.text('Test message'), findsNothing);
    expect(core.calls, contains('deleteMessage'));
  });

  // spec: app-ui/failed-send-is-readable
  testWidgets(
    'Retry on a failed text sends it again and clears the failed one',
    (tester) async {
      final core = FakeCoreService(storedUser: alice)
        ..messages = [
          message(
            1,
            ChatBody.text(text: 'Test message'),
            sent: ms(today(10, 0)),
            outgoing: true,
            status: const SendState.failed(reason: 'the message is too long'),
          ),
        ]
        ..readMarks[0] = 1;
      await openApp(tester, core);
      await tap(tester, find.text('Test message'));
      await tap(tester, find.text(retryTextLabel));
      await settle(tester);
      expect(core.calls, containsAll(['sendText', 'deleteMessage']));
      expect(find.text('Test message'), findsOneWidget);
      expect(find.textContaining('Not sent'), findsNothing);
    },
  );

  // spec: app-ui/image-bubble-and-viewer
  testWidgets('the picture viewer draws no bar border across the picture', (
    tester,
  ) async {
    await tester.pumpWidget(MaterialApp(home: ImageViewer(picture: _png)));
    final bar = tester.widget<AppBar>(find.byType(AppBar));
    expect(bar.shape, isA<RoundedRectangleBorder>());
  });

  // spec: local-notifications/one-unread-rule
  test('a game move refreshes the badge', () async {
    final core = FakeCoreService(storedUser: bob)
      ..summaryValue = const NotificationSummaryView(
        conversations: [],
        adminEvents: [],
        games: [],
        totalUnread: 0,
      );
    await core.open();
    final push = FakePush();
    final service = NotificationService(
      core: core,
      api: push,
      isForeground: () => true,
      badgeDelay: const Duration(milliseconds: 30),
      catchUpQuiet: const Duration(milliseconds: 30),
    )..start();
    await Future<void>.delayed(const Duration(milliseconds: 100));
    core.summaryValue = const NotificationSummaryView(
      conversations: [
        ConversationNotification(
          chatId: 7,
          kind: NotificationConversationKind.namedGroup,
          name: 'Work',
          unread: 1,
        ),
      ],
      adminEvents: [],
      games: [],
      totalUnread: 1,
    );
    core.emit(CoreEvent.gameChanged(chatId: 7, gameId: _gameId));
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(push.snapshots.last.badge, 1);
    await service.dispose();
  });
}
