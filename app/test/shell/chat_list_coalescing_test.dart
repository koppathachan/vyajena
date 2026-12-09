// app-shell: the Chats list coalesces a burst of core events into one load.
import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../chat/dms_test.dart' show dmWithBob;
import '../support/app.dart';
import '../support/fake_core_service.dart';

/// A core that counts the list's reads, and holds the first preview fetch
/// open (returning what it saw when it started) until [release] is called.
class CountingCore extends FakeCoreService {
  CountingCore() : super(storedUser: akhil);

  /// The list's newest-message fetches (limit 1) of the DM: one per load. The
  /// conversation models also read chats() and history, so those are not
  /// counted.
  int previewCalls = 0;
  Completer<void>? gate;

  void release() => gate?.complete();

  @override
  Future<List<ChatMessage>> historyIn(int chatId, int limit) async {
    if (limit == 1 && chatId == 1) previewCalls++;
    final snapshot = await super.historyIn(chatId, limit);
    final held = gate;
    if (held != null && !held.isCompleted) await held.future;
    return snapshot;
  }
}

void main() {
  // spec: app-shell/chats-list
  testWidgets('a burst of events during a load is one load plus one rerun, '
      'and nothing is dropped', (tester) async {
    // A DM's preview (the lobby shows a fixed label, not a preview).
    final core = CountingCore()..dmChats = [dmWithBob()];
    core.receive(bob, 'first', chatId: 1, emitEvent: false);
    await openHome(tester, core);
    expect(find.text('first'), findsOneWidget);
    final before = core.previewCalls;

    // The next load stalls on its preview fetch, holding a stale snapshot. A
    // new message in the DM forces that chat's preview to be re-read (a mute or
    // send-status change would reuse the cached preview, by design).
    core.gate = Completer<void>();
    core.receive(bob, 'second', chatId: 1);
    await tester.pump();
    expect(core.previewCalls - before, 1);

    // A burst arrives while that load is in flight.
    core.emit(const CoreEvent.sendStatus(id: 1, status: SendState.accepted()));
    core.emit(const CoreEvent.chatsChanged());
    core.receive(bob, 'third', chatId: 1);
    core.emit(const CoreEvent.chatsChanged());
    await tester.pump();
    // Held back: no extra load started for any of the five events.
    expect(core.previewCalls - before, 1);

    core.release();
    await settle(tester);

    // One in-flight load plus at most one rerun, not one per event.
    expect(core.previewCalls - before, 2);
    // The rerun saw the latest message: the stale snapshot did not win.
    expect(find.text('third'), findsOneWidget);
    expect(find.text('first'), findsNothing);
  });
}
