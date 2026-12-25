// vyrds-games: one Vyrds game as bytes between the core and the `vyrds_ui`
// game widget (change `vyrds-games`), on the fake core: the app hands the
// bytes over unread, a move counts only once the referee has answered, and a
// view lives only in the Vyrds folder, in memory.
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/names.dart';
import 'package:vyajena/vyrds/vyrds_channel.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/vyrds_games.dart';
import '../support/vyrds_wire.dart';

final _move = Uint8List.fromList([0x0a, 0x02, 0x08, 0x01]);

/// Lets the channel read the core after an event.
Future<void> _turn() => Future<void>.delayed(Duration.zero);

/// A channel for Alice's own views of the game [id], closed with the test.
VyrdsChannel _open(FakeCoreService core, Uint8List id, {bool own = true}) {
  final channel = VyrdsChannel(core, 0, id, own: own);
  addTearDown(channel.close);
  return channel;
}

void main() {
  // spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
  test('the channel hands the ruleset, the views and the move over as the '
      'bytes they are', () async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    final channel = _open(core, id);

    expect(await channel.ruleset, vyrdsRuleset());
    expect(await channel.views.first, alicesView());

    final next = vyrdsView(
      seats: [(seatOf(bob), 5), (seatOf(alice), 6)],
      seat: 1,
      board: [...bobsWord, (8, 7, 'A')],
      rack: 'QTSXRLE',
      moveNumber: 2,
    );
    final later = channel.views.skip(1).first;
    final sent = channel.send(_move, 1);
    await _turn();
    expect(core.vyrdsMoves.single, _move);
    core.setVyrdsTable(
      0,
      id,
      moveNumber: 2,
      view: next,
      ruleset: vyrdsRuleset(),
    );
    expect(await later, next);
    expect(await sent, isNull);
  });

  // spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
  test('a preview is the core\'s own answer, unread', () async {
    final answer = Uint8List.fromList([0x08, 0x0c]);
    final core = vyrdsPlayer()..vyrdsPreviewAnswer = answer;
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    final channel = _open(core, id);

    expect(await channel.preview(_move), answer);
    core.vyrdsPreviewAnswer = null;
    expect(await channel.preview(_move), isNull);
  });

  // spec: vyrds-games/the-game-waits-for-the-referee
  test('a move is answered only once the referee has answered', () async {
    final core = vyrdsPlayer();
    final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
    final channel = _open(core, id);
    await channel.ruleset;

    var answered = false;
    final sent = channel.send(_move, 1).whenComplete(() => answered = true);
    await _turn();
    await _turn();
    expect(answered, isFalse, reason: 'the move waits for the referee');

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
      moveWaiting: true,
    );
    await _turn();
    expect(answered, isFalse, reason: 'a change that is no answer');

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 2,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    expect(await sent, isNull);
  });

  // spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
  test(
    'a refused move is answered with the referee\'s refusal bytes',
    () async {
      final core = vyrdsPlayer();
      final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
      final channel = _open(core, id);
      await channel.ruleset;

      final sent = channel.send(_move, 1);
      await _turn();
      core.setVyrdsTable(
        0,
        id,
        moveNumber: 1,
        view: alicesView(),
        ruleset: vyrdsRuleset(),
        refusal: vyrdsNotAWord('QAT'),
      );
      expect(await sent, vyrdsNotAWord('QAT'));
    },
  );

  // spec: vyrds-games/the-game-waits-for-the-referee
  test(
    'a move the core does not take is an error, and nothing waits',
    () async {
      final core = vyrdsPlayer()
        ..fails['sendVyrdsMove'] = StateError('a move already waits');
      final id = playBobAnd(core, table: vyrdsTable(view: alicesView()));
      final channel = _open(core, id);

      await expectLater(channel.send(_move, 1), throwsStateError);
      expect(core.vyrdsMoves, isEmpty);
    },
  );

  // spec: vyrds-games/the-game-waits-for-the-referee
  test(
    'the ruleset and the first view come when the referee sends them',
    () async {
      final core = vyrdsPlayer();
      final id = playBobAnd(core);
      final channel = _open(core, id);

      var ruled = false;
      final ruleset = channel.ruleset.whenComplete(() => ruled = true);
      final first = channel.views.first;
      await _turn();
      await _turn();
      expect(ruled, isFalse);

      core.setVyrdsTable(
        0,
        id,
        moveNumber: 1,
        view: alicesView(),
        ruleset: vyrdsRuleset(),
      );
      expect(await ruleset, vyrdsRuleset());
      expect(await first, alicesView());
    },
  );

  // spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
  test('a player\'s channel carries only that device\'s own views, and a '
      'watcher\'s only the table', () async {
    final core = vyrdsPlayer();
    final id = playBobAnd(
      core,
      table: vyrdsTable(view: publicView(), own: false),
    );
    final player = _open(core, id);
    final watcher = _open(core, id, own: false);
    final seen = <Uint8List>[];
    final watched = <Uint8List>[];
    final ownViews = player.views.listen(seen.add);
    final tables = watcher.views.listen(watched.add);
    addTearDown(ownViews.cancel);
    addTearDown(tables.cancel);
    await _turn();
    await _turn();

    expect(seen, isEmpty, reason: 'the table is not the player\'s view');
    expect(watched, [publicView()]);

    core.setVyrdsTable(
      0,
      id,
      moveNumber: 1,
      view: alicesView(),
      ruleset: vyrdsRuleset(),
    );
    await _turn();
    await _turn();

    expect(seen, [alicesView()]);
    expect(watched, [publicView()], reason: 'a watcher gets no rack');
  });

  // spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
  test(
    'only the Vyrds folder reads a view, and it stores and logs nothing',
    () {
      final allowed = {
        'dart:async',
        'dart:convert',
        'dart:typed_data',
        'package:flutter/foundation.dart',
        'package:flutter/material.dart',
        'package:vyrds_ui/vyrds_ui.dart',
      };
      final directive = RegExp(
        r"""^\s*(?:import|export)\s+['"]([^'"]+)['"]""",
        multiLine: true,
      );
      final log = RegExp(r'\b(print|debugPrint|log|debugPrintStack)\(');
      final view = RegExp(r'\b(vyrdsTable|VyrdsTableInfo)\b');
      final bad = <String>[];
      final files = Directory('lib')
          .listSync(recursive: true)
          .whereType<File>()
          .where((file) => file.path.endsWith('.dart'));
      for (final file in files) {
        final path = file.path.replaceAll(r'\', '/');
        final text = file.readAsStringSync();
        if (path.startsWith('lib/vyrds/')) {
          for (final match in directive.allMatches(text)) {
            final uri = match.group(1)!;
            if (uri.contains(':') && !allowed.contains(uri)) {
              bad.add('$path imports $uri');
            }
          }
          if (log.hasMatch(text)) bad.add('$path logs');
        } else if (!path.startsWith('lib/core/') &&
            !path.startsWith('lib/src/rust/') &&
            view.hasMatch(text)) {
          bad.add('$path reads a view');
        }
      }
      expect(bad, isEmpty);
    },
  );

  // spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
  test('a seat is named as the app names its user', () async {
    final core = vyrdsPlayer()..displayNames[seatOf(bob)] = 'Bobby';
    final names = UserNames(core);
    await names.load(const [bob, alice]);
    final nameOf = vyrdsSeatName(names);
    Uint8List bytes(String text) => Uint8List.fromList(text.codeUnits);

    expect(nameOf(0, bytes(seatOf(bob))), 'Bobby');
    expect(nameOf(1, bytes(seatOf(alice))), names.of(alice));
    expect(nameOf(0, bytes('nobody')), isNull);
    expect(nameOf(0, Uint8List(0)), isNull);
  });
}
