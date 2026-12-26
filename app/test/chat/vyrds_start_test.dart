// vyrds-games: the "Game" entry of the attachment sheet, the list of games behind
// it and the Vyrds player picker (change `vyrds-games`), on the fake core.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/attach_grid.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/profile/games_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const _bothGames = {GameName.pipopipette, GameName.vyrds};
const _entry = Key('attach-game');
const _list = Key('game-picker');
const _tile = Key('pick-game-vyrds');

/// Alice's device, with Vyrds on, in a group of akira, alice and bob on a
/// server whose referee plays both games.
FakeCoreService aliceWithVyrds() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ]
  ..offeredGames = _bothGames
  ..vyrdsOn = true;

const _dmWithBob = ChatSummary(
  chatId: 1,
  kind: ChatKindInfo.dm(peer: bob, waiting: false, closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

Future<void> openSheet(WidgetTester tester) =>
    tap(tester, find.byKey(const Key('attach-image')));

/// Opens the attachment sheet and taps its one "Game" entry.
Future<void> openGames(WidgetTester tester) async {
  await openSheet(tester);
  await tap(tester, find.byKey(_entry));
}

void main() {
  // spec: vyrds-games/one-game-entry
  testWidgets('one Game entry leads to both games, each explained', (
    tester,
  ) async {
    await openApp(tester, aliceWithVyrds());
    await openSheet(tester);
    expect(find.text('Game'), findsOneWidget);
    expect(find.text('Vyrds'), findsNothing);
    await tap(tester, find.byKey(_entry));
    expect(find.byKey(_list), findsOneWidget);
    for (final game in GameName.values) {
      expect(find.text(gameLabel(game)), findsOneWidget);
      expect(find.text(gameDescription(game)), findsOneWidget);
    }
    await tap(tester, find.byKey(const Key('pick-game-pipopipette')));
    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
  });

  // spec: vyrds-games/one-game-entry
  testWidgets('with only Vyrds on the entry goes straight to it', (
    tester,
  ) async {
    await openApp(tester, aliceWithVyrds()..pipopipetteOffOn = true);
    await openGames(tester);
    expect(find.byKey(_list), findsNothing);
    expect(find.byKey(const Key('new-vyrds-dialog')), findsOneWidget);
  });

  // spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
  testWidgets('no Vyrds entry on a server whose referee does not play it', (
    tester,
  ) async {
    final core = aliceWithVyrds()..offeredGames = {GameName.pipopipette};
    await openApp(tester, core);
    await openGames(tester);
    expect(find.byKey(_list), findsNothing);
    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('no Vyrds entry while this user has Vyrds off', (tester) async {
    final core = aliceWithVyrds()..vyrdsOn = false;
    await openApp(tester, core);
    await openGames(tester);
    expect(find.byKey(_list), findsNothing);
    expect(find.byKey(const Key('new-game-dialog')), findsOneWidget);
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('the picker offers only members who play Vyrds', (tester) async {
    final core = aliceWithVyrds()..vyrdsUsers.add('bob');
    await openApp(tester, core);
    await openGames(tester);
    await tap(tester, find.byKey(_tile));
    expect(find.byKey(const Key('new-vyrds-dialog')), findsOneWidget);
    expect(find.byKey(const Key('vyrds-invite-bob')), findsOneWidget);
    expect(find.byKey(const Key('vyrds-invite-akira')), findsNothing);
    expect(
      tester
          .widget<FilledButton>(find.byKey(const Key('vyrds-start')))
          .onPressed,
      isNull,
      reason: 'a game needs a second player',
    );
    await tap(tester, find.byKey(const Key('vyrds-invite-bob')));
    await tap(tester, find.byKey(const Key('vyrds-start')));
    expect(core.vyrdsStarted, hasLength(1));
    expect(core.vyrdsStarted.single.$1, 0);
    expect(core.vyrdsStarted.single.$2, [bob]);
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('cancelling the picker starts nothing', (tester) async {
    final core = aliceWithVyrds()..vyrdsUsers.add('bob');
    await openApp(tester, core);
    await openGames(tester);
    await tap(tester, find.byKey(_tile));
    await tap(tester, find.byKey(const Key('vyrds-invite-bob')));
    await tap(tester, find.text('Cancel'));
    expect(core.vyrdsStarted, isEmpty);
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('with nobody else playing Vyrds the picker says so', (
    tester,
  ) async {
    await openApp(tester, aliceWithVyrds());
    await openGames(tester);
    await tap(tester, find.byKey(_tile));
    expect(find.textContaining('Nobody else here'), findsOneWidget);
    expect(
      tester
          .widget<FilledButton>(find.byKey(const Key('vyrds-start')))
          .onPressed,
      isNull,
    );
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('in a DM the entry is greyed until the other user plays Vyrds', (
    tester,
  ) async {
    final core = aliceWithVyrds()..dmChats = [_dmWithBob];
    await openApp(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await openGames(tester);
    expect(tester.widget<ListTile>(find.byKey(_tile)).enabled, isFalse);
    expect(find.textContaining('has not turned Vyrds on'), findsOneWidget);
    await tap(tester, find.byKey(_tile));
    expect(find.byKey(_list), findsOneWidget);
    expect(core.vyrdsStarted, isEmpty);
  });

  // spec: vyrds-games/one-game-entry
  testWidgets('in a DM with someone who plays neither the entry is greyed', (
    tester,
  ) async {
    final core = aliceWithVyrds()
      ..gamesOffUsers.add('bob')
      ..dmChats = [_dmWithBob];
    await openApp(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await openSheet(tester);
    expect(tester.widget<AttachTile>(find.byKey(_entry)).enabled, isFalse);
    expect(find.textContaining('has games off'), findsOneWidget);
  });

  // spec: vyrds-games/only-vyrds-players-are-offered-and-invited
  testWidgets('in a DM with a Vyrds player the game starts with them', (
    tester,
  ) async {
    final core = aliceWithVyrds()
      ..vyrdsUsers.add('bob')
      ..dmChats = [_dmWithBob];
    await openApp(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await openGames(tester);
    expect(tester.widget<ListTile>(find.byKey(_tile)).enabled, isTrue);
    await tap(tester, find.byKey(_tile));
    expect(find.byKey(const Key('new-vyrds-dialog')), findsNothing);
    expect(core.vyrdsStarted, hasLength(1));
    expect(core.vyrdsStarted.single.$1, 1);
    expect(core.vyrdsStarted.single.$2, [bob]);
  });
}
