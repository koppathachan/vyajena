// app-ui: Notify for messages that arrive in the background (change
// `notify-after-background`). A message the still-connected app receives after
// it left the foreground gets no push from the server, so the app announces it
// itself when it raises an unread count. Over the fake core and a fake phone.
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

const delay = Duration(milliseconds: 30);

NotificationSummaryView lobby(int unread) => NotificationSummaryView(
  conversations: [
    if (unread > 0)
      ConversationNotification(
        chatId: 0,
        kind: NotificationConversationKind.lobby,
        unread: unread,
      ),
  ],
  adminEvents: const [],
  games: const [],
  totalUnread: unread,
);

Future<(FakeCoreService, FakePush, NotificationService)> backgrounded({
  PushPlatform platform = PushPlatform.fcm,
  int unread = 0,
}) async {
  final core = FakeCoreService(storedUser: bob)..summaryValue = lobby(unread);
  await core.open();
  final push = FakePush(platform: platform);
  final service = NotificationService(
    core: core,
    api: push,
    isForeground: () => false,
    backgroundDelay: delay,
  )..start();
  await service.watchBackground();
  return (core, push, service);
}

/// Alice's message arrives and the lobby's unread count becomes [unread].
void arrive(FakeCoreService core, int unread) {
  core.summaryValue = lobby(unread);
  core.receive(alice, 'hi');
}

Future<void> settle() => Future<void>.delayed(delay * 4);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('a message just after leaving the app is announced', () async {
    final (core, push, service) = await backgrounded();
    arrive(core, 1);
    await settle();
    expect(push.shown.single.lines.map((l) => l.text), ['1 new in the lobby']);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('a burst is announced once, with the new count', () async {
    final (core, push, service) = await backgrounded(unread: 1);
    arrive(core, 2);
    arrive(core, 3);
    await settle();
    expect(push.shown.single.lines.map((l) => l.text), ['3 new in the lobby']);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('a message in a chat that may not notify (muted, closed, or already '
      'read) is not announced', () async {
    final (core, push, service) = await backgrounded();
    // Not in the summary: the core leaves muted and closed chats out.
    core.summaryValue = lobby(0);
    core.receive(alice, 'hi');
    await settle();
    expect(push.shown, isEmpty);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('a message that arrived just before leaving and is still unread is '
      'announced', () async {
    final core = FakeCoreService(storedUser: bob)..summaryValue = lobby(0);
    await core.open();
    final push = FakePush();
    final service = NotificationService(
      core: core,
      api: push,
      isForeground: () => false,
      backgroundDelay: delay,
    )..start();
    arrive(core, 1);
    await service.watchBackground();
    await settle();
    expect(push.shown.single.lines.map((l) => l.text), ['1 new in the lobby']);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('leaving twice (inactive, then paused) keeps what arrived in '
      'between', () async {
    final (core, push, service) = await backgrounded();
    arrive(core, 1);
    await service.watchBackground();
    await settle();
    expect(push.shown.single.lines.map((l) => l.text), ['1 new in the lobby']);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('back in the app, nothing is announced', () async {
    final (core, push, service) = await backgrounded();
    service.stopWatching();
    arrive(core, 1);
    await settle();
    expect(push.shown, isEmpty);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('each later message is announced again', () async {
    final (core, push, service) = await backgrounded();
    arrive(core, 1);
    await settle();
    arrive(core, 2);
    await settle();
    expect(push.shown.map((n) => n.lines.single.text), [
      '1 new in the lobby',
      '2 new in the lobby',
    ]);
    await service.dispose();
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test('iOS announces while the core runs, or after it stopped while the '
      'phone is unlocked, and never reads a locked phone\'s store', () async {
    var (core, push, service) = await backgrounded(platform: PushPlatform.apns);
    arrive(core, 1);
    await settle();
    expect(push.shown, hasLength(1));
    await service.dispose();

    for (final unlocked in [true, false]) {
      core = FakeCoreService(storedUser: bob)..summaryValue = lobby(0);
      await core.open();
      push = FakePush(platform: PushPlatform.apns);
      service = NotificationService(
        core: core,
        api: push,
        isForeground: () => false,
        backgroundDelay: delay,
        storeReadable: () async => unlocked,
      )..start();
      await service.watchBackground();
      await core.stop();
      core.calls.clear();
      arrive(core, 1);
      await settle();
      expect(push.shown, hasLength(unlocked ? 1 : 0));
      if (!unlocked) {
        expect(core.calls, isNot(contains('notificationSummary')));
      }
      await service.dispose();
    }
  });

  // spec: app-ui/notify-for-messages-that-arrive-in-the-background
  test(
    'a message waiting to be announced is posted before the core stops',
    () async {
      final (core, push, service) = await backgrounded(
        platform: PushPlatform.apns,
      );
      arrive(core, 1);
      // The event is handled; the core stops before the delay ends (iOS then
      // suspends the app).
      await Future<void>.delayed(Duration.zero);
      await core.stop();
      expect(push.shown, hasLength(1));
      await service.dispose();
    },
  );
}
