// A Vyrds game the referee never opened, on a simulator or emulator against a
// real temp chat server, game server and referee (change `clear-stuck-games`).
// Run it with `integration_test/run.sh <device> vyrdsstuck`. This app is Bob's
// phone; the host side is bridge/tests/app_peer_vyrds_stuck.rs.
//
// The referee is stopped before the admin joins Bob's game, so the game waits
// for it. Bob cancels the game: its chip goes, for the admin too, and stays
// gone when the referee is back. A new game is then dealt.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:vyajena/chat/game_card.dart' show gameHex;
import 'package:vyajena/core/core_service.dart';

import 'support.dart';

const _lobby = 0;
const _akira = UserRef(username: 'akira', serverId: 'chat');

/// Long enough for the referee to come back and read what it missed.
const _refereeBack = Duration(seconds: 45);

Future<void> _until(
  WidgetTester tester,
  String what,
  Future<bool> Function() holds,
) async {
  final end = DateTime.now().add(const Duration(minutes: 3));
  while (DateTime.now().isBefore(end)) {
    await tester.pump(const Duration(milliseconds: 100));
    if (await holds()) return;
    await Future<void>.delayed(const Duration(milliseconds: 200));
  }
  fail('timed out waiting for $what');
}

/// Lets a page transition finish and leaves the screen for a moment, for
/// whoever watches the run.
Future<void> _hold(WidgetTester tester, [int seconds = 4]) async {
  for (var frame = 0; frame < seconds * 10; frame++) {
    await tester.pump(const Duration(milliseconds: 100));
    await Future<void>.delayed(const Duration(milliseconds: 100));
  }
}

Finder _chip(Uint8List game) => find.byKey(Key('vyrds-chip-${gameHex(game)}'));

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
  // spec: game-exit/every-game-has-a-way-out-on-this-device
  testWidgets('a game the referee never opened is cancelled for good', (
    tester,
  ) async {
    final core = await joinFresh(tester);
    await _until(
      tester,
      'the server to offer Vyrds',
      () => core.gameOffered(GameName.vyrds),
    );
    await core.setGameOn(GameName.vyrds, true);
    await _until(
      tester,
      'the admin to play Vyrds',
      () => core.userPlays(_akira, GameName.vyrds),
    );

    Future<Uint8List> startAndFill() async {
      final game = await core.startVyrdsGame(_lobby, [_akira]);
      await _until(tester, 'the admin to join', () async {
        final seats = await core.vyrdsGame(_lobby, game);
        return seats?.phase == VyrdsSeatPhase.active;
      });
      return game;
    }

    final stuck = await startAndFill();
    await tap(tester, _chip(stuck));
    await waitFor(tester, find.byKey(const Key('vyrds-referee-waiting')));
    await _hold(tester);
    expect(find.byKey(const Key('rack')), findsNothing);

    await tap(tester, find.byKey(const Key('vyrds-exit')));
    await waitFor(tester, find.byKey(const Key('game-exit-confirm')));
    await _hold(tester);
    await tap(tester, find.byKey(const Key('game-exit-confirm-button')));
    await waitFor(tester, find.byKey(const Key('vyrds-screen-cancelled')));
    await _hold(tester);
    await tester.pageBack();
    await waitForCount(tester, _chip(stuck), 0);
    await waitFor(tester, find.text('Vyrds · Game cancelled'));
    await _hold(tester);

    // The admin's device has seen the cancel, and the referee is back.
    final settled = DateTime.now().add(_refereeBack);
    while (DateTime.now().isBefore(settled)) {
      await _hold(tester, 1);
      expect(_chip(stuck), findsNothing);
    }
    expect(find.text('Vyrds · Game cancelled'), findsOneWidget);

    final next = await startAndFill();
    await tap(tester, _chip(next));
    await waitFor(
      tester,
      find.byKey(const Key('rack')),
      timeout: const Duration(minutes: 3),
    );
    await waitForCount(
      tester,
      find.byKey(const Key('vyrds-referee-waiting')),
      0,
    );
    await _hold(tester);

    await core.stop();
  });
}
