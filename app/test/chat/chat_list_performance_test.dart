// app-shell: Chats list efficiency (change `chat-list-performance`). The list
// builds rows lazily and reuses cached previews, re-querying the core only for
// a conversation whose newest message changed.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'chat_list_redesign_test.dart' show carol, dm;
import 'dms_test.dart' show aliceInGroup;

final _now = DateTime.now().millisecondsSinceEpoch;

/// The chat ids the Chats LIST re-queried (it uses `historyIn(chatId, 1)`),
/// isolated from the group chat model's larger-limit history reads.
List<int> _listQueries(FakeCoreService core) => [
  for (final c in core.historyInCalls)
    if (c.limit == 1) c.chatId,
];

ChatMessage _received(int chatId, UserRef sender, String text) => ChatMessage(
  id: 9000 + chatId,
  chatId: chatId,
  sender: sender,
  senderDevice: '03',
  outgoing: false,
  ownUser: false,
  body: ChatBody.text(text: text),
  mentions: const [],
  mentionsMe: false,
  reply: null,
  sentAtMs: _now,
  acceptedAtMs: _now,
  status: null,
);

void main() {
  // spec: app-shell/chats-list-efficiency
  testWidgets('a mute-prefs reload reuses cached previews and issues no new '
      'historyIn', (tester) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now - 3600 * 1000
      ..dmChats = [dm(1, bob, at: _now), dm(2, carol, at: _now - 1000)];
    await openHome(tester, core);
    final before = _listQueries(core).length;
    expect(before, greaterThan(0), reason: 'first load fetches previews');

    core.emit(const CoreEvent.mutePrefsChanged());
    await settle(tester);

    expect(
      _listQueries(core).sublist(before),
      isEmpty,
      reason: 'an unchanged list must not re-query any preview',
    );
  });

  // spec: app-shell/chats-list-efficiency
  testWidgets('a send-status reload reuses cached previews and issues no new '
      'historyIn', (tester) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now
      ..dmChats = [dm(1, bob, at: _now)];
    await openHome(tester, core);
    final before = _listQueries(core).length;

    core.emit(const CoreEvent.sendStatus(id: 1, status: SendState.accepted()));
    await settle(tester);

    expect(_listQueries(core).sublist(before), isEmpty);
  });

  // spec: app-shell/chats-list-efficiency
  testWidgets('a profile change re-queries the cached previews', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now - 3600 * 1000
      ..dmChats = [dm(1, bob, at: _now), dm(2, carol, at: _now - 1000)];
    await openHome(tester, core);
    final before = _listQueries(core).length;

    core.emit(const CoreEvent.profileChanged(user: bob, displayName: 'Bobby'));
    await settle(tester);

    expect(
      _listQueries(core).sublist(before),
      containsAll(const [1, 2]),
      reason: 'a preview may name the renamed user, so none is reused',
    );
  });

  // spec: app-shell/chats-list-efficiency
  testWidgets('a new message re-queries only its own conversation', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now - 3600 * 1000
      ..dmChats = [dm(1, bob, at: _now), dm(2, carol, at: _now - 1000)];
    await openHome(tester, core);
    final before = _listQueries(core).length;

    // A new message arrives in Bob's DM (chat 1) only.
    core.messages.add(_received(1, bob, 'see you at 5'));
    core.emit(CoreEvent.message(message: _received(1, bob, 'see you at 5')));
    await settle(tester);

    expect(
      _listQueries(core).sublist(before),
      const [1],
      reason: 'only the chat whose message arrived is re-queried',
    );
  });

  // spec: app-shell/chats-list-efficiency
  testWidgets('off-screen conversation rows are built lazily', (tester) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now
      ..dmChats = [
        for (var i = 1; i <= 40; i++)
          dm(
            i,
            UserRef(username: 'u$i', serverId: 'chat'),
            at: _now - i * 1000,
          ),
      ];
    await openHome(tester, core);

    final farRow = find.byKey(const ValueKey('chat-40'));
    expect(
      farRow,
      findsNothing,
      reason: 'a far-down row is not built until scrolled into view',
    );

    await tester.scrollUntilVisible(farRow, 300);
    expect(farRow, findsOneWidget);
  });
}
