// vyrds-games: Vyrds games on the fake core for widget tests: Alice's device
// with Vyrds on, and a lobby game Bob started, after his first move. Alice
// plays it, or watches Bob play Akira.
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/game_card.dart' show gameHex;
import 'package:vyajena/core/core_service.dart';

import 'app.dart';
import 'fake_core_service.dart';
import 'vyrds_wire.dart';

/// Alice's device, with Vyrds on, in a group of akira, alice and bob on a
/// server whose referee plays both games.
FakeCoreService vyrdsPlayer() => FakeCoreService(storedUser: alice)
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ]
  ..offeredGames = {GameName.pipopipette, GameName.vyrds}
  ..vyrdsOn = true;

/// The bytes a seat of [user] is named by.
String seatOf(UserRef user) => '${user.username}@${user.serverId}';

/// Bob's first word, as (row, column, letter).
const bobsWord = [(7, 7, 'H'), (7, 8, 'I')];

/// The letters of Alice's rack, in order.
const alicesRack = 'QATSXRL';

/// Alice's own view after Bob's first move: his tiles on the board, her
/// rack, and her turn.
Uint8List alicesView() => vyrdsView(
  seats: [(seatOf(bob), 5), (seatOf(alice), 0)],
  seat: 1,
  board: bobsWord,
  rack: alicesRack,
  toMove: 1,
  moveNumber: 1,
);

/// The table after Bob's first move with no rack, as a member who holds no
/// seat gets it; [second] plays Bob.
Uint8List publicView([UserRef second = alice]) => vyrdsView(
  seats: [(seatOf(bob), 5), (seatOf(second), 0)],
  board: bobsWord,
  toMove: 1,
  moveNumber: 1,
);

/// What the referee last said of a game: by default this device's own
/// [view], with the ruleset, and no move waiting.
VyrdsTableInfo vyrdsTable({
  Uint8List? view,
  bool own = true,
  bool moveWaiting = false,
  int moveNumber = 1,
}) => VyrdsTableInfo(
  moveNumber: moveNumber,
  view: view ?? Uint8List(0),
  own: own,
  ruleset: vyrdsRuleset(),
  refusal: Uint8List(0),
  moveWaiting: moveWaiting,
);

/// Installs the lobby game Bob started with [second], being played, on
/// [core] and returns its id, with [table] as what the referee last said.
/// Alice holds a seat only when she is [second].
Uint8List playBobAnd(
  FakeCoreService core, {
  UserRef second = alice,
  VyrdsTableInfo? table,
}) {
  final seats = core.vyrdsSeatsInfo(
    starter: bob,
    joined: [bob, second],
    youArePlayer: second == alice,
  );
  core.setVyrdsGame(0, seats, table: table);
  return seats.gameId;
}

/// A phone held upright, which the Vyrds board is laid out for.
void phone(WidgetTester tester) {
  tester.view.physicalSize = const Size(390, 844);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

Finder vyrdsChip(Uint8List gameId) =>
    find.byKey(Key('vyrds-chip-${gameHex(gameId)}'));

/// The start entry of a game in the chat's history.
Finder vyrdsCard(Uint8List gameId) =>
    find.byKey(ValueKey('vyrds-card-${gameHex(gameId)}'));

/// The result card of a game in the chat's history.
Finder vyrdsResult(Uint8List gameId) =>
    find.byKey(ValueKey('vyrds-result-${gameHex(gameId)}'));

/// A table of Bob (31) and Alice (44) that Alice won.
VyrdsTableInfo alicesWin() => vyrdsTable(
  view: vyrdsView(
    seats: [(seatOf(bob), 31), (seatOf(alice), 44)],
    seat: 1,
    board: bobsWord,
    rack: 'Q',
    moveNumber: 9,
    winners: const [1],
  ),
  moveNumber: 9,
);

/// The table of a game that ended when the player in seat [resigned] gave up:
/// bob, alice and, with [third], akira, in that order.
VyrdsTableInfo resignedTable({
  required int resigned,
  required List<int> winners,
  bool third = false,
}) => vyrdsTable(
  view: vyrdsView(
    seats: [
      (seatOf(bob), 31),
      (seatOf(alice), 44),
      if (third) (seatOf(akira), 12),
    ],
    seat: 1,
    board: bobsWord,
    rack: 'Q',
    moveNumber: 9,
    winners: winners,
    resigned: resigned,
  ),
  moveNumber: 9,
);

/// The text of the `Text` with [key].
String textOf(WidgetTester tester, String key) =>
    tester.widget<Text>(find.byKey(Key(key))).data!;
