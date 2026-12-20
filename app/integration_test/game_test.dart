// La Pipopipette on a simulator or emulator against a real temp server (change
// `la-pipopipette`, task 7.1). Run it with `integration_test/run.sh <device>
// game`: the script starts the server with a 2x3 board cap and, on the host, the
// admin's device (bridge/tests/app_peer_game.rs). This app is Bob's phone.
//
// End to end: the new-game dialog is bounded by the cap the server advertises
// in GetServerInfo; Bob starts a game in the lobby inviting the admin, who
// joins; both play (Bob by tapping lines on the full-screen board, the admin
// from the host) until the board is full and a result shows.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:vyajena/chat/game_board_geometry.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/src/rust/api/types.dart';

import 'support.dart';

const _lobby = 0;
const _capRows = 3;
const _capCols = 2;

/// Where the midpoint of [edge] is on the unzoomed full-screen board.
Offset _edgeAt(WidgetTester tester, GameView view, GameEdgeView edge) {
  final board = find.descendant(
    of: find.byKey(const Key('game-screen')),
    matching: find.byKey(const Key('game-board')),
  );
  final rect = tester.getRect(board);
  final cols = view.boxCols;
  final rows = view.boxRows;
  final cell = boardCell(rect.size, cols, rows);
  final (x, y) = edge.orientation == GameOrientation.horizontal
      ? (edge.col + 0.5, edge.row.toDouble())
      : (edge.col.toDouble(), edge.row + 0.5);
  return rect.topLeft +
      boardOrigin(rect.size, cols, rows, cell) +
      Offset(x * cell, y * cell);
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // spec: la-pipopipette/board-size-and-player-count-bounds
  // spec: la-pipopipette/starting-a-game
  // spec: la-pipopipette/joining-and-activation
  // spec: la-pipopipette/making-a-move-and-capturing-boxes
  // spec: la-pipopipette/active-games-appear-in-a-pinned-bar-and-open-full-screen
  // spec: la-pipopipette/finishing-a-game-and-declaring-the-result
  testWidgets('a short game is played to the end against the admin', (
    tester,
  ) async {
    final core = await joinFresh(tester);

    // The cap comes from the server's GetServerInfo, not the hard ceiling.
    final max = await core.gameBoardMax();
    expect((max.boxRows, max.boxCols), (_capRows, _capCols));

    // The new-game dialog offers no preset (all exceed the cap) and a custom
    // size bounded by it; Bob invites the admin.
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    await waitFor(tester, find.byKey(const Key('new-game-dialog')));
    expect(find.byKey(const Key('new-game-size-small')), findsNothing);
    expect(find.byKey(const Key('new-game-cols')), findsOneWidget);
    await tap(tester, find.byKey(const Key('invite-akira')));
    await tap(tester, find.byKey(const Key('new-game-start')));

    // The game is in the lobby on the capped board.
    late Uint8List game;
    final end = DateTime.now().add(const Duration(seconds: 90));
    while (true) {
      await tester.pump(const Duration(milliseconds: 100));
      final games = await core.gamesInChat(_lobby);
      if (games.isNotEmpty) {
        game = games.first;
        break;
      }
      if (DateTime.now().isAfter(end)) fail('no game in the lobby');
      await Future<void>.delayed(const Duration(milliseconds: 200));
    }
    final start = (await core.gameState(_lobby, game))!;
    expect((start.boxRows, start.boxCols), (_capRows, _capCols));

    // The admin joins from the host: the roster is full and play begins.
    final chip = find.byKey(Key('game-chip-${gameHex(game)}'));
    await waitFor(tester, chip);
    await tap(tester, chip);
    await waitFor(tester, find.byKey(const Key('game-screen')));
    final active = DateTime.now().add(const Duration(seconds: 120));
    while (!(await core.gameState(_lobby, game))!.active) {
      if (DateTime.now().isAfter(active)) fail('the admin never joined');
      await tester.pump(const Duration(milliseconds: 200));
      await Future<void>.delayed(const Duration(milliseconds: 200));
    }

    // Bob taps a legal line whenever it is his turn; the admin answers.
    final over = DateTime.now().add(const Duration(minutes: 5));
    var taps = 0;
    while (true) {
      await tester.pump(const Duration(milliseconds: 100));
      final view = (await core.gameState(_lobby, game))!;
      if (view.finished) break;
      if (DateTime.now().isAfter(over)) fail('the game never finished');
      if (view.yourTurn && view.legalMoves.isNotEmpty) {
        final drawn = view.drawn.length;
        await tester.tapAt(_edgeAt(tester, view, view.legalMoves.first));
        await tester.pump(const Duration(milliseconds: 100));
        final moved = DateTime.now().add(const Duration(seconds: 30));
        while ((await core.gameState(_lobby, game))!.drawn.length == drawn) {
          if (DateTime.now().isAfter(moved)) fail('a tap played no line');
          await tester.pump(const Duration(milliseconds: 100));
          await Future<void>.delayed(const Duration(milliseconds: 100));
        }
        taps++;
      } else {
        await Future<void>.delayed(const Duration(milliseconds: 200));
      }
    }
    expect(taps, greaterThan(0));

    // Every line is drawn and the result shows on the full-screen board.
    final last = (await core.gameState(_lobby, game))!;
    expect(
      last.drawn.length,
      (_capRows + 1) * _capCols + _capRows * (_capCols + 1),
    );
    expect(last.outcome, isNotNull);
    await waitFor(tester, find.byKey(const Key('game-result')));

    await core.stop();
  });
}
