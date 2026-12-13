// la-pipopipette: widget tests for the in-chat game card, board and new-game
// flow, on the fake core (change `la-pipopipette`).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/message_tile.dart' show unsupportedText;
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

/// A group of alice (me), bob and akhil.
FakeCoreService group() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: akhil, device: '04'),
  ];

/// Pumps a lone [GameCard] over [core] for the game already set in it.
Future<void> pumpCard(WidgetTester tester, FakeCoreService core) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: GameCard(core: core, chatId: 0, gameId: _gameId),
      ),
    ),
  );
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

void main() {
  // spec: la-pipopipette/starting-a-game
  testWidgets('new-game flow starts a game and shows its card', (tester) async {
    final core = group();
    await openApp(tester, core);
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
    await tap(tester, find.byKey(const Key('invite-bob')));
    await tap(tester, find.byKey(const Key('new-game-start')));

    expect(core.calls, contains('startGame'));
    final args = core.args['startGame']! as ({
      int chatId,
      int boxRows,
      int boxCols,
      List<UserRef> invitees,
      int openSeats,
      int moveTimeoutMs,
    });
    expect(args.invitees.map((u) => u.username), contains('bob'));
    expect(args.openSeats, 0);
    expect(find.byKey(const Key('game-card')), findsOneWidget);
  });

  // spec: la-pipopipette/joining-and-activation
  testWidgets('an invitee or open seat offers Join, which joins', (
    tester,
  ) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [bob, alice],
        waiting: true,
        youCanJoin: true,
        joined: 1,
        openSeats: 1,
        starter: bob,
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-join')), findsOneWidget);
    await tester.tap(find.byKey(const Key('game-join')));
    await tester.pump();
    expect(core.calls, contains('joinGame'));
  });

  // spec: la-pipopipette/joining-and-activation
  testWidgets('the starter can Start now once two have joined', (tester) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        waiting: true,
        youArePlayer: true,
        youCanBegin: true,
        joined: 2,
        openSeats: 2,
        starter: alice,
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-begin')), findsOneWidget);
    await tester.tap(find.byKey(const Key('game-begin')));
    await tester.pump();
    expect(core.calls, contains('beginGame'));
  });

  // spec: la-pipopipette/making-a-move-and-capturing-boxes
  testWidgets('tapping an edge on your turn sends the move', (tester) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        yourTurn: true,
        playerOnTurn: alice,
      ),
    );
    await pumpCard(tester, core);
    await tester.tap(find.byKey(const Key('edge-H-0-0')));
    await tester.pump();
    expect(core.calls, contains('playMove'));
    final args = core.args['playMove']! as ({
      int chatId,
      String gameId,
      GameOrientation orientation,
      int row,
      int col,
    });
    expect(args.orientation, GameOrientation.horizontal);
    expect((args.row, args.col), (0, 0));
  });

  // spec: la-pipopipette/non-player-members-may-spectate
  testWidgets('a spectator sees a read-only board with no move targets', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: akhil); // not a player
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        playerOnTurn: alice,
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
    expect(find.byKey(const Key('edge-H-0-0')), findsNothing);
  });

  // spec: la-pipopipette/board-size-and-player-count-bounds
  testWidgets('a rectangular board renders and a large board pans and zooms', (
    tester,
  ) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        boxCols: 3,
        boxRows: 7, // non-square
        playerOnTurn: alice,
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
    expect(find.byType(InteractiveViewer), findsOneWidget);

    // A 16×16 board is far larger than the screen but must not overflow — the
    // viewport fits it and the user pans/zooms.
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        boxCols: 16,
        boxRows: 16,
        playerOnTurn: alice,
      ),
    );
    await tester.pump();
    await tester.pump();
    expect(tester.takeException(), isNull);
    expect(find.byType(InteractiveViewer), findsOneWidget);
  });

  // spec: la-pipopipette/finishing-a-game-and-declaring-the-result
  testWidgets('a finished game shows the winner', (tester) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        finished: true,
        scores: const [
          GameScoreView(user: alice, boxes: 1),
          GameScoreView(user: bob, boxes: 3),
        ],
        outcome: const GameOutcomeView.winner(user: bob),
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-result')), findsOneWidget);
    expect(find.text('bob wins'), findsOneWidget);
  });

  // spec: la-pipopipette/optional-per-move-clock
  testWidgets('a clock shows a countdown and reports a timeout once past', (
    tester,
  ) async {
    final now = DateTime.now().millisecondsSinceEpoch;
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        playerOnTurn: bob,
        moveTimeoutMs: 1000,
        turnDeadlineMs: now + 5000,
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-countdown')), findsOneWidget);

    // The deadline passes: the player's device reports the expiry.
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        playerOnTurn: bob,
        moveTimeoutMs: 1000,
        turnDeadlineMs: now - 1000,
      ),
    );
    await tester.pump(); // let the card reload the past-deadline view
    await tester.pump(const Duration(seconds: 1)); // the ticker fires
    expect(core.calls, contains('claimTimeout'));
  });

  // spec: la-pipopipette/older-clients-degrade-gracefully
  testWidgets('a client without game support shows the update placeholder', (
    tester,
  ) async {
    final core = group();
    // An older client decodes an unknown body as unsupported.
    core.messages.add(
      ChatMessage(
        id: 1,
        chatId: 0,
        sender: bob,
        senderDevice: '03',
        outgoing: false,
        ownUser: false,
        body: const ChatBody.unsupported(),
        mentions: const [],
        mentionsMe: false,
        acceptedAtMs: 1,
      ),
    );
    await openApp(tester, core);
    expect(find.text(unsupportedText), findsOneWidget);
  });
}
