// app-ui: Admin screens (change `lobby-multi-group`). "Create group": the
// admin names the group (optional) and picks its members from the server's
// members, then the core creates a named group and adds them. With [game] set
// (change `app-game-groups`) it instead creates a dedicated game group — a
// named group carrying the game marker (game-referee design D5), which a
// referee may observe — and adds the picked members to it.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../core/core_service.dart';
import '../members/member.dart';

/// Create a named group by picking its members; pops with the new chat id.
/// With [game] set it creates a game group (game-referee design D5) instead.
class CreateNamedGroupScreen extends StatefulWidget {
  const CreateNamedGroupScreen({
    super.key,
    required this.core,
    this.game = false,
  });

  final CoreService core;

  /// Create a dedicated game group rather than a chat named group.
  final bool game;

  @override
  State<CreateNamedGroupScreen> createState() => _CreateNamedGroupScreenState();
}

class _CreateNamedGroupScreenState extends State<CreateNamedGroupScreen> {
  late final UserNames _names = UserNames(widget.core);
  final _name = TextEditingController();
  List<UserRef> _candidates = const [];
  final Set<String> _picked = {};
  bool _creating = false;
  String? _error;

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final me = widget.core.user.value;
      final candidates = [
        for (final m in byUser(await widget.core.members()))
          if (me == null || _key(m.user) != _key(me)) m.user,
      ];
      // no-games: Admin devices do not add opted-out members to game groups.
      if (widget.game) {
        final off = [
          for (final user in candidates) await widget.core.userGamesOff(user),
        ];
        for (var i = candidates.length - 1; i >= 0; i--) {
          if (off[i]) candidates.removeAt(i);
        }
      }
      await _names.load(candidates);
      if (mounted) setState(() => _candidates = candidates);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _create() async {
    setState(() {
      _creating = true;
      _error = null;
    });
    try {
      final name = _name.text.trim();
      final picked = [
        for (final user in _candidates)
          if (_picked.contains(_key(user))) user,
      ];
      final int chatId;
      if (widget.game) {
        // A game group is created empty, then members are added — the referee
        // joins the same way, through the add-member flow (game-referee D5).
        chatId = await widget.core.createGameGroup(name.isEmpty ? null : name);
        for (final user in picked) {
          await widget.core.addToGroup(chatId, user);
        }
      } else {
        chatId = await widget.core.createNamedGroup(
          name.isEmpty ? null : name,
          picked,
        );
      }
      if (mounted) Navigator.of(context).pop(chatId);
    } catch (error) {
      if (mounted) {
        setState(() {
          _creating = false;
          _error = errorText(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      title: Text(widget.game ? 'New game group' : 'Create group'),
    ),
    body: ListView(
      padding: const EdgeInsets.all(16),
      children: [
        if (widget.game) ...[
          Text(
            'A game group is a dedicated room for games. Add the players '
            'here; add the game referee later from the group menu.',
            key: const Key('new-game-group-note'),
            style: Theme.of(context).textTheme.bodySmall?.copyWith(
              color: Theme.of(context).colorScheme.onSurfaceVariant,
            ),
          ),
          const SizedBox(height: 16),
        ],
        TextField(
          key: const Key('new-group-name'),
          controller: _name,
          decoration: InputDecoration(
            labelText: widget.game ? 'Game group name' : 'Group name',
          ),
        ),
        const SizedBox(height: 16),
        Text('Members', style: Theme.of(context).textTheme.titleSmall),
        for (final user in _candidates)
          CheckboxListTile(
            key: ValueKey('member-${user.username}'),
            value: _picked.contains(_key(user)),
            title: Text(_names.of(user)),
            onChanged: (on) => setState(() {
              if (on ?? false) {
                _picked.add(_key(user));
              } else {
                _picked.remove(_key(user));
              }
            }),
          ),
        if (_error case final error?)
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: Text(
              error,
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
        const SizedBox(height: 16),
        FilledButton(
          key: const Key('create-group-confirm'),
          onPressed: _creating ? null : _create,
          child: Text(
            _creating
                ? 'Creating…'
                : (widget.game ? 'Create game group' : 'Create group'),
          ),
        ),
      ],
    ),
  );
}
