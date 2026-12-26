// vyrds-games: One "Game" entry (change `vyrds-games`). Where a chat offers more
// than one game, the "Game" tile of the attachment sheet opens this list, which
// says in a few words what each game is.
import 'package:flutter/material.dart';

import '../app/theme.dart';
import '../core/core_service.dart' show GameName;
import '../profile/games_screen.dart' show gameDescription, gameIcon, gameLabel;

/// Asks which of [games] to start and returns it, or null if the user closes the
/// list. A game with a reason as its value is greyed and shows the reason.
Future<GameName?> showGamePicker(
  BuildContext context,
  Map<GameName, String?> games,
) => showModalBottomSheet<GameName>(
  context: context,
  isScrollControlled: true,
  builder: (context) => SafeArea(
    child: SingleChildScrollView(
      key: const Key('game-picker'),
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final MapEntry(key: game, value: reason) in games.entries)
            ListTile(
              key: Key('pick-game-${game.name}'),
              enabled: reason == null,
              leading: Icon(gameIcon(game)),
              title: Text(gameLabel(game)),
              subtitle: Text(
                reason ?? gameDescription(game),
                style: reason == null ? null : asTyped(context),
              ),
              onTap: () => Navigator.of(context).pop(game),
            ),
        ],
      ),
    ),
  ),
);
