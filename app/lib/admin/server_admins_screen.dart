// admin-roles: Server-admins (change `co-admins`). The owner promotes and
// demotes server-admins: they invite and remove users and create groups. A
// promotion touches no group; "Also make lobby admin" is a separate lobby
// admin-set change (design D12).
import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../members/member.dart';
import 'admin_ball.dart';
import 'inviters_card.dart';

String _id(UserRef u) => '${u.username}@${u.serverId}';

/// The owner's server-admin screen.
class ServerAdminsScreen extends StatefulWidget {
  const ServerAdminsScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<ServerAdminsScreen> createState() => _ServerAdminsScreenState();
}

class _ServerAdminsScreenState extends State<ServerAdminsScreen> {
  late final UserNames _names = UserNames(widget.core);
  ServerAdminsInfo? _admins;
  List<UserRef> _members = const [];
  String? _error;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final admins = await widget.core.listServerAdmins();
      final members = byUser(
        await widget.core.members(),
      ).map((m) => m.user).toList();
      await _names.load([admins.owner, ...admins.serverAdmins, ...members]);
      if (mounted) {
        setState(() {
          _admins = admins;
          _members = members;
        });
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _run(Future<void> Function() action) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
      await _load();
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _promote() async {
    final admins = _admins;
    if (admins == null) return;
    final taken = {
      _id(admins.owner),
      for (final u in admins.serverAdmins) _id(u),
    };
    final candidates = [
      for (final u in _members)
        if (!taken.contains(_id(u))) u,
    ];
    final picked = await showDialog<(UserRef, bool)>(
      context: context,
      builder: (context) =>
          _PromoteDialog(candidates: candidates, names: _names),
    );
    if (picked == null) return;
    final (user, lobby) = picked;
    await _run(() async {
      await widget.core.promoteServerAdmin(user);
      if (lobby) {
        final current = await widget.core.groupAdmins(0);
        if (!current.any((u) => _id(u) == _id(user))) {
          await widget.core.setGroupAdmins(0, [...current, user]);
        }
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final admins = _admins;
    return Scaffold(
      appBar: pageBar(title: const Text('Server admins')),
      floatingActionButton: admins == null
          ? null
          : FloatingActionButton.extended(
              key: const Key('server-admins-promote'),
              onPressed: _busy ? null : _promote,
              icon: const Icon(Icons.add_moderator_outlined),
              label: const Text('Promote'),
            ),
      body: ListView(
        children: [
          const Padding(
            padding: EdgeInsets.all(16),
            child: Text(
              'Server admins invite and remove users and create groups. They '
              'do not see groups they are not in.',
            ),
          ),
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Text(
                error,
                key: const Key('server-admins-error'),
                style: asTyped(
                  context,
                  TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          if (admins != null) ...[
            InvitersCard(
              core: widget.core,
              names: _names,
              admins: [admins.owner, ...admins.serverAdmins],
            ),
            BallRow(
              child: ListTile(
                key: const Key('server-admins-owner'),
                leading: AdminBall(
                  Icons.verified_user_outlined,
                  id: admins.owner.username,
                ),
                title: Text(_names.of(admins.owner), style: asTyped(context)),
                subtitle: const Text('Owner'),
              ),
            ),
            for (final (i, user) in admins.serverAdmins.indexed)
              BallRow(
                index: i + 1,
                child: ListTile(
                  key: ValueKey('server-admin-${user.username}'),
                  leading: AdminBall(Icons.shield_outlined, id: user.username),
                  title: Text(_names.of(user), style: asTyped(context)),
                  trailing: TextButton(
                    key: ValueKey('server-admin-demote-${user.username}'),
                    onPressed: _busy
                        ? null
                        : () => _run(() => widget.core.demoteServerAdmin(user)),
                    child: const Text('Demote'),
                  ),
                ),
              ),
          ],
        ],
      ),
    );
  }
}

/// Picks the user to promote, and whether to also make them a lobby admin.
class _PromoteDialog extends StatefulWidget {
  const _PromoteDialog({required this.candidates, required this.names});

  final List<UserRef> candidates;
  final UserNames names;

  @override
  State<_PromoteDialog> createState() => _PromoteDialogState();
}

class _PromoteDialogState extends State<_PromoteDialog> {
  UserRef? _user;
  bool _lobby = false;

  @override
  Widget build(BuildContext context) => AlertDialog(
    scrollable: true,
    title: const Text('Promote a server admin'),
    content: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (widget.candidates.isEmpty)
          const Text('Everyone in the lobby is an admin already.'),
        for (final user in widget.candidates)
          ListTile(
            key: ValueKey('promote-${user.username}'),
            contentPadding: EdgeInsets.zero,
            selected: _user != null && _id(_user!) == _id(user),
            leading: Icon(
              _user != null && _id(_user!) == _id(user)
                  ? Icons.radio_button_checked
                  : Icons.radio_button_unchecked,
            ),
            title: Text(widget.names.of(user), style: asTyped(context)),
            onTap: () => setState(() => _user = user),
          ),
        CheckboxListTile(
          key: const Key('promote-lobby-admin'),
          contentPadding: EdgeInsets.zero,
          title: const Text('Also make lobby admin'),
          subtitle: const Text('Every member needs the latest app first.'),
          value: _lobby,
          onChanged: (on) => setState(() => _lobby = on ?? false),
        ),
      ],
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      FilledButton(
        key: const Key('promote-confirm'),
        onPressed: _user == null
            ? null
            : () => Navigator.of(context).pop((_user!, _lobby)),
        child: const Text('Promote'),
      ),
    ],
  );
}
