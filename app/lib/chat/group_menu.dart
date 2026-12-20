// app-ui: Named group screen; Admin screens (change `lobby-multi-group`). The
// named group's menu: everyone sees its members; its admins' devices also see
// add member, remove member, admins, rename and close group (the server
// rejects other devices' admin calls anyway; change `co-admins`). In a game
// group its admins also name the referee (game-push: A group admin names the
// referee).
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../core/core_service.dart';

/// The entries of a named group's menu.
enum GroupMenuEntry {
  mute('Mute notifications', false),
  members('Members', false),
  addMember('Add member', true),
  referee('Add referee', true),
  removeMember('Remove member', true),
  admins('Admins', true),
  rename('Rename group', true),
  close('Close group', true);

  const GroupMenuEntry(this.label, this.adminOnly);

  final String label;

  /// Whether only admin devices show it.
  final bool adminOnly;
}

/// The menu of the named group [chatId].
class GroupMenu extends StatelessWidget {
  const GroupMenu({
    super.key,
    required this.core,
    required this.chatId,
    required this.admin,
    required this.names,
    this.muted = false,
    this.closed = false,
    this.game = false,
    this.onToggleMute,
  });

  final CoreService core;
  final int chatId;
  final bool admin;
  final UserNames names;

  /// Whether this group is muted (notification-prefs: Mute a conversation).
  final bool muted;

  /// Whether the server closed this group: history only, so no admin action
  /// is offered (app-ui: A closed group offers no admin actions).
  final bool closed;

  /// Whether this is a game group: it offers "Add referee" to admins and its
  /// members list shows whether game notifications can work.
  final bool game;

  /// Mutes or unmutes this group.
  final Future<void> Function()? onToggleMute;

  void _fail(BuildContext context, Object error) {
    ScaffoldMessenger.of(
      context,
    ).showSnackBar(SnackBar(content: Text(errorText(error))));
  }

  /// The users with a device in the group, one entry each.
  Future<List<UserRef>> _members() async {
    final seen = <String>{};
    final users = <UserRef>[];
    for (final d in await core.groupMembers(chatId)) {
      if (seen.add('${d.user.username}@${d.user.serverId}')) users.add(d.user);
    }
    await names.load(users);
    return users;
  }

  Future<void> _show(BuildContext context) async {
    try {
      final users = await _members();
      final referee = game ? await core.groupReferee(chatId) : null;
      final gateOpen = !game || await core.gamePushGateOpen(chatId);
      if (referee != null) await names.load([referee]);
      if (!context.mounted) return;
      await showDialog<void>(
        context: context,
        builder: (dialog) => AlertDialog(
          scrollable: true,
          title: const Text('Members'),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final user in users)
                ListTile(
                  key: ValueKey('group-member-${user.username}'),
                  title: Text(names.of(user)),
                  subtitle:
                      referee != null &&
                          referee.username == user.username &&
                          referee.serverId == user.serverId
                      ? const Text('Referee')
                      : null,
                ),
              // game-push: Game push needs every member's capability.
              if (!gateOpen)
                const ListTile(
                  key: Key('game-push-gate-closed'),
                  leading: Icon(Icons.info_outline),
                  title: Text(
                    'Game notifications need everyone on the latest app',
                  ),
                ),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialog).pop(),
              child: const Text('Close'),
            ),
          ],
        ),
      );
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  /// Picks one of [users] from a sheet; null if dismissed.
  Future<UserRef?> _pick(BuildContext context, List<UserRef> users) =>
      showModalBottomSheet<UserRef>(
        context: context,
        builder: (sheet) => SafeArea(
          child: ListView(
            shrinkWrap: true,
            children: [
              for (final user in users)
                ListTile(
                  key: ValueKey('pick-${user.username}'),
                  leading: const Icon(Icons.person_outline),
                  title: Text(names.of(user)),
                  onTap: () => Navigator.of(sheet).pop(user),
                ),
            ],
          ),
        ),
      );

  Future<void> _add(BuildContext context) async {
    try {
      final inGroup = {
        for (final u in await _members()) '${u.username}@${u.serverId}',
      };
      final me = core.user.value;
      final everyone = <String, UserRef>{
        for (final d in await core.members())
          '${d.user.username}@${d.user.serverId}': d.user,
      };
      final candidates = [
        for (final e in everyone.entries)
          if (!inGroup.contains(e.key) &&
              (me == null || e.key != '${me.username}@${me.serverId}'))
            e.value,
      ];
      // no-games: a game group's add list leaves out members with games off.
      if (await core.isGameChat(chatId)) {
        final off = [
          for (final user in candidates) await core.userGamesOff(user),
        ];
        for (var i = candidates.length - 1; i >= 0; i--) {
          if (off[i]) candidates.removeAt(i);
        }
      }
      await names.load(candidates);
      if (!context.mounted) return;
      final picked = await _pick(context, candidates);
      if (picked == null) return;
      await core.addToGroup(chatId, picked);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  /// game-push: A group admin names the referee. Adds the picked user to the
  /// group if needed, then names them in the group settings.
  Future<void> _referee(BuildContext context) async {
    try {
      final inGroup = {
        for (final u in await _members()) '${u.username}@${u.serverId}',
      };
      final me = core.user.value;
      final everyone = <String, UserRef>{
        for (final d in await core.members())
          '${d.user.username}@${d.user.serverId}': d.user,
      };
      final candidates = [
        for (final e in everyone.entries)
          if (me == null || e.key != '${me.username}@${me.serverId}') e.value,
      ];
      await names.load(candidates);
      if (!context.mounted) return;
      final picked = await _pick(context, candidates);
      if (picked == null) return;
      if (!inGroup.contains('${picked.username}@${picked.serverId}')) {
        await core.addToGroup(chatId, picked);
      }
      await core.setGroupReferee(chatId, picked);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  Future<void> _remove(BuildContext context) async {
    try {
      final me = core.user.value;
      final others = [
        for (final u in await _members())
          if (me == null ||
              u.username != me.username ||
              u.serverId != me.serverId)
            u,
      ];
      if (!context.mounted) return;
      final picked = await _pick(context, others);
      if (picked == null) return;
      await core.removeFromGroup(chatId, picked);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  /// admin-roles: Group admins manage their own group. Any admin of the group
  /// picks its admin set from its members, themselves included.
  Future<void> _admins(BuildContext context) async {
    try {
      final users = await _members();
      final current = {
        for (final u in await core.groupAdmins(chatId))
          '${u.username}@${u.serverId}',
      };
      if (!context.mounted) return;
      final picked = await showDialog<List<UserRef>>(
        context: context,
        builder: (dialog) =>
            _AdminsDialog(users: users, current: current, names: names),
      );
      if (picked == null) return;
      await core.setGroupAdmins(chatId, picked);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  Future<void> _rename(BuildContext context) async {
    final controller = TextEditingController();
    final name = await showDialog<String>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        title: const Text('Rename group'),
        content: TextField(
          key: const Key('group-rename-field'),
          controller: controller,
          autofocus: true,
          decoration: const InputDecoration(labelText: 'Group name'),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialog).pop(),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('group-rename-save'),
            onPressed: () => Navigator.of(dialog).pop(controller.text.trim()),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    if (name == null || name.isEmpty) return;
    try {
      await core.renameGroup(chatId, name);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  Future<void> _close(BuildContext context) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        title: const Text('Close group?'),
        content: const Text(
          'Everyone keeps the history, but no one can write in it any more.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('group-close-confirm'),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Close group'),
          ),
        ],
      ),
    );
    if (confirmed != true) return;
    try {
      await core.closeGroup(chatId);
    } catch (error) {
      if (context.mounted) _fail(context, error);
    }
  }

  @override
  Widget build(BuildContext context) => PopupMenuButton<GroupMenuEntry>(
    key: const Key('group-menu'),
    tooltip: 'Menu',
    onSelected: (entry) => switch (entry) {
      GroupMenuEntry.mute => onToggleMute?.call(),
      GroupMenuEntry.members => _show(context),
      GroupMenuEntry.addMember => _add(context),
      GroupMenuEntry.referee => _referee(context),
      GroupMenuEntry.removeMember => _remove(context),
      GroupMenuEntry.admins => _admins(context),
      GroupMenuEntry.rename => _rename(context),
      GroupMenuEntry.close => _close(context),
    },
    itemBuilder: (context) => [
      for (final entry in GroupMenuEntry.values)
        if ((!entry.adminOnly || (admin && !closed)) &&
            (entry != GroupMenuEntry.mute || onToggleMute != null) &&
            (entry != GroupMenuEntry.referee || game))
          PopupMenuItem(
            key: switch (entry) {
              GroupMenuEntry.mute => const Key('conversation-mute-toggle'),
              GroupMenuEntry.referee => const Key('group-add-referee'),
              _ => null,
            },
            value: entry,
            child: Text(
              entry == GroupMenuEntry.mute && muted
                  ? 'Unmute notifications'
                  : entry.label,
            ),
          ),
    ],
  );
}

/// Picks a group's admins from its [users]; pops the picked list, or null.
class _AdminsDialog extends StatefulWidget {
  const _AdminsDialog({
    required this.users,
    required this.current,
    required this.names,
  });

  final List<UserRef> users;

  /// The current admins as `username@serverId`.
  final Set<String> current;
  final UserNames names;

  @override
  State<_AdminsDialog> createState() => _AdminsDialogState();
}

class _AdminsDialogState extends State<_AdminsDialog> {
  late final Set<String> _picked = {...widget.current};

  String _id(UserRef u) => '${u.username}@${u.serverId}';

  @override
  Widget build(BuildContext context) => AlertDialog(
    scrollable: true,
    title: const Text('Admins'),
    content: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        const Text(
          'Admins add and remove members, rename and close the group, and '
          'choose its admins. Every member needs the latest app first.',
        ),
        for (final user in widget.users)
          CheckboxListTile(
            key: ValueKey('group-admin-${user.username}'),
            contentPadding: EdgeInsets.zero,
            title: Text(widget.names.of(user)),
            value: _picked.contains(_id(user)),
            onChanged: (on) => setState(() {
              if (on ?? false) {
                _picked.add(_id(user));
              } else {
                _picked.remove(_id(user));
              }
            }),
          ),
      ],
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      FilledButton(
        key: const Key('group-admins-save'),
        onPressed: _picked.isEmpty
            ? null
            : () => Navigator.of(context).pop([
                for (final user in widget.users)
                  if (_picked.contains(_id(user))) user,
              ]),
        child: const Text('Save'),
      ),
    ],
  );
}
