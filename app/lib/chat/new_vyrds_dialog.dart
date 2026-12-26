// vyrds-games: Only Vyrds players are offered and invited (change
// `vyrds-games`). The player picker for a new Vyrds game in a group or the
// lobby: it lists the members the chat screen found to play Vyrds, takes one
// to three of them, and hands them back to the chat screen, which calls the
// core.

import 'package:flutter/material.dart';

import '../app/names.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// The most players a Vyrds game invites, matching
/// `protocol::vyrds_games::VYRDS_MAX_PLAYERS` less the starter.
const _maxInvitees = 3;

/// Shows the Vyrds player picker and returns the chosen invitees, or null if
/// the user cancels. [candidates] are the members of the chat who play Vyrds
/// (never this user).
Future<List<UserRef>?> showNewVyrdsDialog(
  BuildContext context, {
  required List<UserRef> candidates,
  required UserNames names,
}) {
  return showDialog<List<UserRef>>(
    context: context,
    builder: (context) => _NewVyrdsDialog(candidates: candidates, names: names),
  );
}

class _NewVyrdsDialog extends StatefulWidget {
  const _NewVyrdsDialog({required this.candidates, required this.names});

  final List<UserRef> candidates;
  final UserNames names;

  @override
  State<_NewVyrdsDialog> createState() => _NewVyrdsDialogState();
}

class _NewVyrdsDialogState extends State<_NewVyrdsDialog> {
  final List<UserRef> _invited = [];

  @override
  Widget build(BuildContext context) {
    final full = _invited.length >= _maxInvitees;
    return AlertDialog(
      key: const Key('new-vyrds-dialog'),
      title: const Text('New Vyrds game'),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              widget.candidates.isEmpty
                  ? 'Nobody else here has turned Vyrds on.'
                  : 'A word game: make words with letter tiles. Pick one to '
                        'three players. The game referee draws the tiles and '
                        'checks every move.',
            ),
            for (final user in widget.candidates)
              CheckboxListTile(
                key: Key('vyrds-invite-${user.username}'),
                dense: true,
                contentPadding: EdgeInsets.zero,
                value: _invited.contains(user),
                title: Text(widget.names.of(user), style: asTyped(context)),
                onChanged: full && !_invited.contains(user)
                    ? null
                    : (on) => setState(() {
                        if (on ?? false) {
                          _invited.add(user);
                        } else {
                          _invited.remove(user);
                        }
                      }),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('vyrds-start'),
          onPressed: _invited.isEmpty
              ? null
              : () => Navigator.of(context).pop(List.of(_invited)),
          child: const Text('Start'),
        ),
      ],
    );
  }
}
