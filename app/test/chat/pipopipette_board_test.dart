// pipopipette-board-fit: the full-screen board fills its area, zooms over the
// whole area, a tap plays the nearest line, and the new-game dialog offers
// recommended sizes (change `pipopipette-board-fit`).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/names.dart';
import 'package:vyajena/chat/game_board_geometry.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/new_game_dialog.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

/// A phone held upright, in logical pixels.
const _phone = Size(390, 844);

Future<FakeCoreService> _pumpBoard(
  WidgetTester tester, {
  required int cols,
  required int rows,
  bool yourTurn = true,
  List<GameEdgeView> drawn = const [],
}) async {
  tester.view.physicalSize = _phone;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final core = FakeCoreService(storedUser: alice);
  core.setGame(
    0,
    core.gameView(
      gameId: _gameId,
      players: const [alice, bob],
      active: true,
      youArePlayer: true,
      yourTurn: yourTurn,
      playerOnTurn: yourTurn ? alice : bob,
      boxCols: cols,
      boxRows: rows,
      drawn: drawn,
    ),
  );
  await tester.pumpWidget(
    MaterialApp(home: GameBoardScreen(core: core, chatId: 0, gameId: _gameId)),
  );
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
  return core;
}

/// The screen position of grid point ([col], [row]), in cells from the top-left
/// dot of a [cols]×[rows] board.
Offset _at(WidgetTester tester, int cols, int rows, double col, double row) {
  final rect = tester.getRect(find.byKey(const Key('game-board')));
  final cell = boardCell(rect.size, cols, rows);
  return rect.topLeft + boardOrigin(rect.size, cols, rows, cell) + Offset(col * cell, row * cell);
}

bool _none(GameOrientation o, int r, int c) => false;

GameEdgeView? _pick(double x, double y, {double cell = 30, double scale = 1, int size = 4}) =>
    pickEdge(
      Offset(x * cell, y * cell),
      cols: size,
      rows: size,
      cell: cell,
      scale: scale,
      isDrawn: _none,
    );

const _h = GameOrientation.horizontal;
const _v = GameOrientation.vertical;

void main() {
  group('fit', () {
    // spec: pipopipette-board/the-board-fills-the-screen
    test('a tall grid fills the height and a wide grid the width', () {
      const area = Size(358, 600);
      final tall = boardCell(area, 10, 17);
      expect(17 * tall + boardPad * 2, closeTo(area.height, 0.01));
      expect(10 * tall + boardPad * 2, lessThanOrEqualTo(area.width));
      final wide = boardCell(area, 8, 3);
      expect(8 * wide + boardPad * 2, closeTo(area.width, 0.01));
      expect(3 * wide + boardPad * 2, lessThanOrEqualTo(area.height));
    });

    // spec: pipopipette-board/the-board-fills-the-screen
    testWidgets('a 10×17 board fills the board area on a phone', (tester) async {
      await _pumpBoard(tester, cols: 10, rows: 17);
      final area = tester.getSize(find.byKey(const Key('game-board')));
      final grid = tester.getSize(find.byKey(const Key('game-board-grid')));
      expect(grid.width, closeTo(area.width, 0.5));
      expect(grid.height, lessThanOrEqualTo(area.height + 0.5));
      // The old square viewport capped this board's height to the screen width,
      // leaving it about 210 points wide.
      expect(grid.height, greaterThan(_phone.width));
    });

    // spec: pipopipette-board/the-board-fills-the-screen
    testWidgets('a square board fills the width', (tester) async {
      await _pumpBoard(tester, cols: 5, rows: 5);
      final area = tester.getSize(find.byKey(const Key('game-board')));
      final grid = tester.getSize(find.byKey(const Key('game-board-grid')));
      expect(grid.width, closeTo(area.width, 0.5));
    });
  });

  group('zoom', () {
    // spec: pipopipette-board/zoom-and-pan-reach-the-whole-board-area
    testWidgets('the zoomable viewport is the whole board area', (tester) async {
      await _pumpBoard(tester, cols: 10, rows: 17);
      final area = tester.getRect(find.byKey(const Key('game-board')));
      final viewer = tester.widget<InteractiveViewer>(find.byType(InteractiveViewer));
      expect(tester.getRect(find.byType(InteractiveViewer)), area);
      expect(viewer.panEnabled, isTrue);
      expect(viewer.maxScale, greaterThanOrEqualTo(4));
    });

    // spec: pipopipette-board/zoom-and-pan-reach-the-whole-board-area
    testWidgets('a pinch zooms anywhere and a tap after it still picks the right line', (
      tester,
    ) async {
      final core = await _pumpBoard(tester, cols: 10, rows: 17);
      final area = tester.getRect(find.byKey(const Key('game-board')));
      // Pinch out around the bottom-right quarter of the area.
      final focus = area.topLeft + Offset(area.width * 0.75, area.height * 0.75);
      final a = await tester.startGesture(focus - const Offset(20, 0));
      final b = await tester.startGesture(focus + const Offset(20, 0), pointer: 2);
      await tester.pump();
      for (var i = 1; i <= 10; i++) {
        await a.moveTo(focus - Offset(20.0 + i * 8, 0));
        await b.moveTo(focus + Offset(20.0 + i * 8, 0));
        await tester.pump();
      }
      await a.up();
      await b.up();
      await tester.pumpAndSettle();
      final viewer = tester.widget<InteractiveViewer>(find.byType(InteractiveViewer));
      final m = viewer.transformationController!.value;
      expect(m.getMaxScaleOnAxis(), greaterThan(1.5));
      expect(core.calls, isNot(contains('playMove')));

      // Tap the midpoint of vertical line (row 12, col 7) where it now is.
      final rect = tester.getRect(find.byKey(const Key('game-board')));
      final cell = boardCell(rect.size, 10, 17);
      final local = boardOrigin(rect.size, 10, 17, cell) + Offset(7 * cell, 12.5 * cell);
      final screen = MatrixUtils.transformPoint(m, local) + rect.topLeft;
      await tester.tapAt(screen);
      await tester.pump();
      final args = core.args['playMove']! as ({
        int chatId,
        String gameId,
        GameOrientation orientation,
        int row,
        int col,
      });
      expect((args.orientation, args.row, args.col), (_v, 12, 7));
    });
  });

  group('hit test', () {
    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    test('a tap on or near a line picks it', () {
      expect(_pick(1.5, 1), const GameEdgeView(orientation: _h, row: 1, col: 1));
      expect(_pick(2.3, 1.5), const GameEdgeView(orientation: _v, row: 1, col: 2));
      expect(_pick(1.5, 1.35), const GameEdgeView(orientation: _h, row: 1, col: 1));
    });

    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    test('a tap just outside the grid reaches the border line', () {
      expect(_pick(0.5, -0.3), const GameEdgeView(orientation: _h, row: 0, col: 0));
      expect(_pick(4.2, 3.5), const GameEdgeView(orientation: _v, row: 3, col: 4));
    });

    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    test('a tap at a box centre or diagonally by a dot is ambiguous', () {
      expect(_pick(1.5, 1.5), isNull);
      expect(_pick(2.05, 2.05), isNull);
      expect(_pick(2.06, 2.0), isNull);
      // Clearly along one line, even close to its dot, it counts.
      expect(_pick(2.25, 2.0), const GameEdgeView(orientation: _h, row: 2, col: 2));
    });

    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    test('the reach is a fingertip on screen, so it shrinks in cells as you zoom', () {
      // 30-point cells: a fingertip (22) is most of a cell, capped at 0.45.
      expect(_pick(1.5, 1.35), const GameEdgeView(orientation: _h, row: 1, col: 1));
      // Zoomed 4×, a cell is 120 points: 0.35 cell (42 points) is too far.
      expect(_pick(1.5, 1.35, scale: 4), isNull);
      expect(_pick(1.5, 1.15, scale: 4), const GameEdgeView(orientation: _h, row: 1, col: 1));
    });

    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    test('a tap nearest a drawn line plays nothing', () {
      final edge = pickEdge(
        const Offset(45, 30),
        cols: 4,
        rows: 4,
        cell: 30,
        scale: 1,
        isDrawn: (o, r, c) => o == _h && r == 1 && c == 1,
      );
      expect(edge, isNull);
    });

    // spec: pipopipette-board/a-tap-plays-the-nearest-line
    testWidgets('on the screen a tap plays the nearest line, a box centre nothing', (
      tester,
    ) async {
      final core = await _pumpBoard(tester, cols: 10, rows: 17);
      await tester.tapAt(_at(tester, 10, 17, 4.5, 8.5));
      await tester.pump();
      expect(core.calls, isNot(contains('playMove')));
      await tester.tapAt(_at(tester, 10, 17, 4.2, 8.5));
      await tester.pump();
      final args = core.args['playMove']! as ({
        int chatId,
        String gameId,
        GameOrientation orientation,
        int row,
        int col,
      });
      expect((args.orientation, args.row, args.col), (_v, 8, 4));
    });
  });

  group('presets', () {
    // spec: pipopipette-board/recommended-board-sizes
    test('each preset fills an upright phone with finger-sized cells', () {
      const area = Size(358, 600);
      for (final p in boardPresets) {
        final cell = boardCell(area, p.boxCols, p.boxRows);
        expect(cell, greaterThanOrEqualTo(40), reason: p.label);
        final usedW = (p.boxCols * cell + boardPad * 2) / area.width;
        final usedH = (p.boxRows * cell + boardPad * 2) / area.height;
        expect(usedW, greaterThan(0.85), reason: p.label);
        expect(usedH, greaterThan(0.85), reason: p.label);
      }
    });

    // spec: pipopipette-board/recommended-board-sizes
    test('only presets within the advertised maximum are offered', () {
      expect(boardPresetsWithin(25, 25).map((p) => p.label), ['Small', 'Medium', 'Large']);
      expect(boardPresetsWithin(6, 6).map((p) => p.label), ['Small']);
      expect(boardPresetsWithin(3, 3), isEmpty);
    });

    /// Opens the dialog with [max] boxes a side; the result lands in [picked].
    Future<void> open(WidgetTester tester, int max, List<NewGameChoice?> picked) async {
      final core = FakeCoreService(storedUser: alice);
      await tester.pumpWidget(
        MaterialApp(
          home: Builder(
            builder: (context) => TextButton(
              onPressed: () async => picked.add(
                await showNewGameDialog(
                  context,
                  candidates: const [bob],
                  names: UserNames(core),
                  isDm: true,
                  isLobby: false,
                  maxBoxRows: max,
                  maxBoxCols: max,
                ),
              ),
              child: const Text('open'),
            ),
          ),
        ),
      );
      await tester.tap(find.text('open'));
      await tester.pumpAndSettle();
    }

    Future<NewGameChoice> start(WidgetTester tester, List<NewGameChoice?> picked) async {
      await tester.tap(find.byKey(const Key('new-game-start')));
      await tester.pumpAndSettle();
      return picked.single!;
    }

    // spec: pipopipette-board/recommended-board-sizes
    testWidgets('the dialog starts on Small and a preset sets the size', (tester) async {
      final picked = <NewGameChoice?>[];
      await open(tester, 25, picked);
      expect(find.byKey(const Key('new-game-size-small')), findsOneWidget);
      expect(find.byKey(const Key('new-game-size-medium')), findsOneWidget);
      expect(find.byKey(const Key('new-game-size-large')), findsOneWidget);
      expect(find.byKey(const Key('new-game-cols')), findsNothing);
      await tester.tap(find.byKey(const Key('new-game-size-large')));
      await tester.pump();
      final choice = await start(tester, picked);
      expect((choice.boxCols, choice.boxRows), (8, 13));
    });

    // spec: pipopipette-board/recommended-board-sizes
    testWidgets('Custom shows the width and height pickers', (tester) async {
      final picked = <NewGameChoice?>[];
      await open(tester, 25, picked);
      await tester.tap(find.byKey(const Key('new-game-size-custom')));
      await tester.pump();
      expect(find.byKey(const Key('new-game-cols')), findsOneWidget);
      expect(find.byKey(const Key('new-game-rows')), findsOneWidget);
      final choice = await start(tester, picked);
      expect((choice.boxCols, choice.boxRows), (4, 6));
    });

    // spec: pipopipette-board/recommended-board-sizes
    testWidgets('with no preset under the cap the dialog opens on Custom', (tester) async {
      final picked = <NewGameChoice?>[];
      await open(tester, 3, picked);
      expect(find.byKey(const Key('new-game-size-small')), findsNothing);
      expect(find.byKey(const Key('new-game-cols')), findsOneWidget);
      final choice = await start(tester, picked);
      expect((choice.boxCols, choice.boxRows), (3, 3));
    });
  });

  group('turn', () {
    const boxEdges = [
      GameEdgeView(orientation: _h, row: 0, col: 0),
      GameEdgeView(orientation: _h, row: 1, col: 0),
      GameEdgeView(orientation: _v, row: 0, col: 0),
      GameEdgeView(orientation: _v, row: 0, col: 1),
    ];

    Future<FakeCoreService> pumpTurn(
      WidgetTester tester,
      GameView Function(FakeCoreService core) view,
    ) async {
      tester.view.physicalSize = _phone;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final core = FakeCoreService(storedUser: alice);
      core.setGame(0, view(core));
      await tester.pumpWidget(
        MaterialApp(home: GameBoardScreen(core: core, chatId: 0, gameId: _gameId)),
      );
      for (var i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      return core;
    }

    // spec: la-pipopipette/making-a-move-and-capturing-boxes
    testWidgets("the board refuses input on the opponent's extra turn", (tester) async {
      final core = await pumpTurn(
        tester,
        (core) => core.gameView(
          gameId: _gameId,
          players: const [alice, bob],
          active: true,
          youArePlayer: true,
          drawn: boxEdges,
          boxes: const [GameBoxView(row: 0, col: 0, owner: bob)],
          playerOnTurn: bob,
          lastMove: const GameLastMoveView(
            edge: GameEdgeView(orientation: _v, row: 0, col: 1),
            mover: bob,
            yours: false,
          ),
        ),
      );
      expect(find.text("bob's turn"), findsOneWidget);
      expect(find.byKey(const Key('game-board-input')), findsNothing);
      await tester.tapAt(_at(tester, 2, 2, 1.5, 2));
      await tester.pump();
      expect(core.calls, isNot(contains('playMove')));
    });

    // spec: la-pipopipette/one-move-in-flight-per-game
    testWidgets('a second tap waits while the first move is sending', (tester) async {
      final core = await pumpTurn(
        tester,
        (core) => core.gameView(
          gameId: _gameId,
          players: const [alice, bob],
          active: true,
          youArePlayer: true,
          drawn: boxEdges,
          boxes: const [GameBoxView(row: 0, col: 0, owner: alice)],
          playerOnTurn: alice,
          moveSending: true,
        ),
      );
      expect(find.text(kMoveSending), findsOneWidget);
      expect(find.byKey(const Key('game-board-input')), findsNothing);
      await tester.tapAt(_at(tester, 2, 2, 1.5, 2));
      await tester.pump();
      expect(core.calls, isNot(contains('playMove')));
    });
  });
}
