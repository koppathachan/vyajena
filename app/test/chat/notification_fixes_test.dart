// change `notification-fixes`: the last move blinks in its mover's colour, game
// moves reuse the message sounds, a closed group offers no admin actions, and
// the DM total leaves muted and closed chats out.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/chat_model.dart';
import 'package:vyajena/chat/game_board_geometry.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/game_sounds.dart';
import 'package:vyajena/chat/send_sound.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

FakeCoreService _game({GameLastMoveView? lastMove, bool yourTurn = false}) {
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
      lastMove: lastMove,
    ),
  );
  return core;
}

const _bobsMove = GameLastMoveView(
  edge: GameEdgeView(orientation: GameOrientation.horizontal, row: 1, col: 0),
  mover: bob,
  yours: false,
);

Future<void> _pumpBoard(
  WidgetTester tester,
  FakeCoreService core, {
  VoidCallback? play,
}) async {
  await tester.pumpWidget(
    SendSoundScope(
      play: play ?? () {},
      child: MaterialApp(
        home: GameBoardScreen(core: core, chatId: 0, gameId: _gameId),
      ),
    ),
  );
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

LastMovePainter? _lastMovePainter(WidgetTester tester) =>
    tester
            .widget<CustomPaint>(find.byKey(const Key('game-board-grid')))
            .foregroundPainter
        as LastMovePainter?;

void main() {
  // spec: app-ui/last-move-blinks-in-the-movers-colour
  testWidgets('the last line is drawn in its mover\'s colour and blinks, then '
      'stays lit', (tester) async {
    await _pumpBoard(tester, _game(lastMove: _bobsMove));
    final painter = _lastMovePainter(tester)!;
    final context = tester.element(find.byKey(const Key('game-board-grid')));
    // Bob is the second player.
    expect(painter.color, playerColor(context, 1));
    expect(painter.edge, _bobsMove.edge);
    await tester.pump(kLastMoveBlink ~/ 2);
    expect(painter.blink.value, lessThan(1));
    await tester.pumpAndSettle();
    expect(painter.blink.value, 1);
  });

  // spec: app-ui/last-move-blinks-in-the-movers-colour
  testWidgets('no line blinks before the first move', (tester) async {
    await _pumpBoard(tester, _game());
    expect(_lastMovePainter(tester), isNull);
  });

  // spec: arcade-sounds/game-moves-reuse-the-message-sounds
  testWidgets('drawing a line plays the send blip once', (tester) async {
    var plays = 0;
    await _pumpBoard(tester, _game(yourTurn: true), play: () => plays++);
    final rect = tester.getRect(find.byKey(const Key('game-board-input')));
    final cell = boardCell(rect.size, 2, 2);
    final origin = rect.topLeft + boardOrigin(rect.size, 2, 2, cell);
    await tester.tapAt(origin + Offset(0.5 * cell, 0));
    await tester.pump();
    expect(plays, 1);
  });

  // spec: app-ui/resign-sits-behind-the-game-menu-and-a-confirm
  testWidgets('resign is only in the game menu and asks first', (tester) async {
    final core = _game(yourTurn: true);
    await _pumpBoard(tester, core);
    expect(find.widgetWithText(TextButton, 'Resign'), findsNothing);

    await tester.tap(find.byKey(const Key('game-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('game-resign')));
    await tester.pumpAndSettle();
    expect(find.text('Resign this game?'), findsOneWidget);
    final cancel = tester.widget<TextButton>(
      find.byKey(const Key('game-resign-cancel')),
    );
    expect(cancel.autofocus, isTrue);
    await tester.tap(find.byKey(const Key('game-resign-cancel')));
    await tester.pumpAndSettle();
    expect(core.calls, isNot(contains('resignGame')));

    await tester.tap(find.byKey(const Key('game-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('game-resign')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('game-resign-confirm')));
    await tester.pumpAndSettle();
    expect(core.calls, contains('resignGame'));
  });

  // spec: app-ui/resign-sits-behind-the-game-menu-and-a-confirm
  testWidgets('a spectator gets no game menu', (tester) async {
    final core = FakeCoreService(storedUser: alice);
    core.setGame(
      0,
      core.gameView(
        gameId: _gameId,
        players: const [bob, akhil],
        active: true,
        playerOnTurn: bob,
      ),
    );
    await _pumpBoard(tester, core);
    expect(find.byKey(const Key('game-menu')), findsNothing);
  });

  // spec: arcade-sounds/game-moves-reuse-the-message-sounds
  test(
    'another player\'s move in an open chat plays the receive sound once',
    () async {
      final core = FakeCoreService(storedUser: alice);
      var open = true;
      var plays = 0;
      final sounds = GameSounds(
        core: core,
        playReceive: () => plays++,
        isChatOpen: (_) => open,
      )..start();
      GameView view(GameLastMoveView? last) => core.gameView(
        gameId: _gameId,
        players: const [alice, bob],
        active: true,
        lastMove: last,
      );
      Future<void> settle() => Future<void>.delayed(Duration.zero);

      core.setGame(0, view(_bobsMove));
      await settle();
      expect(plays, 1);
      // The same move seen again (another surface, a re-read) is not replayed.
      core.setGame(0, view(_bobsMove));
      await settle();
      expect(plays, 1);
      // Alice's own move plays no receive sound.
      core.setGame(
        0,
        view(
          const GameLastMoveView(
            edge: GameEdgeView(
              orientation: GameOrientation.vertical,
              row: 0,
              col: 0,
            ),
            mover: alice,
            yours: true,
          ),
        ),
      );
      await settle();
      expect(plays, 1);
      // A move in a chat not on screen is silent.
      open = false;
      core.setGame(
        0,
        view(
          const GameLastMoveView(
            edge: GameEdgeView(
              orientation: GameOrientation.vertical,
              row: 0,
              col: 1,
            ),
            mover: bob,
            yours: false,
          ),
        ),
      );
      await settle();
      expect(plays, 1);
      await sounds.dispose();
    },
  );

  // spec: local-notifications/one-unread-rule
  test('the DM total leaves muted and closed chats out', () async {
    ChatSummary dm(
      int id,
      int unread, {
      bool muted = false,
      bool closed = false,
    }) => ChatSummary(
      chatId: id,
      kind: ChatKindInfo.dm(peer: bob, waiting: false, closed: closed),
      unread: unread,
      countsInTotal: !muted && !closed,
      unseenMentions: 0,
      muted: muted,
    );
    final core = FakeCoreService(storedUser: alice)
      ..dmChats = [dm(1, 2), dm(2, 3, closed: true)];
    await core.open();
    core.mutedChats.add(3);
    core.dmChats = [...core.dmChats, dm(3, 5)];
    final model = ChatModel(core);
    await model.ensureLoaded();
    expect(model.dmUnread, 2);
    model.dispose();
  });
}
