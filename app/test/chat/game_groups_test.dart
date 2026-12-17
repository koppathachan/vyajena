// app-game-groups: a game is played in a dedicated game group (a named group
// carrying the game marker, game-referee design D5) so a referee may observe
// it. The admin creates one; the chat screen marks it as a game room.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

ChatSummary group(int id, String? name) => ChatSummary(
  chatId: id,
  kind: ChatKindInfo.group(name: name, closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

FakeCoreService adminWithGroups() => FakeCoreService(storedUser: akhil)
  ..admin = true
  ..memberDevices = const [
    MemberDevice(user: akhil, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: carol, device: '04'),
  ]
  ..displayNames = {
    'alice@chat': 'Ali (alice)',
    'bob@chat': 'Bobby (bob)',
    'carol@chat': 'carol',
    'akhil@chat': 'akhil',
  };

void main() {
  // spec: app-game-groups/create-a-game-group
  testWidgets('the admin creates a dedicated game group and its players are '
      'added to it, not to a chat named group', (tester) async {
    final core = adminWithGroups();
    await openHome(tester, core);
    await tester.tap(find.byKey(const Key('new-chat-fab')));
    await settle(tester);
    await tap(tester, find.byKey(const Key('new-game-group')));
    // The screen tells the admin it is a dedicated game room.
    expect(find.byKey(const Key('new-game-group-note')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('new-group-name')), 'Arena');
    await tap(tester, find.byKey(const ValueKey('member-bob')));
    await tap(tester, find.byKey(const ValueKey('member-carol')));
    expect(find.byKey(const ValueKey('member-akhil')), findsNothing);
    await tap(tester, find.byKey(const Key('create-group-confirm')));
    await settle(tester);
    // A game group is created (never a chat named group), then the picked
    // players are added to it in turn.
    expect(core.args['createGameGroup'], ['Arena']);
    expect(core.calls, isNot(contains('createNamedGroup')));
    expect(core.addedToGroup, [(100, bob), (100, carol)]);
    // The new game room's screen opens, titled by its name.
    expect(
      find.descendant(of: find.byType(AppBar), matching: find.text('Arena')),
      findsOneWidget,
    );
  });

  // spec: app-game-groups/recognise-a-game-room
  testWidgets('a game room is marked with the game icon; a chat named group is '
      'not', (tester) async {
    final core = adminWithGroups()
      ..groupChats = [group(100, 'Arena'), group(101, 'Weekend')]
      ..gameChatIds = {100};
    await openHome(tester, core);

    await tap(tester, find.byKey(const ValueKey('chat-100')));
    await settle(tester);
    expect(
      find.descendant(
        of: find.byType(AppBar),
        matching: find.byIcon(Icons.sports_esports_outlined),
      ),
      findsOneWidget,
    );

    // Back to the list, open the plain named group: no game icon.
    await tap(tester, find.byTooltip('Back'));
    await settle(tester);
    await tap(tester, find.byKey(const ValueKey('chat-101')));
    await settle(tester);
    expect(
      find.descendant(
        of: find.byType(AppBar),
        matching: find.byIcon(Icons.sports_esports_outlined),
      ),
      findsNothing,
    );
  });

  // spec: app-game-groups/create-a-game-group
  testWidgets('a non-admin is offered no game-group entry', (tester) async {
    final core = FakeCoreService(storedUser: bob)
      ..admin = false
      ..namedGroups = true;
    await openHome(tester, core);
    await tester.tap(find.byKey(const Key('new-chat-fab')));
    await settle(tester);
    expect(find.byKey(const Key('new-game-group')), findsNothing);
  });
}
