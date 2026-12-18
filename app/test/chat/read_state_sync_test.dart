// client-runtime: Read cursor and mentions converge across devices (change
// `cross-device-read-state`). When another of the user's devices reads a chat,
// the core moves this device's read mark and emits ChatRead and ChatsChanged:
// the chat list drops the badge and the mention mark, and the posted
// notifications and the app badge follow. The same on the phone and on macOS,
// which is one more device of the same user.
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

ChatSummary _dm({required int unread, required int mentions}) => ChatSummary(
  chatId: 1,
  kind: const ChatKindInfo.dm(peer: bob, waiting: false, closed: false),
  unread: unread,
  countsInTotal: true,
  unseenMentions: mentions,
  muted: false,
  historyFloor: false,
);

FakeCoreService _alice() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: akhil, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ]
  ..dmChats = [_dm(unread: 2, mentions: 1)];

/// The DM was read on Alice's other device: the core's counts drop and it
/// says so, as the engine does after merging a read-state update.
void _readElsewhere(FakeCoreService core) {
  core.dmChats = [_dm(unread: 0, mentions: 0)];
  core.emit(const CoreEvent.chatRead(chatId: 1));
  core.emit(const CoreEvent.chatsChanged());
}

void main() {
  for (final platform in [
    TargetPlatform.iOS,
    TargetPlatform.android,
    TargetPlatform.macOS,
  ]) {
    // spec: client-runtime/read-cursor-and-mentions-converge-across-devices
    testWidgets('a chat read on another device loses its badge and mention '
        'mark (${platform.name})', (tester) async {
      debugDefaultTargetPlatformOverride = platform;
      try {
        final core = _alice();
        await openHome(tester, core);
        expect(find.byKey(const ValueKey('chat-unread-1')), findsOneWidget);
        expect(find.byKey(const ValueKey('chat-mentions-1')), findsOneWidget);

        _readElsewhere(core);
        await settle(tester);

        expect(find.byKey(const ValueKey('chat-unread-1')), findsNothing);
        expect(find.byKey(const ValueKey('chat-mentions-1')), findsNothing);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    // spec: client-runtime/read-cursor-and-mentions-converge-across-devices
    test('a chat read on another device clears its notifications and the '
        'badge (${platform.name})', () async {
      debugDefaultTargetPlatformOverride = platform;
      try {
        final core = FakeCoreService(storedUser: alice)
          ..summaryValue = const NotificationSummaryView(
            conversations: [
              ConversationNotification(
                chatId: 1,
                kind: NotificationConversationKind.dm,
                unread: 2,
              ),
            ],
            adminEvents: [],
            games: [],
            totalUnread: 2,
          );
        await core.open();
        final push = FakePush();
        final service = NotificationService(
          core: core,
          api: push,
          isForeground: () => false,
          quiet: const Duration(milliseconds: 20),
          limit: const Duration(seconds: 2),
        )..start();

        core.summaryValue = const NotificationSummaryView(
          conversations: [],
          adminEvents: [],
          games: [],
          totalUnread: 0,
        );
        _readElsewhere(core);
        await pumpEventQueue();

        expect(push.clearedConversations, contains(1));
        expect(push.snapshots.last.badge, 0);
        expect(push.snapshots.last.lines, isEmpty);
        await service.dispose();
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });
  }
}
