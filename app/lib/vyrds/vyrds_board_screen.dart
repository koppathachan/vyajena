// vyrds-games: A Vyrds game shows like any game and opens its own board; The
// game waits for the referee (change `vyrds-games`). The full-screen board of
// one Vyrds game: the game screen of the `vyrds_ui` package, fed only through
// the core as bytes ([VyrdsChannel]). A player's device shows its own view,
// with the rack; a member who holds no seat, and a player's device that
// holds no view of its own yet, show the table read-only. While the device
// holds no view, or a move of it has no answer, the screen says "Waiting for
// the referee" and takes no second move. With Vyrds off it shows no board.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:vyrds_ui/vyrds_ui.dart';

import '../app/names.dart';
import '../chat/game_card.dart' show refereeMark, sameGame;
import '../core/core_service.dart';
import 'vyrds_channel.dart';
import 'vyrds_games.dart';
import 'vyrds_seats.dart';

/// Opens the full-screen board of the Vyrds game [gameId] of [chatId].
void openVyrdsBoard(
  BuildContext context,
  CoreService core,
  int chatId,
  Uint8List gameId,
  UserNames names,
) {
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => VyrdsBoardScreen(
        core: core,
        chatId: chatId,
        gameId: gameId,
        names: names,
      ),
    ),
  );
}

/// The full-screen board of one Vyrds game.
class VyrdsBoardScreen extends StatefulWidget {
  const VyrdsBoardScreen({
    super.key,
    required this.core,
    required this.chatId,
    required this.gameId,
    required this.names,
  });

  final CoreService core;
  final int chatId;
  final Uint8List gameId;

  /// The chat's names, for the seats of the game.
  final UserNames names;

  @override
  State<VyrdsBoardScreen> createState() => _VyrdsBoardScreenState();
}

class _VyrdsBoardScreenState extends State<VyrdsBoardScreen> {
  late final StreamSubscription<CoreEvent> _events;
  StreamSubscription<GameSnapshot>? _snapshots;
  VyrdsChannel? _channel;
  ByteGameBackend? _backend;
  VyrdsSeatsInfo? _seats;
  bool _loaded = false;
  bool _on = false;
  bool _refereeWaiting = false;
  bool _moveWaiting = false;
  bool _ended = false;
  int _reads = 0;

  @override
  void initState() {
    super.initState();
    _events = widget.core.events.listen(_onEvent);
    unawaited(_reload());
  }

  @override
  void dispose() {
    unawaited(_events.cancel());
    _unlink();
    super.dispose();
  }

  void _onEvent(CoreEvent event) {
    final ours = switch (event) {
      CoreEvent_GameChanged(:final chatId, :final gameId) =>
        chatId == widget.chatId && sameGame(gameId, widget.gameId),
      // Another device of this user may turn Vyrds off.
      CoreEvent_ProfileChanged() => true,
      _ => false,
    };
    if (ours) unawaited(_reload());
  }

  Future<void> _reload() async {
    final read = ++_reads;
    final core = widget.core;
    var on = true;
    VyrdsSeatsInfo? seats;
    VyrdsTableInfo? table;
    try {
      on =
          await core.gameOffered(GameName.vyrds) &&
          await core.plays(GameName.vyrds);
      if (on) {
        seats = await core.vyrdsGame(widget.chatId, widget.gameId);
        if (seats != null) {
          await widget.names.load(vyrdsPlayers(seats));
          if (seats.phase == VyrdsSeatPhase.active) {
            table = await core.vyrdsTable(widget.chatId, widget.gameId);
          }
        }
      }
    } on Object {
      // Not readable now: the screen stays as it is.
      if (_loaded) return;
      seats = null;
    }
    if (!mounted || read != _reads) return;
    final game = seats;
    final held = table;
    bool? own;
    var refereeWaiting = false;
    if (game != null && game.phase == VyrdsSeatPhase.active) {
      own = game.youArePlayer && (held?.own ?? false);
      refereeWaiting = vyrdsWaitsForReferee(game, held);
    }
    final view = own;
    setState(() {
      _loaded = true;
      _on = on;
      _seats = game;
      _moveWaiting = held?.moveWaiting ?? false;
      _refereeWaiting = refereeWaiting;
      if (view == null) {
        _unlink();
      } else {
        _link(own: view);
      }
    });
  }

  /// Feeds the game screen this device's own views, or with [own] false the
  /// table with no rack, read-only.
  void _link({required bool own}) {
    if (_channel?.own == own) return;
    _unlink();
    final channel = VyrdsChannel(
      widget.core,
      widget.chatId,
      widget.gameId,
      own: own,
    );
    final backend = ByteGameBackend(
      channel,
      nameOf: vyrdsSeatName(widget.names),
      watching: !own,
    );
    _channel = channel;
    _backend = backend;
    _snapshots = backend.snapshots.listen((snapshot) {
      final ended = snapshot.phase == GamePhase.ended;
      if (mounted && ended != _ended) setState(() => _ended = ended);
    });
  }

  void _unlink() {
    unawaited(_snapshots?.cancel());
    _channel?.close();
    _snapshots = null;
    _channel = null;
    _backend = null;
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    key: const Key('vyrds-screen'),
    appBar: AppBar(title: const Text('Vyrds')),
    body: _body(context),
  );

  Widget _body(BuildContext context) {
    if (!_loaded) {
      return const Center(
        key: Key('vyrds-screen-loading'),
        child: CircularProgressIndicator(),
      );
    }
    if (!_on) {
      return const _Note('Vyrds is off.', key: Key('vyrds-screen-off'));
    }
    final seats = _seats;
    if (seats == null) {
      return const _Note(
        'This game is unavailable.',
        key: Key('vyrds-screen-missing'),
      );
    }
    final backend = _backend;
    return switch (seats.phase) {
      VyrdsSeatPhase.cancelled => const _Note(
        'This game was cancelled.',
        key: Key('vyrds-screen-cancelled'),
      ),
      VyrdsSeatPhase.waiting => SafeArea(
        child: Padding(
          key: const Key('vyrds-screen-seats'),
          padding: const EdgeInsets.all(16),
          child: VyrdsSeats(
            core: widget.core,
            chatId: widget.chatId,
            seats: seats,
            names: widget.names,
          ),
        ),
      ),
      VyrdsSeatPhase.active => Column(
        children: [
          if (_refereeWaiting && !_ended) const _RefereeWaiting(),
          if (backend != null)
            Expanded(
              // A move that waits for the referee takes no second one.
              child: AbsorbPointer(
                absorbing: _moveWaiting,
                child: VyrdsGameScreen(backend: backend),
              ),
            ),
        ],
      ),
    };
  }
}

/// The line above the board while the game waits for the referee.
class _RefereeWaiting extends StatelessWidget {
  const _RefereeWaiting();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: scheme.surfaceContainerHighest,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        child: Row(
          children: [
            Icon(refereeMark, size: 18, color: scheme.onSurfaceVariant),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                vyrdsRefereeWaitingText,
                key: const Key('vyrds-referee-waiting'),
                style: Theme.of(context).textTheme.bodyMedium,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// What the screen says in place of a board.
class _Note extends StatelessWidget {
  const _Note(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Center(
    child: Text(
      text,
      style: TextStyle(
        fontStyle: FontStyle.italic,
        color: Theme.of(context).colorScheme.onSurfaceVariant,
      ),
    ),
  );
}
