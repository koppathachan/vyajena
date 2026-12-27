// la-pipopipette: widget tests for the in-chat game surfaces — the pinned bar of
// active games, the full-screen board, the history card and the new-game flow —
// on the fake core (change `la-pipopipette`).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_board_geometry.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/message_tile.dart' show replyLabel, unsupportedText;
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

/// A group of alice (me), bob and akira.
FakeCoreService group() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: akira, device: '04'),
  ];

/// Pumps a lone [GameCard] over [core] for the set game: the result card the
/// finishing event re-posts, or with [result] false the `GameStart` anchor.
Future<void> pumpCard(WidgetTester tester, FakeCoreService core, {bool result = true}) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: GameCard(core: core, chatId: 0, gameId: _gameId, result: result),
      ),
    ),
  );
  await _settle(tester);
}

/// Pumps the full-screen [GameBoardScreen] over [core] for the set game.
Future<void> pumpScreen(WidgetTester tester, FakeCoreService core) async {
  await tester.pumpWidget(
    MaterialApp(home: GameBoardScreen(core: core, chatId: 0, gameId: _gameId)),
  );
  await _settle(tester);
}

/// Pumps a lone [GamePinnedBar] over [core], inside a Navigator so a chip tap can
/// open the full-screen board.
Future<void> pumpBar(WidgetTester tester, FakeCoreService core) async {
  await tester.pumpWidget(
    MaterialApp(home: Scaffold(body: GamePinnedBar(core: core, chatId: 0))),
  );
  await _settle(tester);
}

/// Taps the full-screen board at grid point ([col], [row]) (in cells from the
/// top-left dot) of a [cols]×[rows] board.
Future<void> tapEdge(
  WidgetTester tester, {
  required int cols,
  required int rows,
  required double col,
  required double row,
}) async {
  final rect = tester.getRect(find.byKey(const Key('game-board-input')));
  final cell = boardCell(rect.size, cols, rows);
  final origin = rect.topLeft + boardOrigin(rect.size, cols, rows, cell);
  await tester.tapAt(origin + Offset(col * cell, row * cell));
}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

void main() {
  // spec: la-pipopipette/starting-a-game
  testWidgets('new-game flow starts a game, bounded by the advertised cap', (tester) async {
    final core = group()..boardMaxRows = 6..boardMaxCols = 6;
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
    // The board picker never offers more than the advertised cap (6).
    expect(args.boxRows, lessThanOrEqualTo(6));
    expect(args.boxCols, lessThanOrEqualTo(6));
    // The game shows its history anchor and a chip in the pinned bar.
    expect(find.byKey(const Key('game-card')), findsOneWidget);
    expect(find.byKey(const Key('game-pinned-bar')), findsOneWidget);
  });

  // spec: la-pipopipette/joining-and-activation
  testWidgets('a named invitee is offered Join on the full-screen board', (tester) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [bob, alice],
        waiting: true,
        youCanJoin: true,
        youArePlayer: true,
        joined: 1,
        starter: bob,
      ),
    );
    await pumpScreen(tester, core);
    expect(find.byKey(const Key('game-join')), findsOneWidget);
    await tester.tap(find.byKey(const Key('game-join')));
    await tester.pump();
    expect(core.calls, contains('joinGame'));
  });

  // spec: la-pipopipette/joining-and-activation
  testWidgets('a non-player can claim an open seat with Join', (tester) async {
    final core = FakeCoreService(storedUser: akira); // not yet a player
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        waiting: true,
        youCanJoin: true,
        joined: 2,
        openSeats: 1,
        starter: alice,
      ),
    );
    await pumpScreen(tester, core);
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
    await pumpScreen(tester, core);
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
    await pumpScreen(tester, core);
    await tapEdge(tester, cols: 2, rows: 2, col: 0.5, row: 0);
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

  // spec: la-pipopipette/turn-order-across-two-or-more-players
  testWidgets('off your turn the board is read-only (no move targets)', (tester) async {
    final core = group();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        yourTurn: false, // bob's turn
        playerOnTurn: bob,
      ),
    );
    await pumpScreen(tester, core);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
    expect(find.byKey(const Key('game-board-input')), findsNothing);
    expect(find.text("bob's turn"), findsOneWidget);
  });

  // spec: la-pipopipette/non-player-members-may-spectate
  testWidgets('a spectator sees a read-only board with no move targets', (tester) async {
    final core = FakeCoreService(storedUser: akira); // not a player
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        playerOnTurn: alice,
      ),
    );
    await pumpScreen(tester, core);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
    expect(find.byKey(const Key('game-board-input')), findsNothing);
  });

  // spec: la-pipopipette/board-size-and-player-count-bounds
  testWidgets('a rectangular board renders and a large board pans and zooms', (tester) async {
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
    await pumpScreen(tester, core);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
    expect(find.byType(InteractiveViewer), findsOneWidget);

    // A 25×25 board (the hard ceiling) is far larger than the screen but must not
    // overflow — the viewport fits it and the user pans/zooms.
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        boxCols: 25,
        boxRows: 25,
        playerOnTurn: alice,
      ),
    );
    await _settle(tester);
    expect(tester.takeException(), isNull);
    expect(find.byType(InteractiveViewer), findsOneWidget);
  });

  // spec: la-pipopipette/optional-per-move-clock
  testWidgets('a clock shows a countdown and reports a timeout once past', (tester) async {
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
    await pumpScreen(tester, core);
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
    await tester.pump(); // let the watcher reload the past-deadline view
    await tester.pump(const Duration(seconds: 1)); // the ticker fires
    expect(core.calls, contains('claimTimeout'));
  });

  // spec: la-pipopipette/non-player-members-may-spectate
  testWidgets('tapping a pinned chip opens the full-screen board', (tester) async {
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
    await pumpBar(tester, core);
    final chip = find.byKey(Key('game-chip-${gameHex(_gameId)}'));
    expect(chip, findsOneWidget);
    await tester.tap(chip);
    await _settle(tester);
    expect(find.byKey(const Key('game-screen')), findsOneWidget);
    expect(find.byKey(const Key('game-board')), findsOneWidget);
  });

  // spec: la-pipopipette/two-devices-fold-to-the-same-board
  testWidgets('a move updates the pinned chip in place with no new bubble', (tester) async {
    final core = group();
    // The game starts active and waiting on alice's move.
    core.receiveGame(
      bob,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        yourTurn: true,
        playerOnTurn: alice,
      ),
    );
    await pumpBar(tester, core);
    expect(find.text('Your turn'), findsOneWidget);
    final messagesBefore = core.messages.length;

    // A move arrives (a gameChanged, not a message): the chip updates in place.
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        yourTurn: false,
        playerOnTurn: bob,
      ),
    );
    await _settle(tester);
    expect(find.byKey(Key('game-chip-${gameHex(_gameId)}')), findsOneWidget);
    expect(find.text("bob's turn"), findsOneWidget);
    expect(core.messages.length, messagesBefore, reason: 'a move posts no new bubble');
  });

  // spec: la-pipopipette/finishing-a-game-and-declaring-the-result
  testWidgets('a finished game leaves the bar and shows a winner summary card', (tester) async {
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
    // The pinned bar lists only live games, so a finished game is gone.
    await pumpBar(tester, core);
    expect(find.byKey(const Key('game-pinned-bar')), findsNothing);
    // The history card becomes the summary with the winner.
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-summary')), findsOneWidget);
    expect(find.byKey(const Key('game-result')), findsOneWidget);
    expect(find.text('bob wins'), findsOneWidget);
  });

  // spec: app-ui/a-finished-game-shows-a-first-person-result
  testWidgets('a finished game a player won shows a first-person "You win!" and '
      'score', (tester) async {
    final core = group();
    await core.open(); // populate core.user = alice (the local player)
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        finished: true,
        youArePlayer: true,
        scores: const [
          GameScoreView(user: alice, boxes: 5),
          GameScoreView(user: bob, boxes: 3),
        ],
        outcome: const GameOutcomeView.winner(user: alice),
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-you-result')), findsOneWidget);
    expect(find.text('You win!'), findsOneWidget);
    expect(find.text('You 5 – 3'), findsOneWidget);
  });

  // spec: app-ui/a-finished-game-shows-a-first-person-result
  testWidgets('a finished game a player lost shows "You lost"', (tester) async {
    final core = group();
    await core.open();
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        finished: true,
        youArePlayer: true,
        scores: const [
          GameScoreView(user: alice, boxes: 1),
          GameScoreView(user: bob, boxes: 3),
        ],
        outcome: const GameOutcomeView.winner(user: bob),
      ),
    );
    await pumpCard(tester, core);
    expect(find.text('You lost'), findsOneWidget);
    expect(find.text('You 1 – 3'), findsOneWidget);
  });

  // spec: app-ui/a-finished-game-shows-a-first-person-result
  testWidgets('a spectator sees the impersonal outcome, no first-person banner',
      (tester) async {
    final core = group();
    await core.open(); // alice is a spectator of bob vs akira
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [bob, akira],
        active: true,
        finished: true,
        youArePlayer: false,
        scores: const [
          GameScoreView(user: bob, boxes: 4),
          GameScoreView(user: akira, boxes: 0),
        ],
        outcome: const GameOutcomeView.winner(user: bob),
      ),
    );
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-you-result')), findsNothing);
    expect(find.text('bob wins'), findsOneWidget);
  });

  // spec: la-pipopipette/a-finished-game-re-posts-its-result-card
  testWidgets('a finished game shows its summary once: the start anchor stays a slim line',
      (tester) async {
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
    await pumpCard(tester, core, result: false);
    expect(find.byKey(const Key('game-summary')), findsNothing);
    expect(find.byKey(const Key('game-card-open')), findsOneWidget);
    expect(find.text('La Pipopipette · bob wins'), findsOneWidget);
    await pumpCard(tester, core);
    expect(find.byKey(const Key('game-summary')), findsOneWidget);
  });

  // spec: la-pipopipette/a-resign-applies-however-the-board-was-built
  // spec: game-exit/every-game-has-a-way-out-on-this-device
  testWidgets('before play begins the starter cancels and a player leaves', (tester) async {
    final core = group();
    await core.open(); // alice is the local user
    final waiting = core.gameView(
      gameId: _gameId,
      players: const [bob, alice],
      waiting: true,
      youArePlayer: true,
      joined: 2,
      openSeats: 1,
      starter: bob,
      exit: GameExitView.leave,
    );
    core.setGame(0, waiting);
    await pumpScreen(tester, core);
    expect(find.widgetWithText(TextButton, 'Leave game'), findsOneWidget);
    expect(find.text('Cancel game'), findsNothing);

    core.setGame(0, core.gameView(
      gameId: _gameId,
      players: const [alice, bob],
      waiting: true,
      youArePlayer: true,
      joined: 2,
      openSeats: 1,
      starter: alice,
      exit: GameExitView.cancel,
    ));
    await _settle(tester);
    expect(find.widgetWithText(TextButton, 'Cancel game'), findsOneWidget);
    await tester.tap(find.byKey(const Key('game-exit')));
    await tester.pump();
    expect(core.calls, contains('exitGame'));
  });

  // spec: la-pipopipette/a-game-card-can-be-replied-to
  testWidgets('a game card can be replied to like any message', (tester) async {
    final core = group();
    await openApp(tester, core);
    final card = core.receiveGame(
      bob,
      core.gameView(
        gameId: _gameId,
        players: const [bob, alice],
        active: true,
        youArePlayer: true,
        playerOnTurn: bob,
      ),
    );
    await _settle(tester);
    await tester.longPress(find.byKey(const Key('game-card')));
    await _settle(tester);
    await tester.tap(find.text(replyLabel));
    await _settle(tester);
    expect(find.byKey(const Key('reply-bar')), findsOneWidget);
    await tester.enterText(find.byType(TextField).last, 'nice board');
    await tap(tester, find.byTooltip('Send'));
    final args = core.args['sendMessage']! as ({
      String text,
      List<MentionSpan> mentions,
      int? replyTo,
    });
    expect(args.replyTo, card.id);
  });

  // spec: la-pipopipette/older-clients-degrade-gracefully
  testWidgets('a client without game support shows the update placeholder', (tester) async {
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
