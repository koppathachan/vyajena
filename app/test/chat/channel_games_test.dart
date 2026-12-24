// Games in channels (change `channel-games`) over the fake core: the "Game"
// item, the dialog with open seats only, the pinned bar, and leaving mid-game.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'channels_test.dart' show channel;
import 'dms_test.dart' show aliceInGroup;

final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

Future<FakeCoreService> _inMusic(
  WidgetTester tester, {
  void Function(FakeCoreService core)? setup,
}) async {
  final core = aliceInGroup()
    ..channelList = [channel(-1, 'music', joined: true)];
  setup?.call(core);
  await openHome(tester, core);
  await tap(tester, find.byKey(const ValueKey('chat--1')));
  return core;
}

void main() {
  // spec: channels/games-in-a-channel
  // spec: channels/channel-games-have-open-seats-only
  testWidgets('a channel game is set up with open seats and no list of people', (
    tester,
  ) async {
    final core = await _inMusic(tester);
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-game')));

    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
    expect(find.byKey(const Key('new-game-channel-note')), findsOneWidget);
    expect(find.byType(CheckboxListTile), findsNothing);
    await tap(tester, find.byKey(const Key('new-game-seats-less')));
    expect(
      tester
          .widget<FilledButton>(find.byKey(const Key('new-game-start')))
          .onPressed,
      isNull,
      reason: 'a game needs somebody to play with',
    );
    await tap(tester, find.byKey(const Key('new-game-seats-more')));
    await tap(tester, find.byKey(const Key('new-game-seats-more')));
    await tap(tester, find.byKey(const Key('new-game-start')));

    final args = core.args['startGame']! as dynamic;
    expect(args.chatId, -1);
    expect(args.invitees, isEmpty);
    expect(args.openSeats, 2);
  });

  // spec: channels/games-in-a-channel
  testWidgets('an older server offers no game in a channel', (tester) async {
    await _inMusic(tester, setup: (core) => core.channelGamesOfferedOn = false);
    await tap(tester, find.byKey(const Key('attach-image')));
    expect(find.byKey(const Key('attach-game')), findsNothing);
  });

  // spec: channels/games-in-a-channel
  testWidgets('a channel game shows in the pinned bar', (tester) async {
    await _inMusic(
      tester,
      setup: (core) => core.setGame(
        -1,
        core.gameView(
          gameId: _gameId,
          players: const [alice, bob],
          youArePlayer: true,
          active: true,
          playerOnTurn: alice,
        ),
      ),
    );
    expect(find.byKey(Key('game-chip-${gameHex(_gameId)}')), findsOneWidget);
  });

  // spec: channels/leaving-a-channel-resigns-its-games
  testWidgets('leaving mid-game says that it resigns, and asks', (
    tester,
  ) async {
    final core = await _inMusic(
      tester,
      setup: (core) =>
          core.unfinished = [UnfinishedGameView(chatId: -1, gameId: _gameId)],
    );
    Future<void> leave() async {
      await tap(tester, find.byKey(const Key('channel-menu')));
      await tap(tester, find.byKey(const Key('channel-leave')));
    }

    await leave();
    expect(find.text('You will resign 1 unfinished game in it.'), findsOneWidget);
    await tap(tester, find.text('Cancel'));
    expect(core.args.containsKey('leaveChannel'), isFalse);

    await leave();
    await tap(tester, find.byKey(const Key('leave-channel-confirm')));
    expect(core.args['leaveChannel'], -1);
  });
}
