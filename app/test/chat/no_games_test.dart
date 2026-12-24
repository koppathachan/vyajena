// no-games: the "Games" switch on the Profile tab, hidden game views while
// games are off, and pickers that leave out opted-out members (change
// `no-games-switch`), on the fake core.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/attach_grid.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/profile/profile_screen.dart' show gamesRefereedText;

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

/// Alice's device in a group of akira, alice and bob.
FakeCoreService aliceInGroup() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ];

Future<void> openGamesSwitch(WidgetTester tester, FakeCoreService core) async {
  tall(tester);
  await openHome(tester, core);
  await openProfileTab(tester);
  await tester.scrollUntilVisible(
    find.byKey(const Key('games-toggle')),
    200,
    scrollable: find
        .descendant(
          of: find.byKey(const Key('profile-list')),
          matching: find.byType(Scrollable),
        )
        .first,
  );
}

void main() {
  // spec: no-games/a-user-can-turn-games-off
  // spec: no-games/turning-games-off-resigns-unfinished-games
  testWidgets('turning games off confirms, resigns, then shows games off', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesSwitch(tester, core);
    expect(
      tester
          .widget<SwitchListTile>(find.byKey(const Key('games-toggle')))
          .value,
      isTrue,
      reason: 'games are on by default',
    );
    await tap(tester, find.byKey(const Key('games-toggle')));
    expect(find.byKey(const Key('games-off-confirm')), findsOneWidget);
    expect(find.textContaining('resign 1 unfinished game'), findsOneWidget);
    expect(find.textContaining('do not play games'), findsWidgets);
    await tap(tester, find.byKey(const Key('games-off-confirm-button')));
    expect(core.gamesOffOn, isTrue);
    expect(core.gamesResigned, 1);
    expect(
      tester
          .widget<SwitchListTile>(find.byKey(const Key('games-toggle')))
          .value,
      isFalse,
    );
  });

  // spec: no-games/turning-games-off-resigns-unfinished-games
  testWidgets('cancelling the confirmation sends nothing', (tester) async {
    final core = aliceInGroup()
      ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesSwitch(tester, core);
    await tap(tester, find.byKey(const Key('games-toggle')));
    await tap(tester, find.text('Cancel'));
    expect(core.gamesOffOn, isFalse);
    expect(core.gamesResigned, 0);
  });

  // spec: no-games/a-game-group-admin-cannot-turn-games-off
  testWidgets('a game-group admin is told to close or hand over first', (
    tester,
  ) async {
    final core = aliceInGroup()..administeredGameGroups = ['Room'];
    await openGamesSwitch(tester, core);
    await tap(tester, find.byKey(const Key('games-toggle')));
    expect(find.byKey(const Key('games-off-admin')), findsOneWidget);
    expect(find.textContaining('Room'), findsWidgets);
    expect(find.textContaining('co-admin'), findsOneWidget);
    await tap(tester, find.text('OK'));
    expect(core.gamesOffOn, isFalse);
  });

  // spec: no-games/games-are-hidden-from-an-opted-out-user
  testWidgets('with games off the lobby shows no game card, bar or entry', (
    tester,
  ) async {
    final core = aliceInGroup()..gamesOffOn = true;
    core.receiveGame(
      bob,
      core.gameView(
        gameId: _gameId,
        players: const [bob],
        waiting: true,
        youCanJoin: true,
        joined: 1,
        starter: bob,
        openSeats: 1,
      ),
    );
    await openApp(tester, core);
    expect(find.byKey(const Key('game-card')), findsNothing);
    expect(find.byKey(const Key('game-pinned-bar')), findsNothing);
    expect(find.byKey(const Key('attach-game')), findsNothing);
  });

  // spec: hidden-game-groups/games-need-the-server-s-referee
  testWidgets('a server with no referee shows no game card, bar or entry', (
    tester,
  ) async {
    final core = aliceInGroup()..gamesOfferedOn = false;
    core.receiveGame(
      bob,
      core.gameView(
        gameId: _gameId,
        players: const [bob],
        waiting: true,
        youCanJoin: true,
        joined: 1,
        starter: bob,
        openSeats: 1,
      ),
    );
    await openApp(tester, core);
    expect(find.byKey(const Key('game-card')), findsNothing);
    expect(find.byKey(const Key('game-pinned-bar')), findsNothing);
    expect(find.byKey(const Key('attach-game')), findsNothing);
  });

  // spec: hidden-game-groups/games-need-the-server-s-referee
  testWidgets('a server with no referee shows no Games switch', (tester) async {
    tall(tester);
    await openHome(tester, aliceInGroup()..gamesOfferedOn = false);
    await openProfileTab(tester);
    // The Games section sits right above Notifications: scrolled to it, the
    // switch would be built.
    await tester.scrollUntilVisible(
      find.text('Notifications'),
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    expect(
      find.byKey(const Key('games-toggle'), skipOffstage: false),
      findsNothing,
    );
  });

  // spec: no-games/games-are-hidden-from-an-opted-out-user
  testWidgets('with games on the same lobby game shows in the bar', (tester) async {
    final core = aliceInGroup();
    core.receiveGame(
      bob,
      core.gameView(
        gameId: _gameId,
        players: const [bob, akira],
        active: true,
        playerOnTurn: bob,
      ),
    );
    await openApp(tester, core);
    expect(find.byKey(const Key('game-pinned-bar')), findsOneWidget);
  });

  // spec: no-games/others-devices-do-not-invite-an-opted-out-member
  testWidgets('the new-game picker leaves out a member with games off', (
    tester,
  ) async {
    final core = aliceInGroup()..gamesOffUsers.add('bob');
    await openApp(tester, core);
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
    expect(find.byKey(const Key('invite-bob')), findsNothing);
    expect(find.byKey(const Key('invite-akira')), findsOneWidget);
  });

  // spec: no-games/others-devices-do-not-invite-an-opted-out-member
  testWidgets('in a DM with a member who has games off the entry is disabled', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..gamesOffUsers.add('bob')
      ..dmChats = [
        const ChatSummary(
          chatId: 1,
          kind: ChatKindInfo.dm(peer: bob, waiting: false, closed: false),
          unread: 0,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ];
    await openApp(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await tap(tester, find.byKey(const Key('attach-image')));
    final entry = find.byKey(const Key('attach-game'));
    expect(tester.widget<AttachTile>(entry).enabled, isFalse);
    expect(find.textContaining('has games off'), findsOneWidget);
    await tap(tester, entry);
    expect(find.byKey(const Key('attachment-sheet')), findsOneWidget);
  });

  // spec: hidden-game-groups/the-games-switch-is-the-only-consent
  testWidgets('the games switch says games in a chat are refereed', (
    tester,
  ) async {
    await openGamesSwitch(tester, aliceInGroup());
    expect(find.textContaining(gamesRefereedText), findsOneWidget);
  });
}
