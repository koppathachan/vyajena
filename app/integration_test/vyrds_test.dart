// Vyrds on a simulator or emulator against a real temp chat server, game
// server and referee (change `vyrds-games`, task 10.3). Run it with
// `integration_test/run.sh <device> vyrds`: the script starts the servers and
// `refereed`, and on the host the admin's device
// (bridge/tests/app_peer_vyrds.rs). This app is Bob's phone.
//
// End to end: Bob turns Vyrds on from the Games screen, starts a game with the
// admin in the lobby, and plays on the full-screen board. The referee deals,
// judges Bob's two moves and the admin's pass, and ends the game on the
// admin's resignation; the app shows the result.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:vyajena/chat/game_card.dart' show gameHex;
import 'package:vyajena/core/core_service.dart';

import 'support.dart';

const _lobby = 0;
const _akira = UserRef(username: 'akira', serverId: 'chat');

/// Two-letter words of the referee's word list.
final _shortWords =
    'AA AB AD AE AG AH AI AL AM AN AR AS AT AW AX AY '
            'BA BE BI BO BY DA DE DO ED EF EH EL EM EN ER ES '
            'EX FA GO HA HE HI HM HO ID IF IN IS IT JO KA LA '
            'LI LO MA ME MI MO MU MY NA NE NO NU OD OE OF OH '
            'OM ON OP OR OS OW OX OY PA PE PI RE SH SO TA TI '
            'TO UH UM UN UP US UT WE WO XI YA YE YO ZA'
        .split(' ')
        .toSet();

/// Reads from the core until [read] gives a value, in real time.
Future<T> _until<T>(
  WidgetTester tester,
  String what,
  Future<T?> Function() read, {
  Duration timeout = const Duration(minutes: 3),
}) async {
  final end = DateTime.now().add(timeout);
  while (DateTime.now().isBefore(end)) {
    await tester.pump(const Duration(milliseconds: 100));
    final value = await read();
    if (value != null) return value;
    await Future<void>.delayed(const Duration(milliseconds: 200));
  }
  fail('timed out waiting for $what');
}

/// The table once [moves] moves are accepted and no move of this phone waits.
Future<VyrdsTableInfo> _afterMoves(
  WidgetTester tester,
  CoreService core,
  Uint8List game,
  int moves,
) => _until(tester, '$moves accepted moves', () async {
  final table = await core.vyrdsTable(_lobby, game);
  return table != null && table.moveNumber >= moves && !table.moveWaiting
      ? table
      : null;
});

/// The letter on each rack tile, by its place on the rack. A blank tile shows
/// no letter and is left out.
Map<int, String> _rack(WidgetTester tester) {
  final letters = <int, String>{};
  for (var place = 0; place < 7; place++) {
    final letter = find.descendant(
      of: find.byKey(ValueKey('rack-tile-$place')),
      matching: find.byKey(const Key('tile-letter')),
    );
    if (letter.evaluate().isEmpty) continue;
    letters[place] = tester.widget<Text>(letter).data ?? '';
  }
  return letters;
}

/// Drags with a finger from the middle of [from] to the middle of [to].
Future<void> _drag(WidgetTester tester, Finder from, Finder to) async {
  final start = tester.getCenter(from);
  final target = tester.getCenter(to);
  final gesture = await tester.startGesture(start);
  await tester.pump(const Duration(milliseconds: 100));
  for (final part in [0.25, 0.5, 0.75, 1.0]) {
    await gesture.moveTo(Offset.lerp(start, target, part)!);
    await tester.pump(const Duration(milliseconds: 60));
  }
  await gesture.up();
  await tester.pump(const Duration(milliseconds: 300));
}

/// Places a two-letter word from the rack across the middle of the board and
/// plays it. False when the rack holds none of [_shortWords] or the referee
/// refused the word.
Future<bool> _playAWord(
  WidgetTester tester,
  CoreService core,
  Uint8List game,
) async {
  final rack = _rack(tester);
  for (final first in rack.entries) {
    for (final second in rack.entries) {
      if (first.key == second.key) continue;
      if (!_shortWords.contains('${first.value}${second.value}')) continue;
      await _drag(
        tester,
        find.byKey(ValueKey('rack-tile-${first.key}')),
        find.byKey(const ValueKey('cell-7-7')),
      );
      await _drag(
        tester,
        find.byKey(ValueKey('rack-tile-${second.key}')),
        find.byKey(const ValueKey('cell-7-8')),
      );
      await waitFor(tester, find.byKey(const ValueKey('waiting-tile-7-8')));
      await waitFor(tester, find.byKey(const Key('preview-line')));
      await tap(tester, find.byKey(const Key('play-button')));
      final accepted = await _until(tester, "the referee's answer", () async {
        final table = await core.vyrdsTable(_lobby, game);
        if (table == null || table.moveWaiting) return null;
        if (table.moveNumber >= 1) return true;
        return table.refusal.isEmpty ? null : false;
      });
      debugPrint(
        'vyrds_test: ${first.value}${second.value} '
        '${accepted ? 'accepted' : 'refused'}',
      );
      if (!accepted) await tap(tester, find.byKey(const Key('recall-button')));
      return accepted;
    }
  }
  debugPrint('vyrds_test: no short word in ${rack.values.join()}');
  return false;
}

double _top(WidgetTester tester, Finder finder) => tester.getTopLeft(finder).dy;

/// Lets a page transition finish and leaves the screen for a moment, for
/// whoever watches the run.
Future<void> _hold(WidgetTester tester) async {
  for (var frame = 0; frame < 15; frame++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> _pass(WidgetTester tester) async {
  await tap(tester, find.byKey(const Key('pass-button')));
  await tap(tester, find.byKey(const Key('confirm-button')));
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // spec: vyrds-games/turning-vyrds-on-shows-the-notice-first
  // spec: vyrds-games/seats-are-filled-with-the-game-events
  // spec: vyrds-games/the-game-waits-for-the-referee
  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  testWidgets('a Vyrds game is played against the admin and the referee', (
    tester,
  ) async {
    final core = await joinFresh(tester);
    await _until(
      tester,
      'the server to offer Vyrds',
      () async => await core.gameOffered(GameName.vyrds) ? true : null,
    );

    // Bob turns Vyrds on from the Games screen and agrees to the notice.
    await tester.pageBack();
    await tester.pump(const Duration(milliseconds: 500));
    await tap(tester, find.byKey(const Key('tab-profile')));
    await waitFor(tester, find.byKey(const Key('profile-list')));
    await tester.scrollUntilVisible(
      find.byKey(const Key('games-entry')),
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await tap(tester, find.byKey(const Key('games-entry')));
    await tap(tester, find.byKey(const Key('game-toggle-vyrds')));
    await waitFor(tester, find.byKey(const Key('vyrds-notice')));
    await tap(tester, find.byKey(const Key('vyrds-notice-agree')));
    await _until(
      tester,
      'Vyrds to be on',
      () async => await core.plays(GameName.vyrds) ? true : null,
    );
    await tester.pageBack();
    await tester.pump(const Duration(milliseconds: 500));
    await tap(tester, find.byKey(const Key('tab-chats')));
    await tap(tester, find.text('#lobby'));
    await waitFor(tester, find.byKey(const Key('composer')));
    await _until(
      tester,
      'the admin to play Vyrds',
      () async => await core.userPlays(_akira, GameName.vyrds) ? true : null,
    );

    // He starts a game with the admin from the attachment sheet.
    // A Pipopipette game first: the Vyrds game must stand where it does.
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    await tap(tester, find.byKey(const Key('pick-game-pipopipette')));
    await waitFor(tester, find.byKey(const Key('new-game-dialog')));
    await tap(tester, find.byKey(const Key('invite-akira')));
    await tap(tester, find.byKey(const Key('new-game-start')));
    final dots = await _until(tester, 'the Pipopipette game', () async {
      final games = await core.gamesInChat(_lobby);
      return games.isEmpty ? null : games.first;
    });
    final dotsChip = find.byKey(Key('game-chip-${gameHex(dots)}'));
    await waitFor(tester, dotsChip);

    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));
    await tap(tester, find.byKey(const Key('pick-game-vyrds')));
    await tap(tester, find.byKey(const Key('vyrds-invite-akira')));
    await tap(tester, find.byKey(const Key('vyrds-start')));
    final game = await _until(tester, 'the game in the lobby', () async {
      final games = await core.vyrdsGames(_lobby);
      return games.isEmpty ? null : games.first.gameId;
    });
    final chip = find.byKey(Key('vyrds-chip-${gameHex(game)}'));
    await waitFor(tester, chip);

    // Both games are a slim line in the history, in the order they were
    // started, and a chip in the bar.
    final line = find.byKey(ValueKey('vyrds-card-${gameHex(game)}'));
    final dotsLine = find.byKey(const Key('game-card'));
    await waitFor(tester, line);
    expect(dotsLine, findsOneWidget);
    expect(_top(tester, line), greaterThan(_top(tester, dotsLine)));
    await waitFor(tester, find.text('Vyrds · Waiting — 1 joined · 1 invited'));
    await _hold(tester);
    await tap(tester, line);
    await waitFor(tester, find.byKey(const Key('vyrds-waiting')));
    expect(find.byKey(const Key('vyrds-cancel')), findsOneWidget);
    await _hold(tester);
    await tester.pageBack();
    await tester.pump(const Duration(milliseconds: 500));
    await tap(tester, dotsChip);
    await waitFor(tester, find.byKey(const Key('game-waiting')));
    await _hold(tester);
    await tester.pageBack();
    await tester.pump(const Duration(milliseconds: 500));

    // The admin joins from the host, and the referee deals.
    await _until(tester, 'the admin to join', () async {
      final seats = await core.vyrdsGame(_lobby, game);
      return seats?.phase == VyrdsSeatPhase.active ? true : null;
    });
    await tap(tester, chip);
    await waitFor(tester, find.byKey(const Key('vyrds-screen')));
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
    for (var place = 0; place < 7; place++) {
      expect(find.byKey(ValueKey('rack-tile-$place')), findsOneWidget);
    }

    // Bob moves first: a word if his rack holds a short one, else a pass. The
    // move counts when the referee has answered.
    final placed = await _playAWord(tester, core, game);
    if (!placed) await _pass(tester);
    await _afterMoves(tester, core, game, 1);
    if (placed) {
      await waitFor(tester, find.byKey(const ValueKey('board-tile-7-7')));
      await waitFor(tester, find.byKey(const ValueKey('board-tile-7-8')));
    }

    // The admin passes; Bob passes; the admin resigns and the result shows.
    await _afterMoves(tester, core, game, 2);
    await waitForCount(
      tester,
      find.byKey(const Key('vyrds-referee-waiting')),
      0,
    );
    await _pass(tester);
    await _afterMoves(tester, core, game, 4);
    await waitFor(tester, find.byKey(const Key('result-panel')));
    expect(
      tester.widget<Text>(find.byKey(const Key('result-headline'))).data,
      isNotEmpty,
    );

    // Back in the chat the game has left the bar; its result card stands in
    // the history below its start line and says who won.
    await tester.pageBack();
    final result = find.byKey(ValueKey('vyrds-result-${gameHex(game)}'));
    await waitFor(tester, result);
    expect(
      tester.widget<Text>(find.byKey(const Key('vyrds-you-result'))).data,
      'You win!',
    );
    expect(
      tester.widget<Text>(find.byKey(const Key('vyrds-result'))).data,
      'akira resigned, bob wins',
    );
    expect(find.text('Vyrds · akira resigned, bob wins'), findsOneWidget);
    expect(line, findsOneWidget);
    expect(_top(tester, result), greaterThan(_top(tester, line)));
    await waitForCount(tester, chip, 0);
    await _hold(tester);

    // The Pipopipette game is cancelled: its result card stands below, in the
    // same place of the chat.
    await tap(tester, dotsChip);
    await tester.pump(const Duration(milliseconds: 500));
    await tap(tester, find.byKey(const Key('game-resign')));
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pageBack();
    final dotsResult = find.byKey(const Key('game-summary'));
    await waitFor(tester, dotsResult);
    expect(_top(tester, dotsResult), greaterThan(_top(tester, result)));
    await _hold(tester);

    await core.stop();
  });
}
