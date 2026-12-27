// game-exit: every Vyrds game has a way out on this device (change
// `clear-stuck-games`), on the fake core: a game the referee never opened is
// cancelled after one question, a played game is left while a move waits, and
// a cleared game has no chip.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/names.dart';
import 'package:vyajena/chat/game_card.dart' show gameHex;
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/vyrds/vyrds_board_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/vyrds_games.dart';

/// The seats of the game Bob started with Alice, being played.
VyrdsSeatsInfo _seats(
  FakeCoreService core, {
  required GameExitView exit,
  VyrdsSeatsInfo? of,
  VyrdsSeatPhase phase = VyrdsSeatPhase.active,
  bool cleared = false,
}) => core.vyrdsSeatsInfo(
  gameId: of?.gameId,
  phase: phase,
  starter: bob,
  joined: const [bob, alice],
  youArePlayer: phase == VyrdsSeatPhase.active && exit != GameExitView.hideGame,
  exit: exit,
  cleared: cleared,
  youLeft: cleared && exit == GameExitView.none,
);

Future<void> _pumpBoard(
  WidgetTester tester,
  FakeCoreService core,
  VyrdsSeatsInfo seats,
) async {
  phone(tester);
  await core.open();
  await tester.pumpWidget(
    MaterialApp(
      home: VyrdsBoardScreen(
        core: core,
        chatId: 0,
        gameId: seats.gameId,
        names: UserNames(core),
      ),
    ),
  );
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 200));
}

void main() {
  // spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
  // spec: game-exit/every-game-has-a-way-out-on-this-device
  testWidgets('a game the referee never opened is cancelled after one '
      'question, and its chip goes', (tester) async {
    phone(tester);
    final core = vyrdsPlayer();
    final stuck = _seats(core, exit: GameExitView.cancel);
    core.setVyrdsGame(0, stuck);
    await openApp(tester, core);
    await tap(tester, vyrdsChip(stuck.gameId));
    expect(textOf(tester, 'vyrds-referee-waiting'), 'Waiting for the referee');

    await tap(tester, find.widgetWithText(TextButton, 'Cancel game'));
    expect(find.text('Cancel this game?'), findsOneWidget);
    await tap(tester, find.text('Keep game'));
    expect(core.calls, isNot(contains('exitGame')));

    await tap(tester, find.widgetWithText(TextButton, 'Cancel game'));
    await tap(tester, find.byKey(const Key('game-exit-confirm-button')));
    expect(core.args['exitGame'], (chatId: 0, gameId: gameHex(stuck.gameId)));

    core.setVyrdsGame(
      0,
      _seats(
        core,
        of: stuck,
        phase: VyrdsSeatPhase.cancelled,
        exit: GameExitView.none,
        cleared: true,
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('vyrds-screen-cancelled')), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    expect(vyrdsChip(stuck.gameId), findsNothing);
    expect(textOf(tester, 'vyrds-status'), 'Vyrds · Game cancelled');
  });

  // spec: game-exit/a-played-game-can-be-left-while-the-referee-is-away
  testWidgets('a played game is resigned from the menu while a move waits', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = _seats(core, exit: GameExitView.resign);
    final table = vyrdsTable(view: alicesView(), moveWaiting: true);
    core.setVyrdsGame(0, seats, table: table);
    await _pumpBoard(tester, core, seats);

    await tester.tap(find.byKey(const Key('vyrds-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('vyrds-exit')));
    await tester.pumpAndSettle();
    expect(find.text('Resign this game?'), findsOneWidget);
    await tester.tap(find.byKey(const Key('game-exit-confirm-button')));
    await tester.pumpAndSettle();
    expect(core.calls, contains('exitGame'));

    core.setVyrdsGame(
      0,
      _seats(core, of: seats, exit: GameExitView.none, cleared: true),
      table: table,
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('vyrds-screen-left')), findsOneWidget);
    expect(find.byKey(const Key('vyrds-menu')), findsNothing);
  });

  // spec: game-exit/a-played-game-can-be-left-while-the-referee-is-away
  testWidgets('a game the user left has no chip, and its line says so', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = _seats(core, exit: GameExitView.none, cleared: true);
    core.setVyrdsGame(0, seats, table: vyrdsTable(view: alicesView()));
    await openApp(tester, core);
    expect(vyrdsChip(seats.gameId), findsNothing);
    expect(textOf(tester, 'vyrds-status'), 'Vyrds · You left this game');
  });

  // spec: game-exit/a-played-game-can-be-left-while-the-referee-is-away
  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('a player without their tiles is told so and resigns', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = _seats(core, exit: GameExitView.resign);
    core.setVyrdsGame(
      0,
      seats,
      table: vyrdsTable(view: publicView(), own: false),
    );
    await _pumpBoard(tester, core, seats);
    expect(
      textOf(tester, 'vyrds-referee-waiting'),
      'Waiting for the referee to send your tiles',
    );
    expect(find.text('You are watching this game'), findsNothing);

    await tester.tap(find.byKey(const Key('resign-button')));
    await tester.pumpAndSettle();
    expect(core.calls, isNot(contains('exitGame')), reason: 'it asks first');
    await tester.tap(find.text('Resign').last);
    await tester.pumpAndSettle();
    expect(core.args['exitGame'], (chatId: 0, gameId: gameHex(seats.gameId)));
    expect(core.calls, isNot(contains('sendVyrdsMove')));
  });

  // spec: game-exit/every-game-has-a-way-out-on-this-device
  testWidgets('a watcher hides a game with no question', (tester) async {
    final core = vyrdsPlayer();
    final seats = _seats(core, exit: GameExitView.hideGame);
    core.setVyrdsGame(
      0,
      seats,
      table: vyrdsTable(view: publicView(), own: false),
    );
    await _pumpBoard(tester, core, seats);
    await tester.tap(find.byKey(const Key('vyrds-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Hide game'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    expect(core.calls, contains('exitGame'));
  });
}
