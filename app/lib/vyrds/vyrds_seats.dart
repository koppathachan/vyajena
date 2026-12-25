// vyrds-games: Seats are filled with the game events; A Vyrds game shows
// like any game and opens its own board (change `vyrds-games`). The seats of
// a Vyrds game while they fill, in the opened game, laid out and worded like
// a waiting Pipopipette game: how many joined, who is awaited, and what this
// user can do about it. An invitee who has not answered joins or declines;
// the starter begins early once two have joined, or cancels.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'vyrds_games.dart' show vyrdsSeatsText;

/// The seats of the waiting Vyrds game [seats] of [chatId], with this user's
/// buttons.
class VyrdsSeats extends StatelessWidget {
  const VyrdsSeats({
    super.key,
    required this.core,
    required this.chatId,
    required this.seats,
    required this.names,
  });

  final CoreService core;
  final int chatId;
  final VyrdsSeatsInfo seats;
  final UserNames names;

  Future<void> _act(BuildContext context, Future<void> Function() call) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await call();
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  String _list(List<UserRef> users) => users.map(names.of).join(', ');

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final starter = seats.starter;
    final own = starter != null && starter == core.user.value;
    final gameId = seats.gameId;
    return Column(
      key: const Key('vyrds-waiting'),
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          'Waiting for players — ${vyrdsSeatsText(seats)}',
          style: text.bodyMedium,
        ),
        Text(
          'Joined: ${_list(seats.joined)}',
          key: const Key('vyrds-joined'),
          style: asTyped(context, text.bodySmall),
        ),
        if (seats.waitingFor.isNotEmpty)
          Text(
            'Waiting for: ${_list(seats.waitingFor)}',
            key: const Key('vyrds-awaited'),
            style: asTyped(context, text.bodySmall),
          ),
        if (seats.declined.isNotEmpty)
          Text(
            'Declined: ${_list(seats.declined)}',
            key: const Key('vyrds-declined'),
            style: asTyped(context, text.bodySmall),
          ),
        Row(
          children: [
            if (seats.youCanJoin)
              FilledButton(
                key: const Key('vyrds-join'),
                onPressed: () =>
                    _act(context, () => core.joinVyrdsGame(chatId, gameId)),
                child: const Text('Join game'),
              ),
            if (seats.youCanBegin) ...[
              const SizedBox(width: 8),
              FilledButton.tonal(
                key: const Key('vyrds-begin'),
                onPressed: () =>
                    _act(context, () => core.beginVyrdsGame(chatId, gameId)),
                child: const Text('Start now'),
              ),
            ],
            const Spacer(),
            if (seats.youCanJoin)
              TextButton(
                key: const Key('vyrds-decline'),
                onPressed: () =>
                    _act(context, () => core.declineVyrdsGame(chatId, gameId)),
                child: const Text('Decline'),
              ),
            // Before play begins only the starter can end the game: it
            // cancels it.
            if (own)
              TextButton(
                key: const Key('vyrds-cancel'),
                onPressed: () =>
                    _act(context, () => core.declineVyrdsGame(chatId, gameId)),
                child: const Text('Cancel'),
              ),
          ],
        ),
      ],
    );
  }
}
