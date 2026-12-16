// la-pipopipette: the in-chat game surfaces and board (change `la-pipopipette`).
//
// A conversation shows its active games as a slim pinned bar of chips at the top
// (GamePinnedBar); tapping a chip opens the full-screen board (GameBoardScreen),
// where a player makes moves. A game leaves the bar when it finishes and drops a
// single summary card into the history at its GameStart anchor (GameCard). Every
// surface reads the board from the core with `gameState(chatId, gameId)` and
// refreshes on each `CoreEvent.gameChanged` for its game, so they update live as
// moves stream in with no per-move reposting. The board is interactive only on
// this user's turn; a spectator or a player waiting their turn sees it read-only
// (la-pipopipette: Non-player members may spectate; A board widget is read-only
// off-turn).

import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// Whether two game ids are the same game.
bool sameGame(Uint8List a, Uint8List b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// A short hex of a game id, for widget keys.
String gameHex(Uint8List id) =>
    id.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

/// Opens the full-screen board for a game (la-pipopipette: tapping a pinned chip
/// opens the full-screen board).
void openGameBoard(BuildContext context, CoreService core, int chatId, Uint8List gameId) {
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => GameBoardScreen(core: core, chatId: chatId, gameId: gameId),
    ),
  );
}

/// Watches one game: loads its board, reloads on every `gameChanged` for it, runs
/// the per-move countdown ticker, and reports an expiry at most once per deadline.
/// Rebuilds [builder] with the latest view (null until loaded, and `loaded` false
/// until the first load completes).
class GameWatcher extends StatefulWidget {
  const GameWatcher({
    super.key,
    required this.core,
    required this.chatId,
    required this.gameId,
    required this.builder,
  });

  final CoreService core;
  final int chatId;
  final Uint8List gameId;
  final Widget Function(BuildContext context, GameView? view, bool loaded) builder;

  @override
  State<GameWatcher> createState() => _GameWatcherState();
}

class _GameWatcherState extends State<GameWatcher> {
  GameView? _view;
  bool _loaded = false;
  late final StreamSubscription<CoreEvent> _sub = widget.core.events.listen(_onEvent);

  /// Ticks the per-move countdown once a second while a clock is set
  /// (la-pipopipette: Optional per-move clock). Display only; the fold decides
  /// the real expiry by server accept times.
  Timer? _ticker;

  /// The deadline this device has already reported a timeout for.
  int? _reportedDeadline;

  @override
  void initState() {
    super.initState();
    _sub;
    _reload();
  }

  @override
  void dispose() {
    _ticker?.cancel();
    _sub.cancel();
    super.dispose();
  }

  void _onEvent(CoreEvent event) {
    if (event is CoreEvent_GameChanged &&
        event.chatId == widget.chatId &&
        sameGame(event.gameId, widget.gameId)) {
      _reload();
    }
  }

  Future<void> _reload() async {
    final view = await widget.core.gameState(widget.chatId, widget.gameId);
    if (!mounted) return;
    setState(() {
      _view = view;
      _loaded = true;
    });
    _syncTicker(view);
  }

  void _syncTicker(GameView? view) {
    final running = view != null && view.active && !view.finished && view.turnDeadlineMs != null;
    if (running && _ticker == null) {
      _ticker = Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(_checkDeadline);
      });
    } else if (!running && _ticker != null) {
      _ticker!.cancel();
      _ticker = null;
    }
  }

  void _checkDeadline() {
    final view = _view;
    final deadline = view?.turnDeadlineMs;
    if (view == null || deadline == null || !view.active || view.finished) return;
    if (!view.youArePlayer) return;
    final now = DateTime.now().millisecondsSinceEpoch;
    if (now >= deadline && _reportedDeadline != deadline) {
      _reportedDeadline = deadline;
      unawaited(widget.core.claimTimeout(widget.chatId, widget.gameId));
    }
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _view, _loaded);
}

/// Seconds left on the current move, floored at zero.
int gameSecondsLeft(GameView view) {
  final deadline = view.turnDeadlineMs;
  if (deadline == null) return 0;
  final remaining = deadline - DateTime.now().millisecondsSinceEpoch;
  return remaining <= 0 ? 0 : (remaining / 1000).ceil();
}

int _scoreFor(GameView view, String username) {
  for (final score in view.scores) {
    if (score.user.username == username) return score.boxes;
  }
  return 0;
}

String gameOutcomeText(GameView view) {
  final outcome = view.outcome;
  return switch (outcome) {
    GameOutcomeView_Winner(:final user) => '${user.username} wins',
    GameOutcomeView_Tie(:final users) => 'Tie: ${users.map((u) => u.username).join(', ')}',
    GameOutcomeView_NoContest() => 'Game cancelled',
    null => 'Game over',
  };
}

/// The finished game's first-person result for the local player [me], or `null`
/// for a spectator or a game cancelled before a move (app-ui: A finished game
/// shows a first-person result).
String? gameOutcomeFirstPerson(GameView view, String? me) {
  if (me == null || !view.youArePlayer) return null;
  return switch (view.outcome) {
    GameOutcomeView_Winner(:final user) => user.username == me ? 'You win!' : 'You lost',
    GameOutcomeView_Tie(:final users) =>
      users.any((u) => u.username == me) ? "It's a tie" : 'You lost',
    GameOutcomeView_NoContest() => null,
    null => null,
  };
}

/// The local player's score line, "You 5 – 3" (their boxes against the top
/// opposing boxes), or `null` for a spectator.
String? gameScoreLine(GameView view, String? me) {
  if (me == null || !view.youArePlayer || view.scores.isEmpty) return null;
  final mine = _scoreFor(view, me);
  final others = view.scores.where((s) => s.user.username != me).map((s) => s.boxes);
  final top = others.isEmpty ? 0 : others.reduce(math.max);
  return 'You $mine – $top';
}

/// The prominent first-person result banner shown to a player at game end, or an
/// empty widget for a spectator (who sees the impersonal outcome instead).
Widget gameResultBanner(BuildContext context, GameView view, String? me) {
  final result = gameOutcomeFirstPerson(view, me);
  if (result == null) return const SizedBox.shrink();
  final text = Theme.of(context).textTheme;
  final scheme = Theme.of(context).colorScheme;
  final won = view.outcome is GameOutcomeView_Winner &&
      (view.outcome as GameOutcomeView_Winner).user.username == me;
  final score = gameScoreLine(view, me);
  return Column(
    key: const Key('game-you-result'),
    crossAxisAlignment: CrossAxisAlignment.start,
    mainAxisSize: MainAxisSize.min,
    children: [
      Text(
        result,
        style: text.titleLarge?.copyWith(
          fontWeight: FontWeight.bold,
          color: won ? scheme.primary : scheme.onSurface,
        ),
      ),
      if (score != null)
        Text(score, key: const Key('game-you-score'), style: text.titleMedium),
    ],
  );
}

/// A one-line label for a game in the pinned bar or a history card.
String gameShortStatus(GameView view) {
  if (view.finished) return gameOutcomeText(view);
  if (view.waiting) {
    final seats = view.openSeats == 0
        ? ''
        : ' · ${view.openSeats} open seat${view.openSeats == 1 ? '' : 's'}';
    return 'Waiting — ${view.joined} joined$seats';
  }
  if (view.yourTurn) return 'Your turn';
  final turn = view.playerOnTurn?.username ?? '—';
  return "$turn's turn";
}

/// A compact label for a pinned-bar chip: while waiting, filled/total seats as
/// `joined/seats` (e.g. "3/4"); otherwise the turn. Short so several chips fit.
String gameChipStatus(GameView view) {
  if (view.finished) return gameOutcomeText(view);
  if (view.waiting) return '${view.joined}/${view.joined + view.openSeats} waiting';
  if (view.yourTurn) return 'Your turn';
  return "${view.playerOnTurn?.username ?? '—'}'s turn";
}

/// la-pipopipette: the slim pinned bar of active games at the top of a
/// conversation. One chip per game that is still going (waiting or active);
/// tapping a chip opens the full-screen board. A finished game leaves the bar.
/// The bar updates in place as games start, advance and finish — no reposting.
class GamePinnedBar extends StatefulWidget {
  const GamePinnedBar({super.key, required this.core, required this.chatId});

  final CoreService core;
  final int chatId;

  @override
  State<GamePinnedBar> createState() => _GamePinnedBarState();
}

class _GamePinnedBarState extends State<GamePinnedBar> {
  final Map<String, GameView> _views = {};

  /// Games that finished while this bar was mounted: their result chip stays on
  /// the live bar until the user opens it, so a finish is never silent on the
  /// live surface (app-ui: A finished game shows a first-person result). A game
  /// already finished when the bar first loaded is left to the history card.
  final Set<String> _justFinished = {};
  List<Uint8List> _ids = const [];
  late final StreamSubscription<CoreEvent> _sub = widget.core.events.listen(_onEvent);

  @override
  void initState() {
    super.initState();
    _sub;
    _reload();
  }

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }

  void _onEvent(CoreEvent event) {
    final inChat = switch (event) {
      CoreEvent_GameChanged(:final chatId) => chatId == widget.chatId,
      CoreEvent_Message(:final message) =>
        message.chatId == widget.chatId && message.body is ChatBody_Game,
      _ => false,
    };
    if (inChat) _reload();
  }

  Future<void> _reload() async {
    final ids = await widget.core.gamesInChat(widget.chatId);
    final views = <String, GameView>{};
    for (final id in ids) {
      final view = await widget.core.gameState(widget.chatId, id);
      if (view != null) views[gameHex(id)] = view;
    }
    if (!mounted) return;
    setState(() {
      // A game that was live in this bar and has now finished stays as a result
      // chip until the user opens it; one already finished at first load is not
      // added.
      for (final entry in views.entries) {
        final was = _views[entry.key];
        if (entry.value.finished && was != null && !was.finished) {
          _justFinished.add(entry.key);
        }
      }
      _justFinished.removeWhere((hex) => !views.containsKey(hex));
      _ids = ids;
      _views
        ..clear()
        ..addAll(views);
    });
  }

  @override
  Widget build(BuildContext context) {
    final me = widget.core.user.value?.username;
    final show = [
      for (final id in _ids)
        if (_views[gameHex(id)] case final view?)
          if (!view.finished || _justFinished.contains(gameHex(id))) (id, view),
    ];
    if (show.isEmpty) return const SizedBox.shrink();
    return Container(
      key: const Key('game-pinned-bar'),
      width: double.infinity,
      // Transparent so the chips float over the conversation background.
      color: Colors.transparent,
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: [
            for (final (id, view) in show) ...[
              _GameChip(
                core: widget.core,
                chatId: widget.chatId,
                gameId: id,
                view: view,
                me: me,
                onDismiss: view.finished
                    ? () => setState(() => _justFinished.remove(gameHex(id)))
                    : null,
              ),
              const SizedBox(width: 6),
            ],
          ],
        ),
      ),
    );
  }
}

/// One game's chip in the pinned bar.
class _GameChip extends StatelessWidget {
  const _GameChip({
    required this.core,
    required this.chatId,
    required this.gameId,
    required this.view,
    this.me,
    this.onDismiss,
  });

  final CoreService core;
  final int chatId;
  final Uint8List gameId;
  final GameView view;

  /// The local user's username, so a finished chip can read "You win!".
  final String? me;

  /// Called after the chip opens its board, so a just-finished result chip can
  /// leave the live bar once the user has seen it. Null for a live game.
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final yourTurn = view.yourTurn && !view.finished;
    final clock = view.active && !view.finished && view.moveTimeoutMs != null
        ? ' · ${gameSecondsLeft(view)}s'
        : '';
    final text = Theme.of(context).textTheme;
    final label = view.finished
        ? (gameOutcomeFirstPerson(view, me) ?? gameChipStatus(view))
        : '${gameChipStatus(view)}$clock';
    return ActionChip(
      key: Key('game-chip-${gameHex(gameId)}'),
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      labelPadding: const EdgeInsets.symmetric(horizontal: 2),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      avatar: Icon(
        view.finished ? Icons.emoji_events : Icons.grid_4x4,
        size: 15,
        color: yourTurn ? scheme.onPrimary : scheme.primary,
      ),
      backgroundColor: yourTurn ? scheme.primary : null,
      labelStyle: text.labelMedium?.copyWith(color: yourTurn ? scheme.onPrimary : null),
      label: Text(label),
      onPressed: () {
        openGameBoard(context, core, chatId, gameId);
        onDismiss?.call();
      },
    );
  }
}

/// la-pipopipette: the full-screen board for one game. A player makes moves here;
/// a spectator or a player off-turn sees it read-only. Reached by tapping a chip
/// in the pinned bar or a history card.
class GameBoardScreen extends StatelessWidget {
  const GameBoardScreen({
    super.key,
    required this.core,
    required this.chatId,
    required this.gameId,
  });

  final CoreService core;
  final int chatId;
  final Uint8List gameId;

  Future<void> _move(GameEdgeView edge) =>
      core.playMove(chatId, gameId, edge.orientation, edge.row, edge.col);

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      key: const Key('game-screen'),
      appBar: AppBar(title: const Text('Dots and Boxes')),
      body: GameWatcher(
        core: core,
        chatId: chatId,
        gameId: gameId,
        builder: (context, view, loaded) {
          if (!loaded) {
            return const Center(
              key: Key('game-screen-loading'),
              child: CircularProgressIndicator(),
            );
          }
          if (view == null) {
            return Center(
              child: Text(
                'This game is unavailable.',
                key: const Key('game-screen-missing'),
                style: TextStyle(
                  fontStyle: FontStyle.italic,
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
            );
          }
          final canMove = view.yourTurn && !view.finished;
          return SafeArea(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(
                    child: LayoutBuilder(
                      builder: (context, constraints) => Center(
                        child: GameBoard(
                          view: view,
                          onMove: canMove ? _move : null,
                          maxExtent: math.min(constraints.maxWidth, constraints.maxHeight),
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(height: 12),
                  _scores(context, view),
                  const SizedBox(height: 8),
                  _controls(context, view),
                ],
              ),
            ),
          );
        },
      ),
    );
  }

  Widget _scores(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    return Wrap(
      key: const Key('game-scores'),
      spacing: 12,
      runSpacing: 2,
      children: [
        for (var i = 0; i < view.players.length; i++)
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 10,
                height: 10,
                decoration: BoxDecoration(
                  color: playerColor(context, i),
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 4),
              Text(
                '${view.players[i].username}: ${_scoreFor(view, view.players[i].username)}',
                style: text.bodySmall,
              ),
            ],
          ),
      ],
    );
  }

  Widget _controls(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    if (view.finished) {
      final me = core.user.value?.username;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (gameOutcomeFirstPerson(view, me) != null) ...[
            gameResultBanner(context, view, me),
            const SizedBox(height: 4),
          ],
          Text(
            key: const Key('game-result'),
            gameOutcomeText(view),
            style: text.titleMedium?.copyWith(fontWeight: FontWeight.bold),
          ),
        ],
      );
    }
    if (view.waiting) {
      final seats = view.openSeats == 0
          ? ''
          : ' · ${view.openSeats} open seat${view.openSeats == 1 ? '' : 's'}';
      return Column(
        key: const Key('game-waiting'),
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text('Waiting for players — ${view.joined} joined$seats', style: text.bodyMedium),
          Row(
            children: [
              if (view.youCanJoin)
                FilledButton(
                  key: const Key('game-join'),
                  onPressed: () => core.joinGame(chatId, gameId),
                  child: const Text('Join game'),
                ),
              if (view.youCanBegin) ...[
                const SizedBox(width: 8),
                FilledButton.tonal(
                  key: const Key('game-begin'),
                  onPressed: () => core.beginGame(chatId, gameId),
                  child: const Text('Start now'),
                ),
              ],
              const Spacer(),
              // Before play begins only the starter can end the game (it
              // cancels it); an invitee has nothing to resign yet.
              if (view.starter != null && view.starter == core.user.value)
                TextButton(
                  key: const Key('game-resign'),
                  onPressed: () => core.resignGame(chatId, gameId),
                  child: const Text('Cancel'),
                ),
            ],
          ),
        ],
      );
    }
    final turn = view.playerOnTurn?.username ?? '—';
    final label = view.yourTurn ? 'Your turn' : "$turn's turn";
    return Row(
      children: [
        Text(key: const Key('game-turn'), label, style: text.titleMedium),
        if (view.moveTimeoutMs != null) ...[
          const SizedBox(width: 8),
          Text(
            key: const Key('game-countdown'),
            '${gameSecondsLeft(view)}s',
            style: text.titleMedium?.copyWith(
              fontWeight: FontWeight.bold,
              color: Theme.of(context).colorScheme.primary,
            ),
          ),
        ],
        const Spacer(),
        if (view.youArePlayer)
          TextButton(
            key: const Key('game-resign'),
            onPressed: () => core.resignGame(chatId, gameId),
            child: const Text('Resign'),
          ),
      ],
    );
  }
}

/// la-pipopipette: a game's entry in the chat history. At its `GameStart` it is
/// a slim line that opens the full-screen board (the pinned bar is the live
/// surface) and, once finished, names the outcome. The event that finished the
/// game re-posts it as the [result] card where the game ended — final board,
/// scores and winner — so the result shows at the bottom of the chat once.
class GameCard extends StatelessWidget {
  const GameCard({
    super.key,
    required this.core,
    required this.chatId,
    required this.gameId,
    this.result = false,
  });

  final CoreService core;
  final int chatId;
  final Uint8List gameId;

  /// This is the game's result card, not its start anchor.
  final bool result;

  @override
  Widget build(BuildContext context) {
    return GameWatcher(
      core: core,
      chatId: chatId,
      gameId: gameId,
      builder: (context, view, loaded) {
        final scheme = Theme.of(context).colorScheme;
        if (!loaded) {
          return const SizedBox(
            key: Key('game-card-loading'),
            height: 40,
            child: Center(child: CircularProgressIndicator()),
          );
        }
        if (view == null) {
          return Text(
            'This game is unavailable.',
            key: const Key('game-card-missing'),
            style: TextStyle(fontStyle: FontStyle.italic, color: scheme.onSurfaceVariant),
          );
        }
        if (view.finished && result) return _summary(context, view);
        return _liveLine(context, view);
      },
    );
  }

  /// A finished game's summary card: a small read-only board, scores and the
  /// outcome. Tapping it reopens the full-screen final board.
  Widget _summary(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    return InkWell(
      key: const Key('game-card'),
      onTap: () => openGameBoard(context, core, chatId, gameId),
      child: Column(
        key: const Key('game-summary'),
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Icon(Icons.grid_4x4, size: 18, color: Theme.of(context).colorScheme.primary),
              const SizedBox(width: 6),
              Text('Dots and Boxes', style: text.labelLarge),
            ],
          ),
          if (gameOutcomeFirstPerson(view, core.user.value?.username) != null) ...[
            const SizedBox(height: 6),
            gameResultBanner(context, view, core.user.value?.username),
          ],
          const SizedBox(height: 6),
          GameBoard(key: const Key('game-summary-board'), view: view, maxExtent: 180),
          const SizedBox(height: 8),
          _scores(context, view),
          const SizedBox(height: 4),
          Text(
            key: const Key('game-result'),
            gameOutcomeText(view),
            style: text.bodyMedium?.copyWith(fontWeight: FontWeight.bold),
          ),
        ],
      ),
    );
  }

  /// A live game's slim history line: title and status, tapping opens the board.
  Widget _liveLine(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    return InkWell(
      key: const Key('game-card'),
      onTap: () => openGameBoard(context, core, chatId, gameId),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(
          key: const Key('game-card-open'),
          children: [
            Icon(Icons.grid_4x4, size: 18, color: scheme.primary),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                'Dots and Boxes · ${gameShortStatus(view)}',
                style: text.bodyMedium,
              ),
            ),
            Icon(Icons.open_in_full, size: 16, color: scheme.onSurfaceVariant),
          ],
        ),
      ),
    );
  }

  Widget _scores(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    return Wrap(
      key: const Key('game-scores'),
      spacing: 12,
      runSpacing: 2,
      children: [
        for (var i = 0; i < view.players.length; i++)
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 10,
                height: 10,
                decoration: BoxDecoration(color: playerColor(context, i), shape: BoxShape.circle),
              ),
              const SizedBox(width: 4),
              Text(
                '${view.players[i].username}: ${_scoreFor(view, view.players[i].username)}',
                style: text.bodySmall,
              ),
            ],
          ),
      ],
    );
  }
}

/// A distinct colour per player index, cycling.
Color playerColor(BuildContext context, int index) {
  const palette = [
    Color(0xFFE5484D), // red
    Color(0xFF3E63DD), // blue
    Color(0xFF30A46C), // green
    Color(0xFFF76B15), // orange
    Color(0xFF8E4EC6), // purple
    Color(0xFF0091FF), // cyan
    Color(0xFFD6409F), // pink
    Color(0xFFF5D90A), // yellow
  ];
  return palette[index % palette.length];
}

/// The dots-and-boxes board. Interactive when [onMove] is set (this user's
/// turn): each undrawn edge is a tappable target. Read-only otherwise. The board
/// is drawn at its natural size and fitted into a viewport of at most [maxExtent]
/// on its longer side, so it has definite intrinsic dimensions; a board that
/// overflows the viewport pans and zooms (la-pipopipette: the board widget pans
/// and zooms; fit-to-view by default), so a large grid is never screen-capped.
class GameBoard extends StatelessWidget {
  const GameBoard({super.key, required this.view, this.onMove, this.maxExtent = 280});

  /// The board to draw.
  final GameView view;

  /// Called with the edge the user taps, or null for a read-only board.
  final void Function(GameEdgeView edge)? onMove;

  /// The board viewport's largest side.
  final double maxExtent;

  /// The drawn size of one box edge at natural scale.
  static const double _cell = 34;

  /// Margin around the grid so the outer edges and dots draw at full width
  /// instead of being clipped by the board's own bounds.
  static const double _pad = 6;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    const cell = _cell;
    const pad = _pad;
    final gridW = view.boxCols * cell;
    final gridH = view.boxRows * cell;
    final width = gridW + pad * 2;
    final height = gridH + pad * 2;
    final ownerAt = <String, int>{};
    for (final box in view.boxes) {
      ownerAt['${box.row},${box.col}'] = _playerIndex(view, box.owner.username);
    }
    final drawn = <String>{
      for (final e in view.drawn) _edgeKey(e.orientation, e.row, e.col),
    };
    // Scale the board to fill the viewport: a small grid grows so it is big and
    // easy to touch, and a grid too large to fit shrinks to the viewport and then
    // pans/zooms (la-pipopipette: fit-to-view by default).
    final fit = math.min(maxExtent / width, maxExtent / height);
    final overflow = width > maxExtent || height > maxExtent;
    final board = SizedBox(
      width: width,
      height: height,
      child: Stack(
        children: [
          CustomPaint(
            size: Size(width, height),
            painter: _BoardPainter(
              context: context,
              view: view,
              cell: cell,
              pad: pad,
              drawn: drawn,
              ownerAt: ownerAt,
              lineColor: scheme.outline,
              drawnColor: scheme.primary,
              dotColor: scheme.onSurfaceVariant,
            ),
          ),
          if (onMove != null) ..._targets(cell, pad, drawn, instant: !overflow),
        ],
      ),
    );
    final fitted = FittedBox(fit: BoxFit.contain, child: board);
    return SizedBox(
      key: const Key('game-board'),
      width: width * fit,
      height: height * fit,
      child: InteractiveViewer(
        minScale: 1,
        maxScale: 4,
        // Only a board too big for the viewport needs panning; enabling it on a
        // board that already fits lets a stray drag shift it for no reason.
        // Zoom stays on so a large board's edges can still be reached.
        panEnabled: overflow,
        clipBehavior: Clip.hardEdge,
        child: fitted,
      ),
    );
  }

  List<Widget> _targets(double cell, double pad, Set<String> drawn, {required bool instant}) {
    // A fat tap strip centred on each undrawn edge, most of a cell across, so a
    // finger lands on the intended edge (la-pipopipette: each undrawn edge is a
    // tappable target). Parallel edges one cell apart stay distinct.
    final hit = cell * 0.7;
    final widgets = <Widget>[];
    // Horizontal edges: rows 0..=R, cols 0..C-1.
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c < view.boxCols; c++) {
        if (drawn.contains(_edgeKey(GameOrientation.horizontal, r, c))) continue;
        widgets.add(Positioned(
          left: pad + c * cell,
          top: pad + r * cell - hit / 2,
          width: cell,
          height: hit,
          child: _EdgeTarget(
            key: Key('edge-H-$r-$c'),
            instant: instant,
            onTap: () =>
                onMove!(GameEdgeView(orientation: GameOrientation.horizontal, row: r, col: c)),
          ),
        ));
      }
    }
    // Vertical edges: rows 0..R-1, cols 0..=C.
    for (var r = 0; r < view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        if (drawn.contains(_edgeKey(GameOrientation.vertical, r, c))) continue;
        widgets.add(Positioned(
          left: pad + c * cell - hit / 2,
          top: pad + r * cell,
          width: hit,
          height: cell,
          child: _EdgeTarget(
            key: Key('edge-V-$r-$c'),
            instant: instant,
            onTap: () =>
                onMove!(GameEdgeView(orientation: GameOrientation.vertical, row: r, col: c)),
          ),
        ));
      }
    }
    return widgets;
  }
}

int _playerIndex(GameView view, String username) {
  for (var i = 0; i < view.players.length; i++) {
    if (view.players[i].username == username) return i;
  }
  return 0;
}

String _edgeKey(GameOrientation o, int row, int col) =>
    '${o == GameOrientation.horizontal ? 'H' : 'V'}-$row-$col';

class _EdgeTarget extends StatelessWidget {
  const _EdgeTarget({super.key, required this.onTap, this.instant = false});
  final VoidCallback onTap;

  /// When the board fits the viewport there is nothing to pan, so play on raw
  /// pointer-down — it skips the gesture arena and lands the move the instant a
  /// finger touches, instead of waiting for the viewer to rule out a pan. A board
  /// that overflows keeps [GestureDetector.onTap] so a pan-drag is not a move.
  final bool instant;

  @override
  Widget build(BuildContext context) {
    if (instant) {
      return Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: (_) => onTap(),
        child: const SizedBox.expand(),
      );
    }
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: const SizedBox.expand(),
    );
  }
}

class _BoardPainter extends CustomPainter {
  _BoardPainter({
    required this.context,
    required this.view,
    required this.cell,
    required this.pad,
    required this.drawn,
    required this.ownerAt,
    required this.lineColor,
    required this.drawnColor,
    required this.dotColor,
  });

  final BuildContext context;
  final GameView view;
  final double cell;
  final double pad;
  final Set<String> drawn;
  final Map<String, int> ownerAt;
  final Color lineColor;
  final Color drawnColor;
  final Color dotColor;

  @override
  void paint(Canvas canvas, Size size) {
    // Inset the whole grid by the margin so boundary edges and dots are not
    // clipped (they drew at half width on the outer border otherwise).
    canvas.translate(pad, pad);
    // Box fills with the owner's colour.
    for (final entry in ownerAt.entries) {
      final parts = entry.key.split(',');
      final r = int.parse(parts[0]);
      final c = int.parse(parts[1]);
      final paint = Paint()..color = playerColor(context, entry.value).withValues(alpha: 0.25);
      canvas.drawRect(Rect.fromLTWH(c * cell + 2, r * cell + 2, cell - 4, cell - 4), paint);
    }
    // Edges.
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c < view.boxCols; c++) {
        final isDrawn = drawn.contains(_edgeKey(GameOrientation.horizontal, r, c));
        _line(canvas, Offset(c * cell, r * cell), Offset((c + 1) * cell, r * cell), isDrawn);
      }
    }
    for (var r = 0; r < view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        final isDrawn = drawn.contains(_edgeKey(GameOrientation.vertical, r, c));
        _line(canvas, Offset(c * cell, r * cell), Offset(c * cell, (r + 1) * cell), isDrawn);
      }
    }
    // Dots (the box corners) — just markers, not tap targets, so kept small.
    final dot = Paint()..color = dotColor;
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        canvas.drawCircle(Offset(c * cell, r * cell), 2, dot);
      }
    }
  }

  void _line(Canvas canvas, Offset a, Offset b, bool isDrawn) {
    final paint = Paint()
      ..strokeWidth = isDrawn ? 3.5 : 1.4
      ..color = isDrawn ? drawnColor : lineColor.withValues(alpha: 0.4)
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(a, b, paint);
  }

  @override
  bool shouldRepaint(_BoardPainter old) =>
      old.drawn != drawn || old.ownerAt != ownerAt || old.cell != cell || old.pad != pad;
}
