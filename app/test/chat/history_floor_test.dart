// app-ui: A joining device makes missing history clear, and Unavailable
// transferred media shows a clear placeholder (change `device-history-sync`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/notice_tile.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

void main() {
  // spec: app-ui/a-joining-device-makes-missing-history-clear
  testWidgets('a freshly linked device shows the floor notice, not a blank '
      'chat', (tester) async {
    final core = FakeCoreService(storedUser: bob)..lobbyHistoryFloor = true;
    await openApp(tester, core);

    expect(find.text(historyFloorText), findsOneWidget);
    expect(find.text('No messages yet'), findsNothing);
  });

  // spec: app-ui/a-joining-device-makes-missing-history-clear
  testWidgets('the original device shows its history and no floor notice', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob);
    core.receive(akira, 'hello from before', emitEvent: false);
    await openApp(tester, core);

    expect(find.text('hello from before'), findsOneWidget);
    expect(find.text(historyFloorText), findsNothing);
  });

  // spec: app-ui/a-joining-device-makes-missing-history-clear
  testWidgets('the floor notice clears once history is backfilled', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)..lobbyHistoryFloor = true;
    await openApp(tester, core);
    expect(find.text(historyFloorText), findsOneWidget);

    core.receive(akira, 'backfilled hello', emitEvent: false);
    core.lobbyHistoryFloor = false;
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);

    expect(find.text('backfilled hello'), findsOneWidget);
    expect(find.text(historyFloorText), findsNothing);
  });

  // spec: app-ui/unavailable-media-placeholder
  testWidgets('a backfilled picture whose blob is gone shows the unavailable '
      'placeholder, keeps its caption, and never spins', (tester) async {
    final core = FakeCoreService(storedUser: bob);
    await openAppWithPictures(tester, core, FakePicker());
    final message = core.receiveImage(akira, caption: 'old beach');
    core.piPictures.remove(message.id);
    await settle(tester);

    await tap(tester, find.byKey(const Key('image-bubble')));

    expect(find.text(mediaExpiredText), findsOneWidget);
    expect(find.byKey(const Key('image-loading')), findsNothing);
    expect(find.byType(CircularProgressIndicator), findsNothing);
    expect(find.text('old beach'), findsOneWidget);
  });
}
