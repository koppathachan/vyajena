// vyrds-games: A Vyrds game shows like any game and opens its own board; The
// game waits for the referee (change `vyrds-games`). The Vyrds games of one
// chat as its history entries and its bar chips show them. The core gives a
// game its places in the history; what stands there is read here, from the
// core, and again on every `GameChanged`. What a table shows is read by the
// `vyrds_ui` package from the core's bytes; only whose turn it is, the
// scores and the outcome are kept here, never a tile (vyrds-games: Racks
// stay in the core and on their owner's screen).
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:vyrds_ui/vyrds_ui.dart';

import '../app/names.dart';
import '../chat/game_card.dart' show gameHex, sameGame;
import '../chat/game_exit.dart' show gameLeftText;
import '../core/core_service.dart';
import 'vyrds_channel.dart';

/// What the app says while a game waits for the referee.
const vyrdsRefereeWaitingText = 'Waiting for the referee';

/// What the board says to a player whose device holds the table but not their
/// tiles.
const vyrdsTilesWaitingText = 'Waiting for the referee to send your tiles';

/// Everyone the seats of a Vyrds game name.
Set<UserRef> vyrdsPlayers(VyrdsSeatsInfo seats) => {
  ?seats.starter,
  ...seats.joined,
  ...seats.waitingFor,
  ...seats.declined,
  ...seats.order,
};

/// vyrds-games: The game waits for the referee. Whether the game being
/// played waits for the referee on this device: it holds no view or no
/// ruleset to draw, a player's device holds no view of its own, or a move of
/// it has no answer yet.
bool vyrdsWaitsForReferee(VyrdsSeatsInfo seats, VyrdsTableInfo? table) =>
    table == null ||
    table.view.isEmpty ||
    table.ruleset.isEmpty ||
    table.moveWaiting ||
    (seats.youArePlayer && !table.own);

/// What a table shows that a card and a chip tell: no tile of it.
@immutable
class VyrdsStanding {
  const VyrdsStanding({
    required this.names,
    required this.scores,
    required this.toMove,
    required this.yourTurn,
    this.seat,
    this.outcome,
  });

  /// What [snapshot], read by the game widget's package, shows.
  factory VyrdsStanding.of(GameSnapshot snapshot) => VyrdsStanding(
    names: [
      for (final (index, seat) in snapshot.seats.indexed)
        VyrdsStrings.seatName(seat.name, index),
    ],
    scores: [for (final seat in snapshot.seats) seat.score],
    toMove: snapshot.toMove,
    yourTurn: snapshot.isMyTurn,
    seat: snapshot.watching ? null : snapshot.seat,
    outcome: snapshot.result,
  );

  /// The name of each seat, in the order of play.
  final List<String> names;

  /// The score of each seat.
  final List<int> scores;

  /// The seat to move.
  final int toMove;

  /// It is this user's turn.
  final bool yourTurn;

  /// This user's seat; null when the table was read with no rack.
  final int? seat;

  /// How the game came out, once it has ended.
  final GameOutcome? outcome;

  bool get ended => outcome != null;
}

/// One Vyrds game of a chat.
@immutable
class VyrdsGame {
  const VyrdsGame({
    required this.seats,
    this.standing,
    this.refereeWaiting = false,
  });

  final VyrdsSeatsInfo seats;

  /// What the table shows, once the device holds a view of it.
  final VyrdsStanding? standing;

  /// The game is being played and waits for the referee
  /// ([vyrdsWaitsForReferee]).
  final bool refereeWaiting;

  Uint8List get id => seats.gameId;

  bool get cancelled => seats.phase == VyrdsSeatPhase.cancelled;

  bool get ended => standing?.ended ?? false;

  /// The seats still fill, or the game is being played, and this user has not
  /// cleared it (game-exit: Every game has a way out on this device).
  bool get going => !cancelled && !ended && !seats.cleared;
}

/// The outcome of an ended game for whoever looks at it. When the referee's
/// result says a player resigned, that comes first: the winner of such a game
/// can hold the lower score.
String vyrdsOutcomeText(VyrdsStanding standing) {
  final outcome = standing.outcome;
  final winners = [
    for (final seat in outcome?.winners ?? const <int>[]) standing.names[seat],
  ];
  final resigned = outcome?.resigned;
  if (resigned == null || resigned >= standing.names.length) {
    return switch (winners.length) {
      0 => VyrdsStrings.noWinner,
      1 => VyrdsStrings.wins(winners.single),
      _ => VyrdsStrings.sharedWin(winners),
    };
  }
  final won = switch (winners.length) {
    0 => 'nobody won',
    1 => VyrdsStrings.wins(winners.single),
    _ => VyrdsStrings.sharedWin(winners),
  };
  return '${VyrdsStrings.resigned(standing.names[resigned])}, $won';
}

/// The outcome of an ended game for this user, or null when they held no
/// seat in it or nobody won.
String? vyrdsOutcomeFirstPerson(VyrdsStanding standing) {
  final seat = standing.seat;
  final winners = standing.outcome?.winners ?? const <int>[];
  if (seat == null || winners.isEmpty) return null;
  if (!winners.contains(seat)) return 'You lost';
  return winners.length == 1 ? 'You win!' : "It's a tie";
}

/// How many joined a waiting game and how many invited players have not
/// answered, in the words of a waiting Pipopipette game. A Vyrds game has no
/// open seat, so it counts the invited instead.
String vyrdsSeatsText(VyrdsSeatsInfo seats) {
  final invited = seats.waitingFor.length;
  final left = invited == 0 ? '' : ' · $invited invited';
  return '${seats.joined.length} joined$left';
}

/// The one line the history entry of [game] says, as a Pipopipette entry
/// does: the outcome for everyone once it is over.
String vyrdsShortStatus(VyrdsGame game) {
  if (game.cancelled) return 'Game cancelled';
  final standing = game.standing;
  if (standing != null && standing.ended) return vyrdsOutcomeText(standing);
  if (game.seats.youLeft) return gameLeftText;
  if (game.seats.phase == VyrdsSeatPhase.waiting) {
    return 'Waiting — ${vyrdsSeatsText(game.seats)}';
  }
  return vyrdsStatus(game);
}

/// The one line a chip says about [game].
String vyrdsStatus(VyrdsGame game) {
  if (game.cancelled) return 'Game cancelled';
  final standing = game.standing;
  if (standing != null && standing.ended) {
    return vyrdsOutcomeFirstPerson(standing) ?? vyrdsOutcomeText(standing);
  }
  if (game.seats.phase == VyrdsSeatPhase.waiting) {
    final joined = game.seats.joined.length;
    return '$joined/${joined + game.seats.waitingFor.length} waiting';
  }
  if (game.refereeWaiting) return vyrdsRefereeWaitingText;
  if (standing == null) return 'In play';
  if (standing.yourTurn) return 'Your turn';
  return "${standing.names[standing.toMove]}'s turn";
}

/// What [table] shows, or null while it holds no view or no ruleset, or
/// bytes the game widget's package cannot read. The names of its seats come
/// from [names], which must hold them already.
Future<VyrdsStanding?> readVyrdsStanding(
  VyrdsTableInfo table,
  UserNames names,
) async {
  if (table.view.isEmpty || table.ruleset.isEmpty) return null;
  final read = Completer<GameSnapshot?>();
  void done(GameSnapshot? snapshot) {
    if (!read.isCompleted) read.complete(snapshot);
  }

  final backend = ByteGameBackend(
    _HeldTable(table),
    nameOf: vyrdsSeatName(names),
    watching: !table.own,
    onUnreadable: (_) => done(null),
  );
  final views = backend.snapshots.listen(done, onDone: () => done(null));
  final snapshot = await read.future;
  unawaited(views.cancel());
  return snapshot == null ? null : VyrdsStanding.of(snapshot);
}

/// One table as a channel that carries it once, for [readVyrdsStanding].
class _HeldTable implements GameChannel {
  const _HeldTable(this._table);

  final VyrdsTableInfo _table;

  @override
  Future<Uint8List> get ruleset async => _table.ruleset;

  @override
  Stream<Uint8List> get views => Stream.value(_table.view);

  @override
  Future<Uint8List?> send(Uint8List move, int moveNumber) =>
      Future.error(StateError('a held table takes no move'));

  @override
  Future<Uint8List?> preview(Uint8List move) async => null;
}

/// The Vyrds games of one chat, read from the core while [on] and again on
/// every `GameChanged` of the chat.
class VyrdsGames extends ChangeNotifier {
  VyrdsGames(this.core, this.chatId, this.names) {
    _events = core.events.listen(_onEvent);
  }

  final CoreService core;
  final int chatId;

  /// The chat's names, for the players of its games.
  final UserNames names;

  late final StreamSubscription<CoreEvent> _events;

  /// The games that have ended, by game id: an ended game changes no more,
  /// so its table is read once.
  final Map<String, VyrdsGame> _ended = {};
  List<VyrdsGame> _games = const [];
  bool _on = false;
  bool _loaded = false;
  bool _disposed = false;
  int _reads = 0;

  /// Whether the chat shows Vyrds games: false while this user has Vyrds
  /// off, the server's referee does not play it, or the chat takes no Vyrds
  /// game. While false no game is read or held.
  bool get on => _on;

  set on(bool value) {
    if (value == _on) return;
    _on = value;
    if (value) {
      unawaited(_reload());
      return;
    }
    _reads++;
    _ended.clear();
    _games = const [];
    _loaded = false;
    notifyListeners();
  }

  /// Whether the games were read at least once since the chat shows them.
  bool get loaded => _loaded;

  /// The game [id] of the chat, or null when the chat holds none such.
  VyrdsGame? game(Uint8List id) {
    for (final game in _games) {
      if (sameGame(game.id, id)) return game;
    }
    return null;
  }

  /// The games still going, oldest first: each has a chip in the pinned bar.
  List<VyrdsGame> get going => [
    for (final game in _games)
      if (game.going) game,
  ];

  @override
  void dispose() {
    _disposed = true;
    unawaited(_events.cancel());
    super.dispose();
  }

  void _onEvent(CoreEvent event) {
    if (_on && event is CoreEvent_GameChanged && event.chatId == chatId) {
      unawaited(_reload());
    }
  }

  Future<void> _reload() async {
    final read = ++_reads;
    final List<VyrdsGame> games;
    try {
      final all = await core.vyrdsGames(chatId);
      await names.load({for (final seats in all) ...vyrdsPlayers(seats)});
      games = [for (final seats in all) await _read(seats)];
    } on Object {
      // Not readable now: the cards stay as they are.
      return;
    }
    if (_disposed || !_on || read != _reads) return;
    for (final game in games) {
      if (game.ended) _ended[gameHex(game.id)] = game;
    }
    _games = games;
    _loaded = true;
    notifyListeners();
  }

  Future<VyrdsGame> _read(VyrdsSeatsInfo seats) async {
    if (seats.phase != VyrdsSeatPhase.active) return VyrdsGame(seats: seats);
    final over = _ended[gameHex(seats.gameId)];
    if (over != null) return over;
    final table = await core.vyrdsTable(chatId, seats.gameId);
    final standing = table == null
        ? null
        : await readVyrdsStanding(table, names);
    final ended = standing?.ended ?? false;
    return VyrdsGame(
      seats: seats,
      standing: standing,
      refereeWaiting: !ended && vyrdsWaitsForReferee(seats, table),
    );
  }
}
