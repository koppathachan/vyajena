// vyrds-games: the full-screen board of a Vyrds game (change `vyrds-games`),
// on the fake core: the `vyrds_ui` game screen drawn from the view bytes the
// core holds, read-only for a member who holds no seat, "Waiting for the
// referee" before the first view and while a move waits, and a refused move
// with its reason.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/names.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/vyrds/vyrds_board_screen.dart';
import 'package:vyajena/vyrds/vyrds_games.dart' show vyrdsRefereeWaitingText;
import 'package:vyrds_ui/vyrds_ui.dart' show VyrdsStrings;

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/vyrds_games.dart';
import '../support/vyrds_wire.dart';

const _waiting = Key('vyrds-referee-waiting');

/// Longer than the game screen waits before it asks for a preview.
const _afterPreview = Duration(milliseconds: 200);

/// Shows the board of the lobby game [gameId] over [core], on a phone.
Future<void> pumpBoard(
  WidgetTester tester,
  FakeCoreService core,
  Uint8List gameId,
) async {
  phone(tester);
  await tester.pumpWidget(
    MaterialApp(
      home: VyrdsBoardScreen(
        core: core,
        chatId: 0,
        gameId: gameId,
        names: UserNames(core),
      ),
    ),
  );
  await settle(tester);
}

Finder _cell(int row, int col) => find.byKey(ValueKey('cell-$row-$col'));

Finder _rackTile(int place) => find.byKey(ValueKey('rack-tile-$place'));

Finder _boardTile(int row, int col) =>
    find.byKey(ValueKey('board-tile-$row-$col'));

/// The letter a tile shows.
String _letterOf(WidgetTester tester, Finder tile) => tester
    .widget<Text>(
      find.descendant(of: tile, matching: find.byKey(const Key('tile-letter'))),
    )
    .data!;

/// Drags a rack tile to a cell with a finger and lets the preview come.
Future<void> _dragTile(WidgetTester tester, Finder from, Finder to) async {
  final start = tester.getCenter(from);
  final target = tester.getCenter(to);
  final gesture = await tester.startGesture(start);
  await tester.pump();
  await gesture.moveTo(Offset.lerp(start, target, 0.5)!);
  await tester.pump();
  await gesture.moveTo(target);
  await tester.pump();
  await gesture.up();
  await tester.pump();
  await tester.pump(_afterPreview);
}

/// Taps the game screen's button with [key] and lets the core be asked.
Future<void> _press(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(Key(key)), warnIfMissed: false);
  await settle(tester);
}

void main() {
  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('the board shows the tiles and the rack of the view bytes', (
    tester,
  ) async {
    final core = vyrdsPlayer()..displayNames[seatOf(bob)] = 'Bobby';
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await pumpBoard(tester, core, id);

    expect(
      find.descendant(of: find.byType(AppBar), matching: find.text('Vyrds')),
      findsOneWidget,
    );
    for (final (row, col, letter) in bobsWord) {
      expect(_letterOf(tester, _boardTile(row, col)), letter);
    }
    expect([
      for (var place = 0; place < alicesRack.length; place++)
        _letterOf(tester, _rackTile(place)),
    ], alicesRack.split(''));
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('seat-0')),
        matching: find.text('Bobby'),
      ),
      findsOneWidget,
      reason: 'a seat shows the name the app shows for its user',
    );
    expect(find.byKey(const Key('play-button')), findsOneWidget);
    expect(find.byKey(const Key('watching-message')), findsNothing);
    expect(find.byKey(_waiting), findsNothing);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('a member who holds no seat sees no rack and no buttons', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      second: akira,
      table: vyrdsTable(view: publicView(akira), own: false),
    );
    await pumpBoard(tester, core, id);

    expect(find.byKey(const Key('watching-message')), findsOneWidget);
    expect(_boardTile(7, 7), findsOneWidget);
    expect(find.byKey(const ValueKey('seat-1')), findsOneWidget);
    expect(find.byKey(const Key('turn-line')), findsOneWidget);
    expect(find.byKey(const Key('rack')), findsNothing);
    expect(_rackTile(0), findsNothing);
    for (final button in ['play', 'exchange', 'pass', 'resign']) {
      expect(find.byKey(Key('$button-button')), findsNothing);
    }
    expect(find.byKey(_waiting), findsNothing);
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('before the first view the board says "Waiting for the '
      'referee", then draws the view when it comes', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core);
    await pumpBoard(tester, core, id);

    expect(textOf(tester, 'vyrds-referee-waiting'), vyrdsRefereeWaitingText);
    expect(find.byKey(const Key('board')), findsNothing);
    expect(_rackTile(0), findsNothing);

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    await settle(tester);

    expect(find.byKey(_waiting), findsNothing);
    expect(_boardTile(7, 7), findsOneWidget);
    expect(_rackTile(0), findsOneWidget);
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('a view that comes before the ruleset is drawn once the '
      'ruleset comes', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core);
    core.setVyrdsTable(0, id, moveNumber: 1, view: alicesView());
    await pumpBoard(tester, core, id);

    expect(find.byKey(_waiting), findsOneWidget);
    expect(find.byKey(const Key('board')), findsNothing);

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    await settle(tester);

    expect(find.byKey(_waiting), findsNothing);
    expect(_boardTile(7, 7), findsOneWidget);
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('a move waits for the referee, and is played only when the '
      'referee has answered', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await pumpBoard(tester, core, id);

    await _dragTile(tester, _rackTile(1), _cell(8, 7));
    await _press(tester, 'play-button');

    expect(core.vyrdsMoves, hasLength(1));
    expect(find.byKey(_waiting), findsOneWidget);
    expect(textOf(tester, 'preview-line'), VyrdsStrings.sending);
    expect(
      _boardTile(8, 7),
      findsNothing,
      reason: 'the move is not shown as played before the answer',
    );

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 2,
      view: vyrdsView(
        seats: [(seatOf(bob), 5), (seatOf(alice), 6)],
        seat: 1,
        board: [...bobsWord, (8, 7, 'A')],
        rack: 'QTSXRLE',
        moveNumber: 2,
      ),
      ruleset: vyrdsRuleset(),
    );
    await settle(tester);

    expect(find.byKey(_waiting), findsNothing);
    expect(_letterOf(tester, _boardTile(8, 7)), 'A');
    expect(core.vyrdsMoves, hasLength(1));
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('while a move waits the board takes no second move', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      table: vyrdsTable(view: alicesView(), moveWaiting: true),
    );
    await pumpBoard(tester, core, id);

    expect(find.byKey(_waiting), findsOneWidget);
    await _press(tester, 'pass-button');
    expect(find.byKey(const Key('confirm-button')), findsNothing);
    await _press(tester, 'resign-button');
    expect(find.byKey(const Key('confirm-button')), findsNothing);
    expect(core.vyrdsMoves, isEmpty);

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    await settle(tester);
    expect(find.byKey(_waiting), findsNothing);
    await _press(tester, 'pass-button');
    expect(find.byKey(const Key('confirm-button')), findsOneWidget);
  });

  // spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
  testWidgets('a refused move shows its reason and stays unplayed', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await pumpBoard(tester, core, id);

    await _dragTile(tester, _rackTile(0), _cell(8, 7));
    await _press(tester, 'play-button');
    expect(core.vyrdsMoves, hasLength(1));

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
      refusal: vyrdsNotAWord('QAT'),
    );
    await settle(tester);

    expect(textOf(tester, 'preview-line'), 'QAT is not an allowed word');
    expect(find.byKey(_waiting), findsNothing);
    expect(_boardTile(8, 7), findsNothing);
    expect(find.byKey(const ValueKey('waiting-tile-8-7')), findsOneWidget);
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets('a move that cannot be sent is told and nothing waits', (
    tester,
  ) async {
    final core = vyrdsPlayer()
      ..fails['sendVyrdsMove'] = StateError('the referee is not ready yet');
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await pumpBoard(tester, core, id);

    await _dragTile(tester, _rackTile(0), _cell(8, 7));
    await _press(tester, 'play-button');

    expect(
      textOf(tester, 'preview-line'),
      'The game could not be reached. Try again',
    );
    expect(find.byKey(_waiting), findsNothing);
  });

  // spec: vyrds-games/a-late-device-gets-its-view-by-asking
  testWidgets('a player\'s device that holds only the table shows it '
      'read-only and waits for the referee, but is no watcher', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      table: vyrdsTable(view: publicView(), own: false),
    );
    await pumpBoard(tester, core, id);

    expect(find.byKey(_waiting), findsOneWidget);
    expect(_boardTile(7, 7), findsOneWidget);
    expect(_rackTile(0), findsNothing);
    expect(find.byKey(const Key('watching-message')), findsNothing);
    await _press(tester, 'pass-button');
    expect(core.calls, isNot(contains('sendVyrdsMove')));

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    await settle(tester);

    expect(find.byKey(_waiting), findsNothing);
    expect(_rackTile(0), findsOneWidget);
    expect(find.byKey(const Key('play-button')), findsOneWidget);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('an ended game shows its result and waits for nobody', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      table: vyrdsTable(
        view: vyrdsView(
          seats: [(seatOf(bob), 31), (seatOf(alice), 44)],
          seat: 1,
          board: bobsWord,
          rack: 'Q',
          moveNumber: 9,
          winners: const [1],
        ),
        moveNumber: 9,
      ),
    );
    await pumpBoard(tester, core, id);

    expect(find.byKey(const Key('result-panel')), findsOneWidget);
    expect(textOf(tester, 'result-headline'), 'alice wins');
    expect(find.byKey(const Key('play-button')), findsNothing);
    expect(find.byKey(_waiting), findsNothing);
  });

  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets('while the seats fill the board route shows the seats', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = core.vyrdsSeatsInfo(
      phase: VyrdsSeatPhase.waiting,
      starter: bob,
      joined: const [bob],
      waitingFor: const [alice],
      youCanJoin: true,
      youArePlayer: false,
    );
    core.setVyrdsGame(0, seats);
    await pumpBoard(tester, core, seats.gameId);

    expect(find.byKey(const Key('vyrds-screen-seats')), findsOneWidget);
    expect(find.byKey(const Key('vyrds-join')), findsOneWidget);
    expect(find.byKey(const Key('board')), findsNothing);

    core.setVyrdsGame(
      0,
      core.vyrdsSeatsInfo(
        gameId: seats.gameId,
        starter: bob,
        joined: const [bob, alice],
      ),
      table: vyrdsTable(view: alicesView()),
    );
    await settle(tester);

    expect(find.byKey(const Key('vyrds-screen-seats')), findsNothing);
    expect(_rackTile(0), findsOneWidget);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('with Vyrds off the route shows no board', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await pumpBoard(tester, core, id);
    expect(find.byKey(const Key('board')), findsOneWidget);

    core.vyrdsOn = false;
    core.emit(const CoreEvent.profileChanged(user: alice));
    await settle(tester);

    expect(find.byKey(const Key('vyrds-screen-off')), findsOneWidget);
    expect(find.byKey(const Key('board')), findsNothing);
    expect(_rackTile(0), findsNothing);
  });
}
