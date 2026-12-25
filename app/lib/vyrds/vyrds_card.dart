// vyrds-games: A Vyrds game shows like any game and opens its own board; The
// game waits for the referee (change `vyrds-games`). A Vyrds game in its
// chat, where a Pipopipette game is: a chip in the pinned game bar while its
// seats fill or it is played, a slim line in the history where it was
// started, and a result card in the history where it ended. Each opens the
// game. The core gives the game its two places in the history; the chat's
// [VyrdsGames] say what stands there.
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/theme.dart';
import '../chat/game_card.dart' show gameHex, playerColor;
import '../core/core_service.dart';
import 'vyrds_board_screen.dart';
import 'vyrds_games.dart';

/// The mark of Vyrds wherever a game of it shows.
const vyrdsMark = Icons.abc_outlined;

/// The chips of [games] for the chat's pinned game bar: one per game still
/// going.
List<Widget> vyrdsChips(CoreService core, VyrdsGames games) => [
  for (final game in games.going)
    VyrdsChip(core: core, games: games, game: game),
];

/// One Vyrds game's chip in the pinned bar; a tap opens its board.
class VyrdsChip extends StatelessWidget {
  const VyrdsChip({
    super.key,
    required this.core,
    required this.games,
    required this.game,
  });

  final CoreService core;
  final VyrdsGames games;
  final VyrdsGame game;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final yourTurn = !game.refereeWaiting && (game.standing?.yourTurn ?? false);
    return ActionChip(
      key: Key('vyrds-chip-${gameHex(game.id)}'),
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      labelPadding: const EdgeInsets.symmetric(horizontal: 2),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      avatar: Icon(
        vyrdsMark,
        size: 15,
        color: yourTurn ? scheme.onPrimary : scheme.primary,
      ),
      backgroundColor: yourTurn ? scheme.primary : null,
      labelStyle: asTyped(
        context,
        text.labelMedium?.copyWith(color: yourTurn ? scheme.onPrimary : null),
      ),
      label: Text(vyrdsStatus(game)),
      onPressed: () =>
          openVyrdsBoard(context, core, games.chatId, game.id, games.names),
    );
  }
}

/// The Vyrds games of the chat whose history is drawn below.
class VyrdsGamesScope extends InheritedNotifier<VyrdsGames> {
  const VyrdsGamesScope({
    super.key,
    required VyrdsGames games,
    required super.child,
  }) : super(notifier: games);

  /// The games of the chat around [context], or null outside a chat.
  static VyrdsGames? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<VyrdsGamesScope>()?.notifier;
}

/// A Vyrds game's entry in the chat history, inside the bubble of its
/// message. At its start it is a slim line that opens the game and, once the
/// game is over, names the outcome. With [result] it is the result card where
/// the game ended: this user's result, the final scores and the outcome.
class VyrdsHistoryCard extends StatelessWidget {
  const VyrdsHistoryCard({
    super.key,
    required this.core,
    required this.gameId,
    this.result = false,
  });

  final CoreService core;
  final Uint8List gameId;

  /// This is the game's result card, not its start entry.
  final bool result;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final games = VyrdsGamesScope.maybeOf(context);
    if (games == null || !games.on) {
      return Text('Vyrds', style: TextStyle(color: scheme.onSurfaceVariant));
    }
    if (!games.loaded) {
      return const SizedBox(
        key: Key('vyrds-card-loading'),
        height: 40,
        child: Center(child: CircularProgressIndicator()),
      );
    }
    final game = games.game(gameId);
    if (game == null) {
      return Text(
        'This game is unavailable.',
        key: const Key('vyrds-card-missing'),
        style: TextStyle(
          fontStyle: FontStyle.italic,
          color: scheme.onSurfaceVariant,
        ),
      );
    }
    void open() =>
        openVyrdsBoard(context, core, games.chatId, game.id, games.names);
    final standing = game.standing;
    final hex = gameHex(game.id);
    return result && standing != null && standing.ended
        ? KeyedSubtree(
            key: ValueKey('vyrds-result-$hex'),
            child: _summary(context, standing, open),
          )
        : KeyedSubtree(
            key: ValueKey('vyrds-card-$hex'),
            child: _line(context, game, open),
          );
  }

  /// A slim history line: the game's name and where it stands. A tap opens
  /// the game.
  Widget _line(BuildContext context, VyrdsGame game, VoidCallback open) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    return InkWell(
      key: const Key('vyrds-card-open'),
      onTap: open,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(
          children: [
            Icon(vyrdsMark, size: 18, color: scheme.primary),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                'Vyrds · ${vyrdsShortStatus(game)}',
                key: const Key('vyrds-status'),
                style: asTyped(context, text.bodyMedium),
              ),
            ),
            Icon(Icons.open_in_full, size: 16, color: scheme.onSurfaceVariant),
          ],
        ),
      ),
    );
  }

  /// The result of an ended game: who won and every final score. A tap opens
  /// the final board.
  Widget _summary(
    BuildContext context,
    VyrdsStanding standing,
    VoidCallback open,
  ) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    final outcome = standing.outcome;
    final yours = vyrdsOutcomeFirstPerson(standing);
    final won = outcome != null && outcome.winners.contains(standing.seat);
    final scores = outcome?.finalScores ?? standing.scores;
    return InkWell(
      key: const Key('vyrds-card-open'),
      onTap: open,
      child: Column(
        key: const Key('vyrds-summary'),
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Icon(vyrdsMark, size: 18, color: scheme.primary),
              const SizedBox(width: 6),
              Text('Vyrds', style: text.labelLarge),
            ],
          ),
          if (yours != null) ...[
            const SizedBox(height: 6),
            Text(
              yours,
              key: const Key('vyrds-you-result'),
              style: text.titleLarge?.copyWith(
                fontWeight: FontWeight.bold,
                color: won ? scheme.primary : scheme.onSurface,
              ),
            ),
          ],
          const SizedBox(height: 8),
          Wrap(
            key: const Key('vyrds-scores'),
            spacing: 12,
            runSpacing: 2,
            children: [
              for (final (seat, name) in standing.names.indexed)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Container(
                      width: 10,
                      height: 10,
                      decoration: BoxDecoration(
                        color: playerColor(context, seat),
                        shape: BoxShape.circle,
                      ),
                    ),
                    const SizedBox(width: 4),
                    Text(
                      '$name: ${scores[seat]}',
                      style: asTyped(context, text.bodySmall),
                    ),
                  ],
                ),
            ],
          ),
          const SizedBox(height: 4),
          Text(
            vyrdsOutcomeText(standing),
            key: const Key('vyrds-result'),
            style: asTyped(
              context,
              text.bodyMedium?.copyWith(fontWeight: FontWeight.bold),
            ),
          ),
        ],
      ),
    );
  }
}
