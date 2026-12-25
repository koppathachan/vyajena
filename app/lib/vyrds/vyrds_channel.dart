// vyrds-games: Vyrds payloads are bytes to vyajena; The game waits for the
// referee; Racks stay in the core and on their owner's screen (change
// `vyrds-games`). One Vyrds game as the bytes the core holds of it, carried
// to the `vyrds_ui` game widget and back. The app reads none of these bytes:
// each is a `vyrds.v1` message the widget reads and writes. A view is held in
// memory only, for the board that draws it, and goes into no log line and no
// storage.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:vyrds_ui/vyrds_ui.dart';

import '../app/names.dart';
import '../chat/game_card.dart' show sameGame;
import '../core/core_service.dart';

/// Reads a seat's name for the game widget. A seat's name bytes are its
/// player's user id, `username@server`; the seat shows the name the app shows
/// for that user, once [names] has loaded it. Bytes that are no user id give
/// no name.
SeatNameReader vyrdsSeatName(UserNames names) => (seat, name) {
  final id = utf8.decode(name, allowMalformed: true);
  final at = id.indexOf('@');
  if (at <= 0 || at == id.length - 1) return null;
  return names.of(
    UserRef(username: id.substring(0, at), serverId: id.substring(at + 1)),
  );
};

/// The Vyrds game [gameId] of [chatId] as a [GameChannel] over the core.
///
/// With [own] it carries only this device's own views, each with its user's
/// rack, and sends that user's moves; without, it carries only the table
/// with no rack, for someone who watches. It follows the core's
/// `GameChanged` events until [close].
class VyrdsChannel implements GameChannel {
  VyrdsChannel(this.core, this.chatId, this.gameId, {required this.own}) {
    _events = core.events.listen(_onEvent);
    unawaited(_refresh());
  }

  final CoreService core;
  final int chatId;
  final Uint8List gameId;

  /// Whether this channel carries the device's own views or the public table.
  final bool own;

  late final StreamSubscription<CoreEvent> _events;
  final StreamController<VyrdsTableInfo?> _tables =
      StreamController.broadcast();
  final StreamController<Uint8List> _views = StreamController.broadcast();
  final Completer<Uint8List> _ruleset = Completer();
  Uint8List? _view;
  int _reads = 0;
  bool _closed = false;

  @override
  Future<Uint8List> get ruleset => _ruleset.future;

  @override
  Stream<Uint8List> get views => Stream.multi((listener) {
    final held = _view;
    if (held != null) listener.add(held);
    final later = _views.stream.listen(listener.add, onDone: listener.close);
    listener.onCancel = later.cancel;
  });

  /// Sends [move] and waits for the referee: the move counts only once the
  /// core says no move waits. The core judges it on the view it holds, so
  /// [moveNumber] is not passed on.
  @override
  Future<Uint8List?> send(Uint8List move, int moveNumber) async {
    await core.sendVyrdsMove(chatId, gameId, move);
    final answered = _tables.stream.firstWhere(
      (table) => table == null || !table.moveWaiting,
    );
    unawaited(_refresh());
    final table = await answered;
    return table == null || table.refusal.isEmpty ? null : table.refusal;
  }

  @override
  Future<Uint8List?> preview(Uint8List move) =>
      core.vyrdsPreview(chatId, gameId, move);

  /// Stops following the core. A move still waiting for the referee stays
  /// queued in the core; its [send] ends with an error.
  void close() {
    if (_closed) return;
    _closed = true;
    _view = null;
    unawaited(_events.cancel());
    unawaited(_tables.close());
    unawaited(_views.close());
  }

  void _onEvent(CoreEvent event) {
    if (event is CoreEvent_GameChanged &&
        event.chatId == chatId &&
        sameGame(event.gameId, gameId)) {
      unawaited(_refresh());
    }
  }

  /// Reads the game from the core again. Only the newest read counts, so a
  /// read that began before a move was sent never answers for it.
  Future<void> _refresh() async {
    final read = ++_reads;
    final VyrdsTableInfo? table;
    try {
      table = await core.vyrdsTable(chatId, gameId);
    } on Object {
      return;
    }
    if (_closed || read != _reads) return;
    if (table != null) {
      if (table.ruleset.isNotEmpty && !_ruleset.isCompleted) {
        _ruleset.complete(table.ruleset);
      }
      if (table.view.isNotEmpty &&
          table.own == own &&
          !listEquals(table.view, _view)) {
        _view = table.view;
        _views.add(table.view);
      }
    }
    _tables.add(table);
  }
}
