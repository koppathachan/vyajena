// la-pipopipette: the in-chat game card and board (change `la-pipopipette`).
//
// A game surfaces as one card anchored at its `GameStart` message. The card
// reads the board from the core with `gameState(chatId, gameId)` and refreshes
// on every `CoreEvent.gameChanged` for this game, so it updates live as moves
// stream in. The board is interactive only when it is this user's turn; a
// spectator or a player waiting their turn sees it read-only (la-pipopipette:
// Non-player members may spectate; A board widget is read-only off-turn).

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

/// The card shown in the chat for one game: it loads and watches the board.
class GameCard extends StatefulWidget {
  const GameCard({super.key, required this.core, required this.chatId, required this.gameId});

  /// The core, for reading state and sending moves.
  final CoreService core;

  /// The chat the game is in.
  final int chatId;

  /// The 16-byte game id.
  final Uint8List gameId;

  @override
  State<GameCard> createState() => _GameCardState();
}

class _GameCardState extends State<GameCard> {
  GameView? _view;
  bool _loaded = false;
  late final Stream<CoreEvent> _events = widget.core.events;
  late final _sub = _events.listen(_onEvent);

  /// Ticks the per-move countdown once a second while a clock is set
  /// (la-pipopipette: Optional per-move clock). Display only; the fold decides
  /// the real expiry by server accept times.
  Timer? _ticker;

  /// The deadline this device has already reported a timeout for, so it reports
  /// each expiry at most once.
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
    if (mounted) {
      setState(() {
        _view = view;
        _loaded = true;
      });
      _syncTicker(view);
    }
  }

  /// Runs the countdown ticker only while an active game has a clock set.
  void _syncTicker(GameView? view) {
    final clockRunning =
        view != null && view.active && !view.finished && view.turnDeadlineMs != null;
    if (clockRunning && _ticker == null) {
      _ticker = Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(_checkDeadline);
      });
    } else if (!clockRunning && _ticker != null) {
      _ticker!.cancel();
      _ticker = null;
    }
  }

  /// When the countdown has passed and this user is a player, report the
  /// expiry once; every client re-validates it against server accept times.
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

  /// Seconds left on the current move, floored at zero.
  int _secondsLeft(GameView view) {
    final deadline = view.turnDeadlineMs;
    if (deadline == null) return 0;
    final remaining = deadline - DateTime.now().millisecondsSinceEpoch;
    return remaining <= 0 ? 0 : (remaining / 1000).ceil();
  }

  Future<void> _move(GameEdgeView edge) async {
    await widget.core.playMove(widget.chatId, widget.gameId, edge.orientation, edge.row, edge.col);
  }

  Future<void> _join() async {
    await widget.core.joinGame(widget.chatId, widget.gameId);
  }

  Future<void> _begin() async {
    await widget.core.beginGame(widget.chatId, widget.gameId);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final view = _view;
    if (!_loaded) {
      return const SizedBox(
        key: Key('game-card-loading'),
        height: 48,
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
    final canMove = view.yourTurn && !view.finished;
    return Column(
      key: const Key('game-card'),
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            Icon(Icons.grid_4x4, size: 18, color: scheme.primary),
            const SizedBox(width: 6),
            Text('Dots and Boxes', style: text.labelLarge),
          ],
        ),
        const SizedBox(height: 6),
        GameBoard(view: view, onMove: canMove ? _move : null),
        const SizedBox(height: 8),
        _scores(context, view),
        const SizedBox(height: 4),
        _status(context, view),
      ],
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
                '${view.players[i].username}: '
                '${_scoreFor(view, view.players[i].username)}',
                style: text.bodySmall,
              ),
            ],
          ),
      ],
    );
  }

  int _scoreFor(GameView view, String username) {
    for (final score in view.scores) {
      if (score.user.username == username) return score.boxes;
    }
    return 0;
  }

  Widget _status(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    if (view.finished) {
      return Text(
        key: const Key('game-result'),
        _outcomeText(view),
        style: text.bodyMedium?.copyWith(fontWeight: FontWeight.bold),
      );
    }
    if (view.waiting) return _waiting(context, view);
    final turn = view.playerOnTurn?.username ?? '—';
    final label = view.yourTurn ? 'Your turn' : "$turn's turn";
    return Row(
      children: [
        Text(key: const Key('game-turn'), label, style: text.bodySmall),
        if (view.moveTimeoutMs != null) ...[
          const SizedBox(width: 8),
          Text(
            key: const Key('game-countdown'),
            '${_secondsLeft(view)}s',
            style: text.bodySmall?.copyWith(
              fontWeight: FontWeight.bold,
              color: Theme.of(context).colorScheme.primary,
            ),
          ),
        ],
        const Spacer(),
        if (view.youArePlayer)
          TextButton(
            key: const Key('game-resign'),
            onPressed: () => widget.core.resignGame(widget.chatId, widget.gameId),
            child: const Text('Resign'),
          ),
      ],
    );
  }

  /// The pre-game state: how many have joined, a Join affordance (invitee or
  /// open seat), and the starter's "Start now" control once two have joined
  /// (la-pipopipette: Joining and activation).
  Widget _waiting(BuildContext context, GameView view) {
    final text = Theme.of(context).textTheme;
    final seats = view.openSeats == 0
        ? ''
        : ' · ${view.openSeats} open seat${view.openSeats == 1 ? '' : 's'}';
    return Column(
      key: const Key('game-waiting'),
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          'Waiting for players — ${view.joined} joined$seats',
          style: text.bodySmall,
        ),
        Row(
          children: [
            if (view.youCanJoin)
              TextButton(
                key: const Key('game-join'),
                onPressed: _join,
                child: const Text('Join game'),
              ),
            if (view.youCanBegin)
              TextButton(
                key: const Key('game-begin'),
                onPressed: _begin,
                child: const Text('Start now'),
              ),
            const Spacer(),
            if (view.youArePlayer)
              TextButton(
                key: const Key('game-resign'),
                onPressed: () => widget.core.resignGame(widget.chatId, widget.gameId),
                child: Text(view.youCanBegin ? 'Cancel' : 'Leave'),
              ),
          ],
        ),
      ],
    );
  }

  String _outcomeText(GameView view) {
    final outcome = view.outcome;
    return switch (outcome) {
      GameOutcomeView_Winner(:final user) => '${user.username} wins',
      GameOutcomeView_Tie(:final users) => 'Tie: ${users.map((u) => u.username).join(', ')}',
      GameOutcomeView_NoContest() => 'Game cancelled',
      null => 'Game over',
    };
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
/// turn): each undrawn edge is a tappable target. Read-only otherwise.
class GameBoard extends StatelessWidget {
  const GameBoard({super.key, required this.view, this.onMove});

  /// The board to draw.
  final GameView view;

  /// Called with the edge the user taps, or null for a read-only board.
  final void Function(GameEdgeView edge)? onMove;

  /// The drawn size of one box edge at natural scale.
  static const double _cell = 34;

  /// The board viewport's largest side. The board is drawn at its natural size
  /// and fitted into a viewport of at most this, so the widget has definite
  /// intrinsic dimensions — the chat bubble measures its body's intrinsic width,
  /// which a `LayoutBuilder` or a bare `InteractiveViewer` could not give. A
  /// board that overflows the viewport pans and zooms (la-pipopipette: the board
  /// widget pans and zooms; fit-to-view by default).
  static const double _viewportMax = 280;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    const cell = _cell;
    final width = view.boxCols * cell;
    final height = view.boxRows * cell;
    final ownerAt = <String, int>{};
    for (final box in view.boxes) {
      ownerAt['${box.row},${box.col}'] = _playerIndex(view, box.owner.username);
    }
    final drawn = <String>{
      for (final e in view.drawn) _edgeKey(e.orientation, e.row, e.col),
    };
    // Fit the whole board into the viewport by default; zoom in to reach
    // individual edges on a large grid.
    final fit = math.min(1.0, math.min(_viewportMax / width, _viewportMax / height));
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
              drawn: drawn,
              ownerAt: ownerAt,
              lineColor: scheme.outline,
              drawnColor: scheme.primary,
              dotColor: scheme.onSurfaceVariant,
            ),
          ),
          if (onMove != null) ..._targets(cell, drawn),
        ],
      ),
    );
    return SizedBox(
      key: const Key('game-board'),
      width: width * fit,
      height: height * fit,
      child: InteractiveViewer(
        minScale: 1,
        maxScale: 4,
        clipBehavior: Clip.hardEdge,
        child: FittedBox(fit: BoxFit.contain, child: board),
      ),
    );
  }

  List<Widget> _targets(double cell, Set<String> drawn) {
    final hit = cell * 0.5;
    final widgets = <Widget>[];
    // Horizontal edges: rows 0..=R, cols 0..C-1.
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c < view.boxCols; c++) {
        if (drawn.contains(_edgeKey(GameOrientation.horizontal, r, c))) continue;
        widgets.add(Positioned(
          left: c * cell,
          top: r * cell - hit / 2,
          width: cell,
          height: hit,
          child: _EdgeTarget(
            key: Key('edge-H-$r-$c'),
            onTap: () => onMove!(GameEdgeView(orientation: GameOrientation.horizontal, row: r, col: c)),
          ),
        ));
      }
    }
    // Vertical edges: rows 0..R-1, cols 0..=C.
    for (var r = 0; r < view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        if (drawn.contains(_edgeKey(GameOrientation.vertical, r, c))) continue;
        widgets.add(Positioned(
          left: c * cell - hit / 2,
          top: r * cell,
          width: hit,
          height: cell,
          child: _EdgeTarget(
            key: Key('edge-V-$r-$c'),
            onTap: () => onMove!(GameEdgeView(orientation: GameOrientation.vertical, row: r, col: c)),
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
  const _EdgeTarget({super.key, required this.onTap});
  final VoidCallback onTap;
  @override
  Widget build(BuildContext context) => GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: const SizedBox.expand(),
      );
}

class _BoardPainter extends CustomPainter {
  _BoardPainter({
    required this.context,
    required this.view,
    required this.cell,
    required this.drawn,
    required this.ownerAt,
    required this.lineColor,
    required this.drawnColor,
    required this.dotColor,
  });

  final BuildContext context;
  final GameView view;
  final double cell;
  final Set<String> drawn;
  final Map<String, int> ownerAt;
  final Color lineColor;
  final Color drawnColor;
  final Color dotColor;

  @override
  void paint(Canvas canvas, Size size) {
    // Box fills with the owner's colour.
    for (final entry in ownerAt.entries) {
      final parts = entry.key.split(',');
      final r = int.parse(parts[0]);
      final c = int.parse(parts[1]);
      final paint = Paint()..color = playerColor(context, entry.value).withValues(alpha: 0.25);
      canvas.drawRect(
        Rect.fromLTWH(c * cell + 2, r * cell + 2, cell - 4, cell - 4),
        paint,
      );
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
    // Dots.
    final dot = Paint()..color = dotColor;
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        canvas.drawCircle(Offset(c * cell, r * cell), 2.5, dot);
      }
    }
  }

  void _line(Canvas canvas, Offset a, Offset b, bool isDrawn) {
    final paint = Paint()
      ..strokeWidth = isDrawn ? 3.5 : 1.0
      ..color = isDrawn ? drawnColor : lineColor.withValues(alpha: 0.25)
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(a, b, paint);
  }

  @override
  bool shouldRepaint(_BoardPainter old) =>
      old.drawn != drawn || old.ownerAt != ownerAt || old.cell != cell;
}
