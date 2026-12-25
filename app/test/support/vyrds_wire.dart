// vyrds-games: `vyrds.v1` bytes for widget tests. The views and the refusal
// are written by hand, field by field, with the field numbers of the Vyrds
// wire contract as the `vyrds_ui` package reads them; the ruleset is the
// classic one as the Vyrds Rust code encodes it (`vyrds_wire/ruleset.bin`, a
// copy of the package's own wire fixture at the pinned revision).
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

class _Writer {
  final BytesBuilder _out = BytesBuilder();

  void number(int field, int value) {
    if (value == 0) return;
    _varint(field << 3);
    _varint(value);
  }

  void bytes(int field, List<int> body) {
    _varint(field << 3 | 2);
    _varint(body.length);
    _out.add(body);
  }

  void text(int field, String value) {
    if (value.isNotEmpty) bytes(field, utf8.encode(value));
  }

  Uint8List done() => _out.takeBytes();

  void _varint(int value) {
    var rest = value;
    while (rest >= 0x80) {
      _out.addByte(rest & 0x7f | 0x80);
      rest >>= 7;
    }
    _out.addByte(rest);
  }
}

Uint8List _message(void Function(_Writer writer) write) {
  final writer = _Writer();
  write(writer);
  return writer.done();
}

/// The bytes of the classic `Ruleset`: a 15×15 board, the letters A to Z and
/// a rack of seven.
Uint8List vyrdsRuleset() =>
    File('test/support/vyrds_wire/ruleset.bin').readAsBytesSync();

/// The bytes of a `GameView`. [seats] are the players in the order of play,
/// each the user id its seat is named by (`username@server`) and its score;
/// [seat] is the one the view was made for. [board] holds the played tiles
/// as (row, column, letter). An empty [rack] makes the table with no rack.
/// With [winners] the game has ended with the seats' scores as final;
/// [resigned] is the seat whose resignation ended it.
Uint8List vyrdsView({
  required List<(String, int)> seats,
  int seat = 0,
  List<(int, int, String)> board = const [],
  String rack = '',
  int bagCount = 86,
  int toMove = 0,
  int moveNumber = 0,
  List<int>? winners,
  int? resigned,
}) => _message((view) {
  view
    ..bytes(1, List.filled(16, 0xA1))
    ..number(2, winners == null ? 2 : 3)
    ..number(3, seat);
  for (final (user, score) in seats) {
    view.bytes(
      4,
      _message(
        (one) => one
          ..number(1, 1)
          ..bytes(2, utf8.encode(user))
          ..number(3, score),
      ),
    );
  }
  for (final (row, col, letter) in board) {
    view.bytes(
      5,
      _message(
        (tile) => tile
          ..number(1, row)
          ..number(2, col)
          ..text(3, letter),
      ),
    );
  }
  for (final letter in rack.split('')) {
    view.bytes(6, _message((tile) => tile.text(1, letter)));
  }
  view
    ..number(7, bagCount)
    ..number(8, toMove)
    ..number(9, moveNumber);
  if (winners != null) {
    view.bytes(
      11,
      _message((result) {
        result
          ..bytes(1, [for (final (_, score) in seats) score])
          ..bytes(2, winners);
        if (resigned != null) result.number(4, resigned);
      }),
    );
  }
});

/// The bytes of a `MoveRefusal`: [word] is not an allowed word.
Uint8List vyrdsNotAWord(String word) => _message(
  (refusal) => refusal
    ..number(1, 16)
    ..text(2, word),
);
