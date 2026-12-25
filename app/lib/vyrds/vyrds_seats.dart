// vyrds-games: Seats are filled with the game events; A Vyrds game shows
// like any game and opens its own board (change `vyrds-games`). The seats of
// a Vyrds game while they fill: who has joined, who is awaited, and what
// this user can do about it. An invitee who has not answered joins or
// declines; the starter begins early once two have joined, or cancels.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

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
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          seats.youCanJoin && starter != null
              ? '${names.of(starter)} invites you to play'
              : 'Waiting for players',
          style: asTyped(context, text.bodyMedium),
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
        if (seats.youCanJoin || seats.youCanBegin || own)
          Wrap(
            spacing: 8,
            children: [
              if (seats.youCanJoin) ...[
                FilledButton(
                  key: const Key('vyrds-join'),
                  onPressed: () =>
                      _act(context, () => core.joinVyrdsGame(chatId, gameId)),
                  child: const Text('Join game'),
                ),
                TextButton(
                  key: const Key('vyrds-decline'),
                  onPressed: () => _act(
                    context,
                    () => core.declineVyrdsGame(chatId, gameId),
                  ),
                  child: const Text('Decline'),
                ),
              ],
              if (seats.youCanBegin)
                FilledButton.tonal(
                  key: const Key('vyrds-begin'),
                  onPressed: () =>
                      _act(context, () => core.beginVyrdsGame(chatId, gameId)),
                  child: const Text('Start now'),
                ),
              if (own)
                TextButton(
                  key: const Key('vyrds-cancel'),
                  onPressed: () => _act(
                    context,
                    () => core.declineVyrdsGame(chatId, gameId),
                  ),
                  child: const Text('Cancel'),
                ),
            ],
          ),
      ],
    );
  }
}
