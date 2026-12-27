// hidden-game-groups, service-accounts (change `service-class-referee`): games
// are played in a chat's hidden game group and shown in the chat; the app offers
// no "New game group" and no "Add referee", and shows the referee only as
// "Referee" with its mark. Over the fake core.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const referee = UserRef(username: 'referee', serverId: 'game');

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

ChatSummary weekend() => const ChatSummary(
  chatId: 100,
  kind: ChatKindInfo.group(name: 'Weekend', closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

/// The admin akira, in "Weekend" with alice and bob.
FakeCoreService adminInWeekend() => FakeCoreService(storedUser: akira)
  ..admin = true
  ..groupChats = [weekend()]
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ]
  ..groupMemberDevices = {
    100: const [
      MemberDevice(user: akira, device: '01'),
      MemberDevice(user: alice, device: '02'),
    ],
  };

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

void main() {
  // spec: hidden-game-groups/hidden-game-groups-never-appear-in-any-list
  testWidgets('no New game group and no Add referee; a game in Weekend shows '
      'in Weekend', (tester) async {
    final core = adminInWeekend();
    core.setGame(
      100,
      core.gameView(
        gameId: _gameId,
        players: const [akira, alice],
        youArePlayer: true,
        active: true,
        playerOnTurn: alice,
      ),
    );
    await openHome(tester, core);
    expect(find.byKey(const ValueKey('chat-100')), findsOneWidget);

    await tap(tester, find.byKey(const Key('new-chat-fab')));
    expect(find.byKey(const Key('new-group')), findsOneWidget);
    expect(find.byKey(const Key('new-game-group')), findsNothing);
    expect(find.text('New game group'), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);

    await tap(tester, find.byKey(const ValueKey('chat-100')));
    expect(
      find.descendant(
        of: find.byKey(const Key('game-pinned-bar')),
        matching: find.byKey(Key('game-chip-${gameHex(_gameId)}')),
      ),
      findsOneWidget,
    );
    expect(find.byIcon(Icons.sports_esports_outlined), findsNothing);
    await tap(tester, find.byKey(const Key('group-menu')));
    expect(find.text('Add member'), findsOneWidget);
    expect(find.text('Add referee'), findsNothing);
  });

  // spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
  testWidgets(
    'a game waiting for the hidden game group shows Setting up game…',
    (tester) async {
      final core = FakeCoreService(storedUser: alice)..gamesSettingUp.add(0);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(body: GamePinnedBar(core: core, chatId: 0)),
        ),
      );
      await _settle(tester);
      expect(find.byKey(const Key('game-setting-up')), findsOneWidget);
      expect(find.text(gameSettingUpText), findsOneWidget);

      core.gamesSettingUp.clear();
      core.emit(const CoreEvent.chatsChanged());
      await _settle(tester);
      expect(find.byKey(const Key('game-setting-up')), findsNothing);
    },
  );

  // spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
  testWidgets('a game being set up can be cancelled', (tester) async {
    final core = FakeCoreService(storedUser: alice)..gamesSettingUp.add(0);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: GamePinnedBar(core: core, chatId: 0)),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byTooltip('Cancel game'));
    await _settle(tester);
    expect(core.calls, contains('dismissGameSetup'));
    expect(find.byKey(const Key('game-setting-up')), findsNothing);
  });

  // spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
  testWidgets('a game that could not be set up says so and a tap retries it', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)..gameSetupsFailed.add(0);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: GamePinnedBar(core: core, chatId: 0)),
      ),
    );
    await _settle(tester);
    expect(find.text(gameSetupFailedText), findsOneWidget);

    await tester.tap(find.byKey(const Key('game-setup-failed')));
    await _settle(tester);
    expect(core.calls, contains('retryGameSetup'));
    expect(find.byKey(const Key('game-setup-failed')), findsNothing);
    expect(find.byKey(const Key('game-setting-up')), findsOneWidget);
  });

  // spec: service-accounts/service-accounts-are-never-listed
  testWidgets('the game info shows the players and one Referee with the mark, '
      'never its profile name', (tester) async {
    final core = adminInWeekend()
      ..gameReferees[100] = referee
      ..displayNames = {
        'alice@chat': 'Ali (alice)',
        'referee@game': 'Mallory (referee)',
      }
      ..profiles = {'referee@game': const ProfileInfo(displayName: 'Mallory')};
    core.setGame(
      100,
      core.gameView(
        gameId: _gameId,
        players: const [akira, alice],
        youArePlayer: true,
        active: true,
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: GameBoardScreen(core: core, chatId: 100, gameId: _gameId),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byKey(const Key('game-info')));
    await _settle(tester);

    expect(find.byKey(const Key('game-info-sheet')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('game-info-player-alice')),
      findsOneWidget,
    );
    expect(find.text('Ali (alice)'), findsOneWidget);
    final entry = find.byKey(const Key('game-info-referee'));
    expect(entry, findsOneWidget);
    expect(
      find.descendant(of: entry, matching: find.text('Referee')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: entry, matching: find.byIcon(refereeMark)),
      findsOneWidget,
    );
    expect(find.textContaining('Mallory'), findsNothing);
    expect(
      find.byKey(const ValueKey('game-info-player-referee')),
      findsNothing,
    );
  });

  // spec: service-accounts/service-accounts-are-never-listed
  testWidgets('a game with no referee shows no Referee entry', (tester) async {
    final core = adminInWeekend();
    core.setGame(
      100,
      core.gameView(gameId: _gameId, players: const [akira, alice]),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: GameBoardScreen(core: core, chatId: 100, gameId: _gameId),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byKey(const Key('game-info')));
    await _settle(tester);
    expect(find.byKey(const Key('game-info-sheet')), findsOneWidget);
    expect(find.byKey(const Key('game-info-referee')), findsNothing);
  });

  // spec: no-games/admin-devices-remove-opted-out-members-from-game-groups
  testWidgets('removing a member who turned games off from the hidden game '
      'group shows in its chat', (tester) async {
    final core = adminInWeekend()..gameGroupParents[200] = 100;
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-100')));
    core.emit(const CoreEvent.gamesOffRemoved(chatId: 200, user: bob));
    await settle(tester);
    expect(
      find.textContaining('turned games off and was removed from games here'),
      findsOneWidget,
    );

    core.emit(const CoreEvent.gamesOffRemoved(chatId: 300, user: alice));
    await settle(tester);
    expect(find.textContaining('turned games off'), findsOneWidget);
  });
}
