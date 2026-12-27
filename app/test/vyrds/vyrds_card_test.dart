// vyrds-games: a Vyrds game in its chat (change `vyrds-games`), on the fake
// core. It shows where a Pipopipette game does: a slim line in the history
// where it was started, a chip in the pinned game bar, the join, decline and
// begin buttons in the opened game, and the result card in the history where
// it ended. Nothing at all shows while the user has Vyrds off.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart' show gameHex;
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/vyrds/vyrds_games.dart' show vyrdsRefereeWaitingText;

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/vyrds_games.dart';
import '../support/vyrds_wire.dart';

/// Installs a lobby game Bob started that waits for Alice's answer, and
/// returns its id.
Uint8List bobInvitesAlice(FakeCoreService core) {
  final seats = core.vyrdsSeatsInfo(
    phase: VyrdsSeatPhase.waiting,
    starter: bob,
    joined: const [bob],
    waitingFor: const [alice],
    youCanJoin: true,
    youArePlayer: false,
    exit: GameExitView.decline,
  );
  core.setVyrdsGame(0, seats);
  return seats.gameId;
}

Finder _within(Finder of, String text) =>
    find.descendant(of: of, matching: find.text(text));

/// Opens the game of the history entry [entry].
Future<void> _open(WidgetTester tester, Finder entry) => tap(
  tester,
  find.descendant(
    of: entry,
    matching: find.byKey(const Key('vyrds-card-open')),
  ),
);

double _top(WidgetTester tester, Finder finder) => tester.getTopLeft(finder).dy;

void main() {
  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets(
    'an invitation is a line in the history, and the opened game offers '
    'join and decline',
    (tester) async {
      final core = vyrdsPlayer();
      core.receive(bob, 'tea?');
      final id = bobInvitesAlice(core);
      await openApp(tester, core);

      expect(
        _within(vyrdsCard(id), 'Vyrds · Waiting — 1 joined · 1 invited'),
        findsOneWidget,
      );
      expect(
        _top(tester, vyrdsCard(id)),
        greaterThan(_top(tester, find.text('tea?'))),
        reason: 'the line stands in the history, below what was said before',
      );
      expect(_within(vyrdsChip(id), '1/2 waiting'), findsOneWidget);
      expect(find.byKey(const Key('vyrds-join')), findsNothing);
      expect(find.byKey(const Key('vyrds-exit')), findsNothing);

      await _open(tester, vyrdsCard(id));

      expect(find.byKey(const Key('vyrds-screen')), findsOneWidget);
      expect(
        _within(
          find.byKey(const Key('vyrds-waiting')),
          'Waiting for players — 1 joined · 1 invited',
        ),
        findsOneWidget,
      );
      expect(textOf(tester, 'vyrds-joined'), 'Joined: bob');
      expect(textOf(tester, 'vyrds-awaited'), 'Waiting for: alice');
      expect(find.byKey(const Key('vyrds-begin')), findsNothing);

      await tap(tester, find.byKey(const Key('vyrds-join')));
      expect(core.args['joinVyrdsGame'], (chatId: 0, gameId: gameHex(id)));

      await tap(tester, find.widgetWithText(TextButton, 'Decline'));
      expect(core.args['exitGame'], (chatId: 0, gameId: gameHex(id)));
      expect(
        core.calls,
        containsAllInOrder(['joinVyrdsGame', 'exitGame']),
      );
    },
  );

  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets('the starter begins the game early, or cancels it', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = core.vyrdsSeatsInfo(
      phase: VyrdsSeatPhase.waiting,
      starter: alice,
      joined: const [alice, bob],
      waitingFor: const [akira],
      youCanBegin: true,
      youArePlayer: false,
      exit: GameExitView.cancel,
    );
    core.setVyrdsGame(0, seats);
    await openApp(tester, core);

    expect(
      textOf(tester, 'vyrds-status'),
      'Vyrds · Waiting — 2 joined · 1 invited',
    );
    await _open(tester, vyrdsCard(seats.gameId));

    expect(
      find.text('Waiting for players — 2 joined · 1 invited'),
      findsOneWidget,
    );
    expect(textOf(tester, 'vyrds-joined'), 'Joined: alice, bob');
    expect(textOf(tester, 'vyrds-awaited'), 'Waiting for: akira');
    expect(find.byKey(const Key('vyrds-join')), findsNothing);
    expect(find.text('Decline'), findsNothing);

    await tap(tester, find.byKey(const Key('vyrds-begin')));
    expect(core.args['beginVyrdsGame'], (
      chatId: 0,
      gameId: gameHex(seats.gameId),
    ));
    await tap(tester, find.widgetWithText(TextButton, 'Cancel game'));
    expect(core.calls, contains('exitGame'));
  });

  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets('the line follows the seats as they change', (tester) async {
    final core = vyrdsPlayer();
    final id = bobInvitesAlice(core);
    await openApp(tester, core);
    expect(vyrdsChip(id), findsOneWidget);

    core.setVyrdsGame(
      0,
      core.vyrdsSeatsInfo(
        gameId: id,
        phase: VyrdsSeatPhase.cancelled,
        starter: bob,
        joined: const [bob],
        youArePlayer: false,
      ),
    );
    await settle(tester);

    expect(vyrdsCard(id), findsOneWidget);
    expect(textOf(tester, 'vyrds-status'), 'Vyrds · Game cancelled');
    expect(vyrdsChip(id), findsNothing);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('the chip in the pinned bar opens the board on Alice\'s turn', (
    tester,
  ) async {
    phone(tester);
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await openApp(tester, core);

    expect(find.byKey(const Key('game-pinned-bar')), findsOneWidget);
    expect(_within(vyrdsChip(id), 'Your turn'), findsOneWidget);
    expect(textOf(tester, 'vyrds-status'), 'Vyrds · Your turn');

    await tap(tester, vyrdsChip(id));

    expect(find.byKey(const Key('vyrds-screen')), findsOneWidget);
    expect(
      find.descendant(of: find.byType(AppBar), matching: find.text('Vyrds')),
      findsOneWidget,
    );
    expect(find.byKey(const Key('board')), findsOneWidget);
    for (final (row, col, _) in bobsWord) {
      expect(find.byKey(ValueKey('board-tile-$row-$col')), findsOneWidget);
    }
    expect(find.byKey(const ValueKey('rack-tile-0')), findsOneWidget);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('the card of a game that is played opens the board too', (
    tester,
  ) async {
    phone(tester);
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await openApp(tester, core);

    await _open(tester, vyrdsCard(id));

    expect(find.byKey(const Key('vyrds-screen')), findsOneWidget);
    expect(find.byKey(const Key('board')), findsOneWidget);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('a member who holds no seat sees whose turn it is', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      second: akira,
      table: vyrdsTable(view: publicView(akira), own: false),
    );
    await openApp(tester, core);

    expect(_within(vyrdsChip(id), "akira's turn"), findsOneWidget);
    expect(textOf(tester, 'vyrds-status'), "Vyrds · akira's turn");
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  testWidgets(
    'the card and the chip say "Waiting for the referee" before the first '
    'view and while a move waits',
    (tester) async {
      final core = vyrdsPlayer();
      final id = playBobAnd(core);
      await openApp(tester, core);

      expect(_within(vyrdsChip(id), vyrdsRefereeWaitingText), findsOneWidget);
      expect(
        textOf(tester, 'vyrds-status'),
        'Vyrds · $vyrdsRefereeWaitingText',
      );

      core.setVyrdsTable(
        0,
        id,
        moveNumber: 1,
        view: alicesView(),
        ruleset: vyrdsRuleset(),
      );
      await settle(tester);
      expect(_within(vyrdsChip(id), 'Your turn'), findsOneWidget);

      core.setVyrdsTable(
        0,
        id,
        moveNumber: 1,
        view: alicesView(),
        ruleset: vyrdsRuleset(),
        moveWaiting: true,
      );
      await settle(tester);
      expect(_within(vyrdsChip(id), vyrdsRefereeWaitingText), findsOneWidget);
      expect(
        textOf(tester, 'vyrds-status'),
        'Vyrds · $vyrdsRefereeWaitingText',
      );
    },
  );

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets(
    'an ended game shows its result card where it ended and leaves the bar',
    (tester) async {
      final core = vyrdsPlayer();
      final id = playBobAnd(core, table: alicesWin());
      core.receive(bob, 'good game');
      core.endVyrdsGame(0, id);
      await openApp(tester, core);

      expect(find.byKey(const Key('vyrds-summary')), findsOneWidget);
      expect(textOf(tester, 'vyrds-you-result'), 'You win!');
      expect(textOf(tester, 'vyrds-result'), 'alice wins');
      expect(find.text('bob: 31'), findsOneWidget);
      expect(find.text('alice: 44'), findsOneWidget);
      expect(textOf(tester, 'vyrds-status'), 'Vyrds · alice wins');
      expect(find.textContaining('resigned'), findsNothing);
      final said = _top(tester, find.text('good game'));
      expect(_top(tester, vyrdsCard(id)), lessThan(said));
      expect(
        _top(tester, vyrdsResult(id)),
        greaterThan(said),
        reason: 'the result is the newest entry, the start line stays',
      );
      expect(find.text('referee'), findsNothing);
      expect(vyrdsChip(id), findsNothing);
      expect(find.byKey(const Key('game-pinned-bar')), findsNothing);

      await _open(tester, vyrdsResult(id));
      expect(find.byKey(const Key('vyrds-screen')), findsOneWidget);
    },
  );

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('the card and the line say who resigned', (tester) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      table: resignedTable(resigned: 1, winners: const [0]),
    );
    core.endVyrdsGame(0, id);
    await openApp(tester, core);

    expect(textOf(tester, 'vyrds-you-result'), 'You lost');
    expect(find.text('alice: 44'), findsOneWidget);
    expect(textOf(tester, 'vyrds-result'), 'alice resigned, bob wins');
    expect(
      _within(vyrdsCard(id), 'Vyrds · alice resigned, bob wins'),
      findsOneWidget,
    );
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('a resignation among three names the two who share the win', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final seats = core.vyrdsSeatsInfo(
      starter: bob,
      joined: const [bob, alice, akira],
    );
    core.setVyrdsGame(
      0,
      seats,
      table: resignedTable(resigned: 2, winners: const [0, 1], third: true),
    );
    core.endVyrdsGame(0, seats.gameId);
    await openApp(tester, core);

    expect(textOf(tester, 'vyrds-you-result'), "It's a tie");
    expect(
      textOf(tester, 'vyrds-result'),
      'akira resigned, bob and alice share the win',
    );
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('a result that arrives in the open chat is not a new message', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: alicesWin());
    core.readMarks[0] = core.messages.last.id;
    await openApp(tester, core);
    final divider = find.byKey(const Key('unread-divider'));

    core.endVyrdsGame(0, id);
    await settle(tester);
    expect(vyrdsResult(id), findsOneWidget);
    expect(divider, findsNothing);

    core.receive(bob, 'good game');
    await settle(tester);
    expect(_top(tester, divider), greaterThan(_top(tester, vyrdsResult(id))));
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('the result of an older game stays in the history', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final first = playBobAnd(core, table: alicesWin());
    core.endVyrdsGame(0, first);
    final second = playBobAnd(core, table: alicesWin());
    core.endVyrdsGame(0, second);
    await openApp(tester, core);

    expect(vyrdsResult(first), findsOneWidget);
    expect(vyrdsResult(second), findsOneWidget);
    expect(
      _top(tester, vyrdsResult(first)),
      lessThan(_top(tester, vyrdsResult(second))),
    );
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets(
    'a game that ended before its result had a place shows it at its start',
    (tester) async {
      final core = vyrdsPlayer();
      final seats = core.vyrdsSeatsInfo(
        starter: bob,
        joined: const [bob, alice],
      );
      core.setVyrdsGame(0, seats, table: alicesWin(), resultAtStart: true);
      await openApp(tester, core);

      expect(vyrdsResult(seats.gameId), findsOneWidget);
      expect(vyrdsCard(seats.gameId), findsNothing);
      expect(textOf(tester, 'vyrds-you-result'), 'You win!');
    },
  );

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  // spec: service-accounts/service-accounts-are-never-listed
  testWidgets('the referee\'s result card offers no reply, report or block', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: alicesWin());
    core.endVyrdsGame(0, id);
    await openApp(tester, core);

    await tester.longPress(find.byKey(const Key('vyrds-result')));
    await settle(tester);

    expect(find.text('Reply'), findsNothing);
    expect(find.text('Report'), findsNothing);
    expect(find.textContaining('Block'), findsNothing);
    expect(find.text('Delete'), findsNothing);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('with Pipopipette off the bar still carries the Vyrds chip', (
    tester,
  ) async {
    final core = vyrdsPlayer()..pipopipetteOffOn = true;
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    await openApp(tester, core);

    expect(find.byKey(const Key('game-pinned-bar')), findsOneWidget);
    expect(vyrdsChip(id), findsOneWidget);
    expect(vyrdsCard(id), findsOneWidget);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('with Vyrds off the chat shows no Vyrds entry and no chip', (
    tester,
  ) async {
    final core = vyrdsPlayer()..vyrdsOn = false;
    final invite = bobInvitesAlice(core);
    final played = playBobAnd(
      core,
      second: akira,
      table: vyrdsTable(view: publicView(akira), own: false),
    );
    await openApp(tester, core);

    expect(find.byKey(const Key('vyrds-status')), findsNothing);
    expect(find.text('Vyrds'), findsNothing);
    expect(vyrdsCard(invite), findsNothing);
    expect(vyrdsCard(played), findsNothing);
    expect(vyrdsChip(invite), findsNothing);
    expect(vyrdsChip(played), findsNothing);
    expect(find.byKey(const Key('game-pinned-bar')), findsNothing);
  });

  // spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
  testWidgets('a referee that does not play Vyrds shows no Vyrds game', (
    tester,
  ) async {
    final core = vyrdsPlayer()..offeredGames = {GameName.pipopipette};
    final id = bobInvitesAlice(core);
    await openApp(tester, core);

    expect(vyrdsCard(id), findsNothing);
    expect(vyrdsChip(id), findsNothing);
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('turning Vyrds off on another device hides the games here', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = bobInvitesAlice(core);
    await openApp(tester, core);
    expect(vyrdsCard(id), findsOneWidget);

    core.vyrdsOn = false;
    core.emit(const CoreEvent.profileChanged(user: alice));
    await settle(tester);

    expect(vyrdsCard(id), findsNothing);
    expect(vyrdsChip(id), findsNothing);
  });
}
