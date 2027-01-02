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
// off-turn). A game started here is played in the chat's hidden game group and
// shown only here (hidden-game-groups: Games in a chat are played in its hidden
// game group); the referee shows only as "Referee" in the game's info sheet
// (service-accounts: Service accounts are never listed).

import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/names.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'game_board_geometry.dart';
import 'game_exit.dart';
import 'game_sign.dart';
import 'send_sound.dart';

/// What the pinned bar shows while own games wait for the chat's hidden game
/// group and its referee (hidden-game-groups: Games in a chat are played in
/// its hidden game group).
const gameSettingUpText = 'Setting up game…';

/// What the pinned bar shows once own games failed to set up in time; a tap
/// queues them again.
const gameSetupFailedText = "Couldn't set up the game. Tap to retry.";

/// The mark the referee carries wherever it shows: never a profile name or
/// avatar (service-accounts: Service accounts are never listed).
const refereeMark = Icons.gavel;

/// Whether [message] is a game's result as the referee sent it: the result
/// card of a Vyrds game. It is the referee's row, so it takes no reply, no
/// delete, no report and no block (vyrds-games: A Vyrds game shows like any
/// game and opens its own board).
bool isRefereeCard(ChatMessage message) => switch (message.body) {
  ChatBody_Game(:final result, :final game) =>
    result && game == GameName.vyrds && !message.ownUser,
  _ => false,
};

/// Whether two game ids are the same game.
bool sameGame(Uint8List a, Uint8List b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// A short hex of a game id, for widget keys.
String gameHex(Uint8List id) => id.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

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
  final won =
      view.outcome is GameOutcomeView_Winner &&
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
      if (score != null) Text(score, key: const Key('game-you-score'), style: text.titleMedium),
    ],
  );
}

/// The turn label while this user's own move is still sending (la-pipopipette:
/// One move in flight per game).
const kMoveSending = 'Sending…';

/// A one-line label for a game in the pinned bar or a history card.
String gameShortStatus(GameView view) {
  if (view.finished) return gameOutcomeText(view);
  if (view.youLeft) return gameLeftText;
  if (view.waiting) {
    final seats = view.openSeats == 0
        ? ''
        : ' · ${view.openSeats} open seat${view.openSeats == 1 ? '' : 's'}';
    return 'Waiting — ${view.joined} joined$seats';
  }
  if (view.moveSending) return kMoveSending;
  if (view.yourTurn) return 'Your turn';
  final turn = view.playerOnTurn?.username ?? '—';
  return "$turn's turn";
}

/// A compact label for a pinned-bar chip: while waiting, filled/total seats as
/// `joined/seats` (e.g. "3/4"); otherwise the turn. Short so several chips fit.
String gameChipStatus(GameView view) {
  if (view.finished) return gameOutcomeText(view);
  if (view.waiting) return '${view.joined}/${view.joined + view.openSeats} waiting';
  if (view.moveSending) return kMoveSending;
  if (view.yourTurn) return 'Your turn';
  return "${view.playerOnTurn?.username ?? '—'}'s turn";
}

/// la-pipopipette: the slim pinned bar of active games at the top of a
/// conversation. One chip per game that is still going (waiting or active);
/// tapping a chip opens the full-screen board. A finished game leaves the bar.
/// The bar updates in place as games start, advance and finish — no reposting.
class GamePinnedBar extends StatefulWidget {
  const GamePinnedBar({
    super.key,
    required this.core,
    required this.chatId,
    this.pipopipette = true,
    this.more = const [],
  });

  final CoreService core;
  final int chatId;

  /// Whether the chat's Pipopipette games show here: false while this user
  /// has that game off and the bar carries another game's chips alone
  /// (no-games: Each game has its own switch).
  final bool pipopipette;

  /// The chips of another game of the chat, after the bar's own (vyrds-games:
  /// A Vyrds game shows like any game and opens its own board).
  final List<Widget> more;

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
  GameSetupView _setup = GameSetupView.none;
  late final StreamSubscription<CoreEvent> _sub = widget.core.events.listen(_onEvent);

  @override
  void initState() {
    super.initState();
    _sub;
    _reload();
  }

  @override
  void didUpdateWidget(GamePinnedBar old) {
    super.didUpdateWidget(old);
    if (old.pipopipette != widget.pipopipette) _reload();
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
      CoreEvent_ChatsChanged() => true,
      // A game that failed to set up fails as a send.
      CoreEvent_SendStatus() => true,
      _ => false,
    };
    if (inChat) _reload();
  }

  Future<void> _reload() async {
    final ids = widget.pipopipette
        ? await widget.core.gamesInChat(widget.chatId)
        : const <Uint8List>[];
    final views = <String, GameView>{};
    for (final id in ids) {
      final view = await widget.core.gameState(widget.chatId, id);
      if (view != null) views[gameHex(id)] = view;
    }
    final setup = await widget.core.gameSetup(widget.chatId);
    if (!mounted) return;
    setState(() {
      _setup = setup;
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

  /// Drops the own games that wait for their setup or failed it
  /// (hidden-game-groups: Games in a chat are played in its hidden game group).
  Future<void> _dropSetup() async {
    await widget.core.dismissGameSetup(widget.chatId);
    await _reload();
  }

  Future<void> _retrySetup() async {
    await widget.core.retryGameSetup(widget.chatId);
    await _reload();
  }

  /// The own game that waits for its setup or failed it.
  Widget _setupEntry({required bool hang}) {
    final failed = _setup == GameSetupView.failed;
    final key = Key(failed ? 'game-setup-failed' : 'game-setting-up');
    final icon = failed ? Icons.error_outline : Icons.hourglass_top;
    final text = failed ? gameSetupFailedText : gameSettingUpText;
    if (hang) {
      return HangingSign(
        key: key,
        icon: icon,
        label: text,
        onPressed: failed ? _retrySetup : null,
        onRemoved: _dropSetup,
        removeTooltip: failed ? 'Delete' : 'Cancel game',
      );
    }
    if (failed) {
      return InputChip(
        key: key,
        visualDensity: VisualDensity.compact,
        materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
        avatar: Icon(icon, size: 15),
        label: Text(text),
        onPressed: _retrySetup,
        onDeleted: _dropSetup,
      );
    }
    return Chip(
      key: key,
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      avatar: Icon(icon, size: 15),
      label: Text(text),
      deleteButtonTooltipMessage: 'Cancel game',
      onDeleted: _dropSetup,
    );
  }

  @override
  Widget build(BuildContext context) {
    final me = widget.core.user.value?.username;
    final hang = context.look.games == GamesLook.hangingSign;
    final show = [
      for (final id in _ids)
        if (_views[gameHex(id)] case final view?)
          if (!view.cleared &&
              (!view.finished || _justFinished.contains(gameHex(id))))
            (id, view),
    ];
    if (show.isEmpty && _setup == GameSetupView.none && widget.more.isEmpty) {
      return const SizedBox.shrink();
    }
    return Container(
      key: const Key('game-pinned-bar'),
      width: double.infinity,
      // Transparent so the chips float over the conversation background.
      color: Colors.transparent,
      padding: hang
          ? const EdgeInsets.only(bottom: 6)
          : const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      // Signs hang in the middle, where the chain does.
      alignment: hang ? Alignment.topCenter : null,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: hang ? const EdgeInsets.symmetric(horizontal: 12) : null,
        clipBehavior: hang ? Clip.none : Clip.hardEdge,
        child: Row(
          children: [
            if (_setup != GameSetupView.none) ...[
              _setupEntry(hang: hang),
              const SizedBox(width: 6),
            ],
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
            for (final chip in widget.more) ...[chip, const SizedBox(width: 6)],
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
    final clock = view.active && !view.finished && view.moveTimeoutMs != null
        ? ' · ${gameSecondsLeft(view)}s'
        : '';
    final label = view.finished
        ? (gameOutcomeFirstPerson(view, me) ?? gameChipStatus(view))
        : '${gameChipStatus(view)}$clock';
    return GameEntry(
      keyed: Key('game-chip-${gameHex(gameId)}'),
      icon: view.finished ? Icons.emoji_events : Icons.grid_4x4,
      label: label,
      lit: view.yourTurn && !view.finished,
      onPressed: () {
        openGameBoard(context, core, chatId, gameId);
        onDismiss?.call();
      },
    );
  }
}

/// The game's info sheet: its players by name, then the referee as "Referee"
/// with [refereeMark], last.
Future<void> showGameInfo(
  BuildContext context,
  CoreService core,
  int chatId,
  Uint8List gameId,
) async {
  final view = await core.gameState(chatId, gameId);
  final referee = await core.gameReferee(chatId);
  final names = UserNames(core);
  final players = view?.players ?? const <UserRef>[];
  await names.load(players);
  if (!context.mounted) return;
  await showModalBottomSheet<void>(
    context: context,
    builder: (sheet) => SafeArea(
      child: ListView(
        key: const Key('game-info-sheet'),
        shrinkWrap: true,
        children: [
          const ListTile(title: Text('Players')),
          for (final player in players)
            ListTile(
              key: ValueKey('game-info-player-${player.username}'),
              leading: const Icon(Icons.person_outline),
              title: Text(names.of(player), style: asTyped(sheet)),
            ),
          if (referee != null)
            const ListTile(
              key: Key('game-info-referee'),
              leading: Icon(refereeMark),
              title: Text('Referee'),
            ),
        ],
      ),
    ),
  );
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

  /// Plays [edge] with the send blip (arcade-sounds: Game moves reuse the
  /// message sounds).
  Future<void> _move(BuildContext context, GameEdgeView edge) {
    SendSoundScope.maybeOf(context)?.call();
    return core.playMove(chatId, gameId, edge.orientation, edge.row, edge.col);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      key: const Key('game-screen'),
      appBar: pageBar(
        title: const Text('La Pipopipette'),
        actions: [
          IconButton(
            key: const Key('game-info'),
            tooltip: 'Game info',
            icon: const Icon(Icons.info_outline),
            onPressed: () => showGameInfo(context, core, chatId, gameId),
          ),
          GameWatcher(
            core: core,
            chatId: chatId,
            gameId: gameId,
            builder: (context, view, loaded) {
              // A waiting game shows its way out below the board.
              final label = view == null || view.waiting
                  ? null
                  : gameExitLabel(view.exit);
              if (view == null || label == null) return const SizedBox.shrink();
              return PopupMenuButton<String>(
                key: const Key('game-menu'),
                tooltip: 'Game options',
                // app-ui: Resign sits in the game menu, away from the board.
                onSelected: (_) =>
                    takeGameExit(context, core, chatId, gameId, view.exit),
                itemBuilder: (context) => [
                  PopupMenuItem(
                    key: const Key('game-exit'),
                    value: 'exit',
                    child: Text(label),
                  ),
                ],
              );
            },
          ),
        ],
      ),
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
          final canMove = view.yourTurn && !view.moveSending && !view.finished;
          return SafeArea(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(
                    child: LayoutBuilder(
                      builder: (context, constraints) => GameBoard(
                        view: view,
                        onMove: canMove ? (edge) => _move(context, edge) : null,
                        area: constraints.biggest,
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
                decoration: BoxDecoration(color: playerColor(context, i), shape: BoxShape.circle),
              ),
              const SizedBox(width: 4),
              Text(
                '${view.players[i].username}: ${_scoreFor(view, view.players[i].username)}',
                style: asTyped(context, text.bodySmall),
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
            style: asTyped(
              context,
              text.titleMedium?.copyWith(fontWeight: FontWeight.bold),
            ),
          ),
        ],
      );
    }
    if (view.youLeft) {
      return Text(
        gameLeftText,
        key: const Key('game-left'),
        style: text.titleMedium,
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
              if (gameExitLabel(view.exit) case final label?)
                TextButton(
                  key: const Key('game-exit'),
                  onPressed: () =>
                      takeGameExit(context, core, chatId, gameId, view.exit),
                  child: Text(label),
                ),
            ],
          ),
        ],
      );
    }
    final turn = view.playerOnTurn?.username ?? '—';
    final label = view.moveSending
        ? kMoveSending
        : view.yourTurn
        ? 'Your turn'
        : "$turn's turn";
    return Row(
      children: [
        Text(
          key: const Key('game-turn'),
          label,
          style: asTyped(context, text.titleMedium),
        ),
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
              Text('La Pipopipette', style: text.labelLarge),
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
            style: asTyped(
              context,
              text.bodyMedium?.copyWith(fontWeight: FontWeight.bold),
            ),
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
                'La Pipopipette · ${gameShortStatus(view)}',
                style: asTyped(context, text.bodyMedium),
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
                style: asTyped(context, text.bodySmall),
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
/// turn): a tap plays the undrawn line nearest it ([pickEdge]). Read-only
/// otherwise. With an [area] (the full-screen board) the grid fills the area's
/// limiting side with square cells and the whole area pans and zooms; without
/// one (a history card) it fits a square of [maxExtent]
/// (pipopipette-board-fit: the board fills the screen; zoom reaches the whole
/// board area).
class GameBoard extends StatefulWidget {
  const GameBoard({super.key, required this.view, this.onMove, this.maxExtent = 280, this.area});

  /// The board to draw.
  final GameView view;

  /// Called with the edge the user taps, or null for a read-only board.
  final void Function(GameEdgeView edge)? onMove;

  /// The board's largest side when no [area] is given.
  final double maxExtent;

  /// The space to fill, or null to fit a [maxExtent] square.
  final Size? area;

  @override
  State<GameBoard> createState() => _GameBoardState();
}

/// How many times the last drawn line blinks when it changes (app-ui: Last
/// move blinks in the mover's colour), and how long one blink takes.
const kLastMoveBlinks = 3;
const kLastMoveBlink = Duration(milliseconds: 500);

class _GameBoardState extends State<GameBoard> with SingleTickerProviderStateMixin {
  final _zoom = TransformationController();
  late final AnimationController _blink;

  @override
  void initState() {
    super.initState();
    _blink = AnimationController(vsync: this, duration: kLastMoveBlink, value: 1);
    _startBlink();
  }

  @override
  void didUpdateWidget(GameBoard old) {
    super.didUpdateWidget(old);
    if (_lastKey(old.view) != _lastKey(widget.view)) _startBlink();
  }

  static String? _lastKey(GameView view) {
    final last = view.lastMove;
    if (last == null) return null;
    return '${_edgeKey(last.edge.orientation, last.edge.row, last.edge.col)}/'
        '${last.mover.username}';
  }

  /// Blinks the last line [kLastMoveBlinks] times, then leaves it lit.
  void _startBlink() {
    if (widget.view.lastMove == null) return;
    unawaited(() async {
      try {
        for (var i = 0; i < kLastMoveBlinks; i++) {
          await _blink.reverse(from: 1).orCancel;
          await _blink.forward().orCancel;
        }
      } on TickerCanceled {
        // Disposed, or a newer move restarted it.
      }
    }());
  }

  @override
  void dispose() {
    _blink.dispose();
    _zoom.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final view = widget.view;
    final scheme = Theme.of(context).colorScheme;
    final cols = view.boxCols;
    final rows = view.boxRows;
    final cell = boardCell(widget.area ?? Size.square(widget.maxExtent), cols, rows);
    final width = cols * cell + boardPad * 2;
    final height = rows * cell + boardPad * 2;
    final area = widget.area ?? Size(width, height);
    final ownerAt = <String, int>{};
    for (final box in view.boxes) {
      ownerAt['${box.row},${box.col}'] = _playerIndex(view, box.owner.username);
    }
    final drawn = <String>{for (final e in view.drawn) _edgeKey(e.orientation, e.row, e.col)};
    final last = view.lastMove;
    Widget content = Center(
      child: CustomPaint(
        key: const Key('game-board-grid'),
        size: Size(width, height),
        painter: _BoardPainter(
          context: context,
          view: view,
          cell: cell,
          pad: boardPad,
          drawn: drawn,
          ownerAt: ownerAt,
          lineColor: scheme.outline,
          drawnColor: scheme.primary,
          dotColor: scheme.onSurfaceVariant,
          rough: context.arcade.rough,
        ),
        foregroundPainter: last == null
            ? null
            : LastMovePainter(
                edge: last.edge,
                color: playerColor(context, _playerIndex(view, last.mover.username)),
                cell: cell,
                pad: boardPad,
                blink: _blink,
                rough: context.arcade.rough,
              ),
      ),
    );
    final onMove = widget.onMove;
    if (onMove != null) {
      final origin = boardOrigin(area, cols, rows, cell);
      content = GestureDetector(
        key: const Key('game-board-input'),
        behavior: HitTestBehavior.opaque,
        onTapUp: (details) {
          final edge = pickEdge(
            details.localPosition - origin,
            cols: cols,
            rows: rows,
            cell: cell,
            scale: _zoom.value.getMaxScaleOnAxis(),
            isDrawn: (o, r, c) => drawn.contains(_edgeKey(o, r, c)),
          );
          if (edge != null) onMove(edge);
        },
        child: content,
      );
    }
    return SizedBox(
      key: const Key('game-board'),
      width: area.width,
      height: area.height,
      child: InteractiveViewer(
        transformationController: _zoom,
        minScale: 1,
        // Deep enough that even the largest board's cells reach a fingertip and
        // more.
        maxScale: math.max(4, 96 / math.max(cell, 1)),
        clipBehavior: Clip.hardEdge,
        child: SizedBox(width: area.width, height: area.height, child: content),
      ),
    );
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

/// A line's own wobble, from its place on the board.
int _lineSeed(GameOrientation o, int row, int col) =>
    row * 211 + col * 2 + (o == GameOrientation.horizontal ? 0 : 1);

/// One line of the board: ruled, or drawn by hand where [rough] is above 0
/// (app-ui: Hand-drawn lines).
void _paintBoardLine(
  Canvas canvas,
  Offset a,
  Offset b, {
  required int seed,
  required double rough,
  required Color color,
  required double width,
}) {
  if (rough > 0) {
    paintSketchStroke(
      canvas,
      [a, b],
      seed,
      color: color,
      width: width,
      rough: rough,
    );
    return;
  }
  canvas.drawLine(
    a,
    b,
    Paint()
      ..strokeWidth = width
      ..color = color
      ..strokeCap = StrokeCap.round,
  );
}

/// The last drawn line in its mover's colour, faded by [blink] (app-ui: Last
/// move blinks in the mover's colour).
class LastMovePainter extends CustomPainter {
  LastMovePainter({
    required this.edge,
    required this.color,
    required this.cell,
    required this.pad,
    required this.blink,
    this.rough = 0,
  }) : super(repaint: blink);

  final GameEdgeView edge;
  final Color color;
  final double cell;
  final double pad;
  final Animation<double> blink;

  /// The theme's, so this line lies on the drawn one.
  final double rough;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.translate(pad, pad);
    final a = Offset(edge.col * cell, edge.row * cell);
    final b = edge.orientation == GameOrientation.horizontal
        ? Offset((edge.col + 1) * cell, edge.row * cell)
        : Offset(edge.col * cell, (edge.row + 1) * cell);
    _paintBoardLine(
      canvas,
      a,
      b,
      seed: _lineSeed(edge.orientation, edge.row, edge.col),
      rough: rough,
      color: color.withValues(alpha: blink.value),
      width: math.min(5, cell * 0.16),
    );
  }

  @override
  bool shouldRepaint(LastMovePainter old) =>
      old.edge != edge ||
      old.color != color ||
      old.cell != cell ||
      old.pad != pad ||
      old.rough != rough;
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
    required this.rough,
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
  final double rough;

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
        _line(canvas, GameOrientation.horizontal, r, c, isDrawn);
      }
    }
    for (var r = 0; r < view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        final isDrawn = drawn.contains(_edgeKey(GameOrientation.vertical, r, c));
        _line(canvas, GameOrientation.vertical, r, c, isDrawn);
      }
    }
    // Dots (the box corners) — just markers, not tap targets, so kept small.
    final dot = Paint()..color = dotColor;
    for (var r = 0; r <= view.boxRows; r++) {
      for (var c = 0; c <= view.boxCols; c++) {
        canvas.drawCircle(Offset(c * cell, r * cell), math.min(2.5, cell * 0.08), dot);
      }
    }
  }

  void _line(Canvas canvas, GameOrientation o, int row, int col, bool isDrawn) {
    final a = Offset(col * cell, row * cell);
    _paintBoardLine(
      canvas,
      a,
      a + (o == GameOrientation.horizontal ? Offset(cell, 0) : Offset(0, cell)),
      seed: _lineSeed(o, row, col),
      rough: rough,
      color: isDrawn ? drawnColor : lineColor.withValues(alpha: 0.4),
      width: isDrawn ? math.min(3.5, cell * 0.11) : math.min(1.4, cell * 0.05),
    );
  }

  @override
  bool shouldRepaint(_BoardPainter old) =>
      old.drawn != drawn ||
      old.ownerAt != ownerAt ||
      old.cell != cell ||
      old.pad != pad ||
      old.rough != rough;
}
