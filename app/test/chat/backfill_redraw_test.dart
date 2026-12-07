// app-ui: A joining device makes missing history clear — an open conversation
// refreshes live when a device-history-sync backfill lands.
//
// A backfill merge (device-history-sync) inserts earlier messages into the
// core's history and then emits ChatsChanged, not a per-message Message event.
// A conversation the user already has open must re-read the history on that
// event, so it stops showing "No messages yet" and shows the backfilled
// messages at once, rather than staying blank until the app restarts.
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

void main() {
  // spec: app-ui/a-joining-device-makes-missing-history-clear
  testWidgets('An open conversation redraws when a backfill lands via '
      'ChatsChanged', (tester) async {
    final core = FakeCoreService(storedUser: bob);
    await openApp(tester, core);

    // The freshly linked device holds no history yet: the open lobby is blank.
    expect(find.text('No messages yet'), findsOneWidget);
    expect(find.text('backfilled hello'), findsNothing);

    // A backfill merge inserts earlier messages WITHOUT a Message event, then
    // emits ChatsChanged, exactly as the device-history-sync merge does.
    core.receive(akhil, 'backfilled hello', emitEvent: false);
    core.receive(akhil, 'backfilled bye', emitEvent: false);
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);

    // The open conversation refreshed live: the messages are on screen and the
    // empty-state text is gone.
    expect(find.text('No messages yet'), findsNothing);
    expect(find.text('backfilled hello'), findsOneWidget);
    expect(find.text('backfilled bye'), findsOneWidget);
  });
}
