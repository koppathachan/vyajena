// app-ui: In-app message cue (change `inapp-message-cue`). A message in a chat
// that is not on screen gives a banner and the receive sound while the app is in
// front, and is not announced again when the app leaves.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/cue_banner.dart';
import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

const delay = Duration(milliseconds: 30);

NotificationSummaryView summary(int chat, int unread) =>
    NotificationSummaryView(
      conversations: [
        if (unread > 0)
          ConversationNotification(
            chatId: chat,
            kind: NotificationConversationKind.namedGroup,
            name: 'Work',
            unread: unread,
          ),
      ],
      adminEvents: const [],
      games: const [],
      totalUnread: unread,
    );

class Harness {
  Harness(this.core, this.push, this.service);
  final FakeCoreService core;
  final FakePush push;
  final NotificationService service;
  final List<(InAppCue, bool)> cues = [];
  Set<int> open = {};
  bool foreground = true;
}

Future<Harness> start({bool sound = true, bool caughtUp = true}) async {
  final core = FakeCoreService(storedUser: bob)..summaryValue = summary(7, 1);
  await core.open();
  final push = FakePush();
  late Harness h;
  final service = NotificationService(
    core: core,
    api: push,
    isForeground: () => h.foreground,
    backgroundDelay: delay,
    catchUpQuiet: delay,
    badgeDelay: delay,
    sounds: () async => sound ? const ThemeSounds('lavender') : ThemeSounds.none,
    senderName: (u) async => 'Alice',
    isChatOpen: (id) => h.open.contains(id),
    onCue: (cue, {required sound}) => h.cues.add((cue, sound)),
  )..start();
  h = Harness(core, push, service);
  if (caughtUp) await pause();
  return h;
}

Future<void> pause() => Future<void>.delayed(delay * 3);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  // spec: app-ui/in-app-message-cue
  test('a message in another chat shows a cue with the sound', () async {
    final h = await start();
    h.core.receive(alice, 'hi', chatId: 7);
    await pause();
    final (cue, sound) = h.cues.single;
    expect(cue.chatId, 7);
    expect(cue.sender, 'Alice');
    expect(cue.text, '1 new in Work');
    expect(sound, isTrue);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('sound off: banner only', () async {
    final h = await start(sound: false);
    h.core.receive(alice, 'hi', chatId: 7);
    await pause();
    expect(h.cues.single.$2, isFalse);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('no cue for the open chat, a muted chat or a game move', () async {
    final h = await start();
    h.open = {7};
    h.core.receive(alice, 'hi', chatId: 7);
    h.open = {};
    // A muted chat is not in the summary.
    h.core.summaryValue = summary(7, 0);
    h.core.receive(alice, 'hi', chatId: 8);
    h.core.emit(CoreEvent.gameChanged(chatId: 7, gameId: _id));
    await pause();
    expect(h.cues, isEmpty);
    await h.service.dispose();
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  test('the referee\'s result of a Vyrds game gives no cue', () async {
    final h = await start();
    h.core.endVyrdsGame(7, _id);
    await pause();
    expect(h.cues, isEmpty);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('no cue for the user\'s own message', () async {
    final h = await start();
    final m = h.core.receive(alice, 'x', chatId: 7, emitEvent: false);
    h.core.emit(
      CoreEvent.message(
        message: ChatMessage(
          id: m.id,
          chatId: 7,
          sender: bob,
          senderDevice: 'ab12',
          outgoing: false,
          ownUser: true,
          body: m.body,
          mentions: const [],
          mentionsMe: false,
          acceptedAtMs: 1,
        ),
      ),
    );
    await pause();
    expect(h.cues, isEmpty);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('a burst plays one sound', () async {
    final h = await start();
    h.core.receive(alice, 'a', chatId: 7);
    h.core.receive(alice, 'b', chatId: 7);
    await pause();
    expect(h.cues.map((c) => c.$2), [true, false]);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('a cued message is not announced again in the background', () async {
    final h = await start();
    h.core.receive(alice, 'hi', chatId: 7);
    await pause();
    h.foreground = false;
    await h.service.watchBackground();
    await pause();
    expect(h.push.shown, isEmpty);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  test('an uncued message keeps the background announcement', () async {
    final h = await start();
    h.open = {7};
    h.core.receive(alice, 'hi', chatId: 7);
    await pause();
    h.foreground = false;
    await h.service.watchBackground();
    await pause();
    expect(h.cues, isEmpty);
    expect(h.push.shown.single.lines.single.chatId, 7);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-cue-only-for-live-messages
  test('backlog delivered at start raises no cue', () async {
    final h = await start(caughtUp: false);
    h.core.receive(alice, 'old 1', chatId: 7);
    h.core.receive(alice, 'old 2', chatId: 7);
    await pause();
    expect(h.cues, isEmpty);
    // Once quiet, a live message cues.
    h.core.receive(alice, 'live', chatId: 7);
    await pause();
    expect(h.cues, hasLength(1));
    await h.service.dispose();
  });

  // spec: app-ui/in-app-cue-only-for-live-messages
  test('backlog after a reconnect raises no cue', () async {
    final h = await start();
    h.core.emit(const CoreEvent.connection(status: ConnectionStatus.connected));
    for (var i = 0; i < 3; i++) {
      h.core.receive(alice, 'queued $i', chatId: 7);
      await Future<void>.delayed(delay ~/ 2);
    }
    await pause();
    expect(h.cues, isEmpty);
    h.core.receive(alice, 'live', chatId: 7);
    await pause();
    expect(h.cues, hasLength(1));
    await h.service.dispose();
  });

  // spec: local-notifications/one-unread-rule
  test('the badge follows a message and a read while in front', () async {
    final h = await start();
    h.core.receive(alice, 'hi', chatId: 7);
    await pause();
    expect(h.push.snapshots.last.badge, 1);
    h.core.summaryValue = summary(7, 0);
    h.core.emit(const CoreEvent.chatRead(chatId: 7));
    await pause();
    expect(h.push.snapshots.last.badge, 0);
    await h.service.dispose();
  });

  // spec: app-ui/in-app-message-cue
  testWidgets('tapping the banner opens that chat', (tester) async {
    final banners = CueBanners();
    int? opened;
    await tester.pumpWidget(
      MaterialApp(
        home: CueBannerOverlay(
          banners: banners,
          onOpen: (id) => opened = id,
          child: const SizedBox.expand(),
        ),
      ),
    );
    banners.show(
      const InAppCue(chatId: 7, sender: 'Alice', text: '1 new in Work'),
    );
    banners.show(
      const InAppCue(chatId: 7, sender: 'Alice', text: '2 new in Work'),
    );
    await tester.pump();
    expect(find.text('Alice'), findsOneWidget);
    expect(find.text('2 new in Work'), findsOneWidget);
    await tester.tap(find.text('Alice'));
    await tester.pump();
    expect(opened, 7);
    expect(find.text('Alice'), findsNothing);
    await tester.pump(kCueBannerTime);
    banners.dispose();
  });
}

final _id = Uint8List.fromList(List<int>.filled(16, 1));
