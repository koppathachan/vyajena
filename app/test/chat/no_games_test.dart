// no-games: the Games screen on the Profile tab with one switch per game,
// hidden game views while a game is off, and pickers that leave out members
// who do not play (changes `no-games-switch` and `vyrds-games`), on the fake
// core.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/attach_grid.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/profile/games_screen.dart'
    show gamesRefereedText, gamesSeenText, vyrdsNoticeText;

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

const _pipopipette = Key('game-toggle-pipopipette');
const _vyrds = Key('game-toggle-vyrds');
const _bothGames = {GameName.pipopipette, GameName.vyrds};

/// Alice's device in a group of akira, alice and bob.
FakeCoreService aliceInGroup() =>
    FakeCoreService(storedUser: alice)
      ..memberDevices = const [
        MemberDevice(user: akira, device: '01'),
        MemberDevice(user: alice, device: '02'),
        MemberDevice(user: bob, device: '03'),
      ];

Future<void> scrollProfileTo(WidgetTester tester, Finder finder) =>
    tester.scrollUntilVisible(
      finder,
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );

Future<void> openGamesScreen(WidgetTester tester, FakeCoreService core) async {
  tall(tester);
  await openHome(tester, core);
  await openProfileTab(tester);
  await scrollProfileTo(tester, find.byKey(const Key('games-entry')));
  await tap(tester, find.byKey(const Key('games-entry')));
}

bool isOn(WidgetTester tester, Key key) =>
    tester.widget<SwitchListTile>(find.byKey(key)).value;

void main() {
  // spec: no-games/a-user-can-turn-games-off
  // spec: no-games/turning-games-off-resigns-unfinished-games
  testWidgets(
    'turning the last game off confirms, resigns, then shows it off',
    (tester) async {
      final core = aliceInGroup()
        ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
      await openGamesScreen(tester, core);
      expect(isOn(tester, _pipopipette), isTrue, reason: 'on by default');
      await tap(tester, find.byKey(_pipopipette));
      expect(find.byKey(const Key('games-off-confirm')), findsOneWidget);
      expect(find.textContaining('resign 1 unfinished game'), findsOneWidget);
      expect(find.textContaining('do not play Pipopipette'), findsOneWidget);
      await tap(tester, find.byKey(const Key('games-off-confirm-button')));
      expect(core.gamesOffOn, isTrue, reason: 'every game is off');
      expect(core.gamesResigned, 1);
      expect(isOn(tester, _pipopipette), isFalse);
    },
  );

  // spec: no-games/turning-games-off-resigns-unfinished-games
  testWidgets('cancelling the confirmation sends nothing', (tester) async {
    final core = aliceInGroup()
      ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_pipopipette));
    await tap(tester, find.text('Cancel'));
    expect(core.gameSwitchesSet, 0);
    expect(core.gamesOffOn, isFalse);
    expect(core.gamesResigned, 0);
    expect(isOn(tester, _pipopipette), isTrue);
  });

  // spec: no-games/a-game-group-admin-cannot-turn-games-off
  testWidgets('a game-group admin is told to close or hand over first', (
    tester,
  ) async {
    final core = aliceInGroup()..administeredGameGroups = ['Room'];
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_pipopipette));
    expect(find.byKey(const Key('games-off-admin')), findsOneWidget);
    expect(find.textContaining('Room'), findsWidgets);
    expect(find.textContaining('co-admin'), findsOneWidget);
    await tap(tester, find.text('OK'));
    expect(core.gameSwitchesSet, 0);
    expect(core.gamesOffOn, isFalse);
  });

  // spec: no-games/a-user-can-turn-games-off
  testWidgets('a server with both games lists two rows, Vyrds off', (
    tester,
  ) async {
    final core = aliceInGroup()..offeredGames = _bothGames;
    tall(tester);
    await openHome(tester, core);
    await openProfileTab(tester);
    await scrollProfileTo(tester, find.byKey(const Key('games-entry')));
    expect(
      find.byKey(const Key('games-toggle'), skipOffstage: false),
      findsNothing,
      reason: 'no single Games switch on the Profile tab',
    );
    await tap(tester, find.byKey(const Key('games-entry')));
    expect(find.byKey(const Key('games-screen')), findsOneWidget);
    expect(isOn(tester, _pipopipette), isTrue);
    expect(isOn(tester, _vyrds), isFalse);
    expect(find.textContaining(gamesSeenText), findsOneWidget);
  });

  // spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
  testWidgets('a referee that plays Pipopipette alone lists no Vyrds row', (
    tester,
  ) async {
    await openGamesScreen(tester, aliceInGroup());
    expect(find.byKey(_pipopipette), findsOneWidget);
    expect(find.byKey(_vyrds), findsNothing);
  });

  // spec: vyrds-games/turning-vyrds-on-shows-the-notice-first
  testWidgets('Vyrds turns on only after the notice is agreed to', (
    tester,
  ) async {
    final core = aliceInGroup()..offeredGames = _bothGames;
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_vyrds));
    expect(find.byKey(const Key('vyrds-notice')), findsOneWidget);
    expect(find.text(vyrdsNoticeText), findsOneWidget);
    expect(core.gameSwitchesSet, 0, reason: 'nothing is sent before agreeing');
    await tap(tester, find.byKey(const Key('vyrds-notice-agree')));
    expect(core.vyrdsOn, isTrue);
    expect(isOn(tester, _vyrds), isTrue);
    expect(isOn(tester, _pipopipette), isTrue);
  });

  // spec: vyrds-games/turning-vyrds-on-shows-the-notice-first
  testWidgets('backing out of the Vyrds notice sends nothing', (tester) async {
    final core = aliceInGroup()..offeredGames = _bothGames;
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_vyrds));
    await tap(tester, find.text('Cancel'));
    expect(core.gameSwitchesSet, 0);
    expect(core.vyrdsOn, isFalse);
    expect(isOn(tester, _vyrds), isFalse);
  });

  // spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
  testWidgets(
    'turning Vyrds off lists its unfinished games, then resigns them',
    (tester) async {
      final core = aliceInGroup()
        ..offeredGames = _bothGames
        ..vyrdsOn = true
        ..unfinishedVyrds = [
          UnfinishedGameView(chatId: 0, gameId: _gameId),
          UnfinishedGameView(chatId: 1, gameId: _gameId),
        ];
      await openGamesScreen(tester, core);
      await tap(tester, find.byKey(_vyrds));
      expect(find.byKey(const Key('games-off-confirm')), findsOneWidget);
      expect(find.textContaining('resign 2 unfinished games'), findsOneWidget);
      expect(find.textContaining('do not play Vyrds'), findsOneWidget);
      expect(core.gameSwitchesSet, 0, reason: 'nothing is sent before a yes');
      await tap(tester, find.byKey(const Key('games-off-confirm-button')));
      expect(core.vyrdsOn, isFalse);
      expect(core.vyrdsResigned, 2);
      expect(core.gamesResigned, 0, reason: 'Pipopipette games stay');
      expect(isOn(tester, _vyrds), isFalse);
      expect(isOn(tester, _pipopipette), isTrue);
    },
  );

  // spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
  testWidgets('cancelling the Vyrds confirmation sends nothing', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..offeredGames = _bothGames
      ..vyrdsOn = true
      ..unfinishedVyrds = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_vyrds));
    expect(find.textContaining('resign 1 unfinished game'), findsOneWidget);
    await tap(tester, find.text('Cancel'));
    expect(core.gameSwitchesSet, 0);
    expect(core.vyrdsOn, isTrue);
    expect(core.vyrdsResigned, 0);
    expect(isOn(tester, _vyrds), isTrue);
  });

  // spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
  testWidgets('Vyrds with no unfinished game turns off like any switch', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..offeredGames = _bothGames
      ..vyrdsOn = true
      ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_vyrds));
    expect(
      find.textContaining('unfinished game'),
      findsNothing,
      reason: 'a Pipopipette game is not a Vyrds game to resign',
    );
    expect(find.textContaining('do not play Vyrds'), findsOneWidget);
    await tap(tester, find.byKey(const Key('games-off-confirm-button')));
    expect(core.vyrdsOn, isFalse);
    expect(core.gamesResigned, 0);
    expect(isOn(tester, _vyrds), isFalse);
  });

  // spec: no-games/each-game-has-its-own-switch
  testWidgets('Pipopipette off with Vyrds on changes Pipopipette alone', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..offeredGames = _bothGames
      ..vyrdsOn = true
      ..administeredGameGroups = ['Room']
      ..unfinished = [UnfinishedGameView(chatId: 0, gameId: _gameId)];
    await openGamesScreen(tester, core);
    await tap(tester, find.byKey(_pipopipette));
    expect(
      find.byKey(const Key('games-off-admin')),
      findsNothing,
      reason: 'another game stays on, so the admin rule does not apply',
    );
    await tap(tester, find.byKey(const Key('games-off-confirm-button')));
    expect(core.pipopipetteOffOn, isTrue);
    expect(core.gamesOffOn, isFalse);
    expect(core.gamesResigned, 1);
    expect(isOn(tester, _pipopipette), isFalse);
    expect(isOn(tester, _vyrds), isTrue);
  });

  // spec: no-games/each-game-has-its-own-switch
  testWidgets('with Pipopipette alone off the lobby shows no game surface', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..offeredGames = _bothGames
      ..vyrdsOn = true
      ..pipopipetteOffOn = true;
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

  // spec: no-games/each-game-has-its-own-switch
  testWidgets('the new-game picker leaves out a member with Pipopipette off', (
    tester,
  ) async {
    final core = aliceInGroup()..pipopipetteOffUsers.add('bob');
    await openApp(tester, core);
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    expect(find.byKey(const Key('invite-bob')), findsNothing);
    expect(find.byKey(const Key('invite-akira')), findsOneWidget);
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
  testWidgets('a server with no referee shows no Games entry', (tester) async {
    tall(tester);
    await openHome(tester, aliceInGroup()..gamesOfferedOn = false);
    await openProfileTab(tester);
    // The Games entry sits right above Notifications: scrolled to it, the
    // entry would be built.
    await scrollProfileTo(tester, find.text('Notifications'));
    expect(
      find.byKey(const Key('games-entry'), skipOffstage: false),
      findsNothing,
    );
  });

  // spec: no-games/games-are-hidden-from-an-opted-out-user
  testWidgets('with games on the same lobby game shows in the bar', (
    tester,
  ) async {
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
  testWidgets('the Games screen says games in a chat are refereed', (
    tester,
  ) async {
    await openGamesScreen(tester, aliceInGroup());
    expect(find.textContaining(gamesRefereedText), findsOneWidget);
  });
}
