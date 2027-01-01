// no-games: A user can turn games off; Each game has its own switch (change
// `vyrds-games`). The Profile tab's "Games" entry opens this screen: one row
// and one switch for each game the server's referee plays.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// What the Games screen says about the referee (hidden-game-groups: The
/// games switch is the only consent).
const gamesRefereedText =
    'Games in a chat are refereed: the referee sees the game moves and who is '
    'in the chat.';

/// What the Games screen says about who sees the switches.
const gamesSeenText = 'Other members will see which games you play.';

/// What the notice says before Vyrds is turned on (vyrds-games: Turning Vyrds
/// on shows the notice first).
const vyrdsNoticeText =
    'In Vyrds the game referee draws the tiles and checks every move. It can '
    'see every move and your tiles. Other players cannot see your tiles. '
    'Other members can see that you play Vyrds.';

/// The name of [game] as the app shows it.
String gameLabel(GameName game) => switch (game) {
  GameName.pipopipette => 'Pipopipette',
  GameName.vyrds => 'Vyrds',
};

/// What [game] is, for someone who does not know its name.
String gameDescription(GameName game) => switch (game) {
  GameName.pipopipette => 'Dots and boxes. Draw lines and close boxes.',
  GameName.vyrds => 'A word game. Make words with letter tiles.',
};

IconData gameIcon(GameName game) => switch (game) {
  GameName.pipopipette => Icons.grid_4x4_outlined,
  GameName.vyrds => Icons.abc_outlined,
};

/// One row and switch per game the server offers.
class GamesScreen extends StatefulWidget {
  const GamesScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<GamesScreen> createState() => _GamesScreenState();
}

class _GamesScreenState extends State<GamesScreen> {
  /// The games the server offers, each with whether this user plays it.
  Map<GameName, bool> _games = const {};
  bool _busy = false;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    // Another device of this user may flip a switch.
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_ProfileChanged) _load();
    });
    _load();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final games = <GameName, bool>{};
      for (final game in GameName.values) {
        if (await widget.core.gameOffered(game)) {
          games[game] = await widget.core.plays(game);
        }
      }
      if (mounted) setState(() => _games = games);
    } on Object {
      // Not readable yet: the rows stay as they are.
    }
  }

  /// Whether turning [game] off leaves every game off.
  Future<bool> _isLastGameOn(GameName game) async {
    for (final other in GameName.values) {
      if (other != game && await widget.core.plays(other)) return false;
    }
    return true;
  }

  Future<void> _set(GameName game, bool on) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _busy = true);
    try {
      final go = on ? await _confirmOn(game) : await _confirmOff(game);
      if (!go) return;
      await widget.core.setGameOn(game, on);
      await _load();
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// vyrds-games: Turning Vyrds on shows the notice first. Pipopipette comes
  /// back on with no question.
  Future<bool> _confirmOn(GameName game) async {
    if (game != GameName.vyrds) return true;
    final agreed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        key: const Key('vyrds-notice'),
        title: const Text('Turn Vyrds on?'),
        content: const Text(vyrdsNoticeText),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('vyrds-notice-agree'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Agree'),
          ),
        ],
      ),
    );
    return agreed == true;
  }

  /// no-games: Turning the last game off is refused while the user administers
  /// a game group. Turning a game off names the unfinished games it resigns
  /// (vyrds-games: Turning Vyrds off resigns unfinished games). Either way
  /// the user confirms first.
  Future<bool> _confirmOff(GameName game) async {
    if (await _isLastGameOn(game)) {
      final groups = await widget.core.gameGroupsAdministered();
      if (!mounted) return false;
      if (groups.isNotEmpty) {
        await showDialog<void>(
          context: context,
          builder: (context) => AlertDialog(
            key: const Key('games-off-admin'),
            title: const Text('Games stay on'),
            content: Text(
              'You are an admin of ${groups.join(', ')}. Close '
              '${groups.length == 1 ? 'it' : 'them'} or hand admin to a '
              'co-admin first.',
              style: asTyped(context),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: const Text('OK'),
              ),
            ],
          ),
        );
        return false;
      }
    }
    final unfinished = switch (game) {
      GameName.pipopipette => await widget.core.unfinishedGames(),
      GameName.vyrds => await widget.core.unfinishedVyrdsGames(),
    };
    final count = unfinished.length;
    if (!mounted) return false;
    final name = gameLabel(game);
    final seen = 'Other members will see that you do not play $name.';
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        key: const Key('games-off-confirm'),
        title: Text('Turn $name off?'),
        content: Text(
          count == 0
              ? seen
              : 'You will resign $count unfinished '
                    '${count == 1 ? 'game' : 'games'}. $seen',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('games-off-confirm-button'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Turn off'),
          ),
        ],
      ),
    );
    return confirmed == true;
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: pageBar(
        key: const Key('games-screen'),
        title: const Text('Games'),
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          const Text('$gamesRefereedText $gamesSeenText'),
          const SizedBox(height: 8),
          for (final MapEntry(key: game, value: on) in _games.entries)
            SwitchListTile(
              key: Key('game-toggle-${game.name}'),
              contentPadding: EdgeInsets.zero,
              secondary: Icon(gameIcon(game)),
              title: Text(gameLabel(game)),
              subtitle: Text(
                '${gameDescription(game)}\n'
                '${on ? 'On. Other members can invite you.' : 'Off. ${gameLabel(game)} is hidden for you.'}',
              ),
              value: on,
              onChanged: _busy ? null : (value) => _set(game, value),
            ),
        ],
      ),
    );
  }
}
