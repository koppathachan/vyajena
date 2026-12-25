// vyrds-games: A Vyrds game shows like any game and opens its own board; The
// game waits for the referee (change `vyrds-games`). A Vyrds game in its
// chat: a chip in the pinned game bar while its seats fill or it is played,
// and a card that is the invite while the seats fill, a slim line while the
// game is played, and the result once it has ended. The card and the chip of
// a game that is played open its full-screen board. A Vyrds game is no chat
// message, so its cards sit under the pinned bar, not in the history.
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import '../chat/game_card.dart' show gameHex, playerColor;
import '../core/core_service.dart';
import 'vyrds_board_screen.dart';
import 'vyrds_games.dart';
import 'vyrds_seats.dart';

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

/// The cards of a chat's Vyrds games, under its pinned game bar; nothing
/// while there is none to show.
class VyrdsCards extends StatelessWidget {
  const VyrdsCards({super.key, required this.core, required this.games});

  final CoreService core;
  final VyrdsGames games;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: games,
    builder: (context, _) {
      final cards = games.cards;
      if (cards.isEmpty) return const SizedBox.shrink();
      return ConstrainedBox(
        constraints: BoxConstraints(
          maxHeight: MediaQuery.sizeOf(context).height * 0.4,
        ),
        child: SingleChildScrollView(
          key: const Key('vyrds-cards'),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final game in cards)
                VyrdsCard(
                  key: ValueKey('vyrds-card-${gameHex(game.id)}'),
                  core: core,
                  games: games,
                  game: game,
                ),
            ],
          ),
        ),
      );
    },
  );
}

/// One Vyrds game's card, in the frame of a received bubble.
class VyrdsCard extends StatelessWidget {
  const VyrdsCard({
    super.key,
    required this.core,
    required this.games,
    required this.game,
  });

  final CoreService core;
  final VyrdsGames games;
  final VyrdsGame game;

  void _open(BuildContext context) =>
      openVyrdsBoard(context, core, games.chatId, game.id, games.names);

  @override
  Widget build(BuildContext context) {
    final arcade = context.arcade;
    final shadow = bubbleShadow * arcade.shadowScale;
    final standing = game.standing;
    return Align(
      alignment: Alignment.centerLeft,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 480),
        child: Card(
          color: arcade.bubbleTheirs,
          elevation: 0,
          shape: ArcadeBorder(
            color: arcade.border,
            shadow: shadow,
            shadowColor: arcade.shadow,
            seed: sketchSeed('vyrds-${gameHex(game.id)}'),
            rough: arcade.rough,
            radius: arcade.radius,
          ),
          margin: EdgeInsets.fromLTRB(10, 4, 12, 2 + shadow),
          child: Padding(
            padding: arcade.bouncy
                ? const EdgeInsets.fromLTRB(13, 7, 13, 6)
                : const EdgeInsets.fromLTRB(10, 6, 10, 5),
            child: switch (game.seats.phase) {
              VyrdsSeatPhase.waiting => _invite(context),
              VyrdsSeatPhase.cancelled => _line(context),
              VyrdsSeatPhase.active =>
                standing != null && standing.ended
                    ? _result(context, standing)
                    : _line(context, onTap: () => _open(context)),
            },
          ),
        ),
      ),
    );
  }

  Widget _title(BuildContext context) => Row(
    children: [
      Icon(vyrdsMark, size: 18, color: Theme.of(context).colorScheme.primary),
      const SizedBox(width: 6),
      Text('Vyrds', style: Theme.of(context).textTheme.labelLarge),
    ],
  );

  /// The invite: the seats as they fill, with this user's buttons.
  Widget _invite(BuildContext context) => Column(
    key: const Key('vyrds-invite'),
    crossAxisAlignment: CrossAxisAlignment.start,
    mainAxisSize: MainAxisSize.min,
    children: [
      _title(context),
      const SizedBox(height: 4),
      VyrdsSeats(
        core: core,
        chatId: games.chatId,
        seats: game.seats,
        names: games.names,
      ),
    ],
  );

  /// A slim line: the game's name and where it stands. With [onTap] it opens
  /// the board.
  Widget _line(BuildContext context, {VoidCallback? onTap}) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    final line = Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        children: [
          Icon(vyrdsMark, size: 18, color: scheme.primary),
          const SizedBox(width: 6),
          Expanded(
            child: Text(
              'Vyrds · ${vyrdsStatus(game)}',
              key: const Key('vyrds-status'),
              style: asTyped(context, text.bodyMedium),
            ),
          ),
          if (onTap != null)
            Icon(Icons.open_in_full, size: 16, color: scheme.onSurfaceVariant),
        ],
      ),
    );
    if (onTap == null) return line;
    return InkWell(
      key: const Key('vyrds-card-open'),
      onTap: onTap,
      child: line,
    );
  }

  /// The result of an ended game: who won and every final score. A tap opens
  /// the final board.
  Widget _result(BuildContext context, VyrdsStanding standing) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    final outcome = standing.outcome;
    final yours = vyrdsOutcomeFirstPerson(standing);
    final won = outcome != null && outcome.winners.contains(standing.seat);
    final scores = outcome?.finalScores ?? standing.scores;
    return InkWell(
      key: const Key('vyrds-card-open'),
      onTap: () => _open(context),
      child: Column(
        key: const Key('vyrds-summary'),
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          _title(context),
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
          const SizedBox(height: 6),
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
