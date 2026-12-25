// vyrds-games: a Vyrds game in its chat (change `vyrds-games`), on the fake
// core: the invite card with its join, decline and begin, the chip in the
// pinned game bar, "Waiting for the referee", the result, and nothing at all
// while the user has Vyrds off.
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
  );
  core.setVyrdsGame(0, seats);
  return seats.gameId;
}

Finder _within(Finder of, String text) =>
    find.descendant(of: of, matching: find.text(text));

void main() {
  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets('an invitee sees the invite card and joins or declines', (
    tester,
  ) async {
    final core = vyrdsPlayer();
    final id = bobInvitesAlice(core);
    await openApp(tester, core);

    expect(find.byKey(const Key('vyrds-invite')), findsOneWidget);
    expect(find.text('bob invites you to play'), findsOneWidget);
    expect(textOf(tester, 'vyrds-joined'), 'Joined: bob');
    expect(textOf(tester, 'vyrds-awaited'), 'Waiting for: alice');
    expect(find.byKey(const Key('vyrds-begin')), findsNothing);
    expect(find.byKey(const Key('vyrds-cancel')), findsNothing);
    expect(_within(vyrdsChip(id), '1/2 waiting'), findsOneWidget);

    await tap(tester, find.byKey(const Key('vyrds-join')));
    expect(core.args['joinVyrdsGame'], (chatId: 0, gameId: gameHex(id)));

    await tap(tester, find.byKey(const Key('vyrds-decline')));
    expect(core.args['declineVyrdsGame'], (chatId: 0, gameId: gameHex(id)));
    expect(
      core.calls,
      containsAllInOrder(['joinVyrdsGame', 'declineVyrdsGame']),
    );
  });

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
    );
    core.setVyrdsGame(0, seats);
    await openApp(tester, core);

    expect(find.text('Waiting for players'), findsOneWidget);
    expect(textOf(tester, 'vyrds-joined'), 'Joined: alice, bob');
    expect(textOf(tester, 'vyrds-awaited'), 'Waiting for: akira');
    expect(find.byKey(const Key('vyrds-join')), findsNothing);
    expect(find.byKey(const Key('vyrds-cancel')), findsOneWidget);

    await tap(tester, find.byKey(const Key('vyrds-begin')));
    expect(core.args['beginVyrdsGame'], (
      chatId: 0,
      gameId: gameHex(seats.gameId),
    ));
  });

  // spec: vyrds-games/seats-are-filled-with-the-game-events
  testWidgets('the card follows the seats as they change', (tester) async {
    final core = vyrdsPlayer();
    final id = bobInvitesAlice(core);
    await openApp(tester, core);
    expect(find.byKey(const Key('vyrds-join')), findsOneWidget);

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

    expect(find.byKey(const Key('vyrds-invite')), findsNothing);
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

    await tap(
      tester,
      find.descendant(
        of: vyrdsCard(id),
        matching: find.byKey(const Key('vyrds-card-open')),
      ),
    );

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
  testWidgets('an ended game shows its result and leaves the bar', (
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
    await openApp(tester, core);

    expect(find.byKey(const Key('vyrds-summary')), findsOneWidget);
    expect(textOf(tester, 'vyrds-you-result'), 'You win!');
    expect(textOf(tester, 'vyrds-result'), 'alice wins');
    expect(find.text('bob: 31'), findsOneWidget);
    expect(find.text('alice: 44'), findsOneWidget);
    expect(vyrdsChip(id), findsNothing);
    expect(find.byKey(const Key('game-pinned-bar')), findsNothing);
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
  });

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('with Vyrds off the chat shows no Vyrds card and no chip', (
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

    expect(find.byKey(const Key('vyrds-cards')), findsNothing);
    expect(find.byKey(const Key('vyrds-invite')), findsNothing);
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
