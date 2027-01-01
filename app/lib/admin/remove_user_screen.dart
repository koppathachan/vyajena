// app-ui: Admin screens. Remove a user from the group and the server, or
// re-invite an existing user who lost their phone (reinvite-user: Re-invite
// action) — one tap re-keys them under the same username, no remove first.
import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/shell_app_bar.dart';
import '../app/text_box.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../members/member.dart';
import 'admin_ball.dart';

/// Pick a member to remove.
class RemoveUserScreen extends StatefulWidget {
  const RemoveUserScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<RemoveUserScreen> createState() => _RemoveUserScreenState();
}

class _RemoveUserScreenState extends State<RemoveUserScreen> {
  late final UserNames _names = UserNames(widget.core);
  List<MemberUser>? _users;
  String? _error;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final me = widget.core.user.value;
    final users = byUser(await widget.core.members())
        .where(
          (m) =>
              me == null ||
              m.user.username != me.username ||
              m.user.serverId != me.serverId,
        )
        .toList();
    await _names.load(users.map((m) => m.user));
    if (mounted) setState(() => _users = users);
  }

  Future<void> _remove(MemberUser member) async {
    final name = _names.of(member.user);
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: Text('Remove $name?', style: asTyped(context)),
        content: const Text(
          'Their devices leave the group and can no longer connect. You can '
          'invite them again later.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Remove'),
          ),
        ],
      ),
    );
    if (sure != true) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.removeUser(member.user);
      await _load();
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// reinvite-user: Re-invite action. Re-onboard an existing user under the
  /// same username in one step — the confirm warns it resets their devices,
  /// then `Admin.CreateInvite` mints a fresh invite to share. No remove first.
  Future<void> _reinvite(MemberUser member) async {
    final name = _names.of(member.user);
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: Text('Re-invite $name?', style: asTyped(context)),
        content: Text(
          'Use this if $name lost their phone or reinstalled the app. It '
          'resets their devices: any device they still have is logged out. '
          'They keep the same username (${userText(member.user)}) but lose '
          'their on-device history. Send them the new invite to join again.',
          style: asTyped(context),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Re-invite'),
          ),
        ],
      ),
    );
    if (sure != true) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final invite = await widget.core.createInvite(member.user.username);
      final text = invite.text;
      if (mounted && text != null) {
        await showDialog<void>(
          context: context,
          builder: (context) => AlertDialog(
            scrollable: true,
            key: const Key('reinvite-code'),
            title: Text('Invite for $name', style: asTyped(context)),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  'Send this to $name. It works once. When they join on a '
                  'fresh device, this phone adds them back.',
                  style: asTyped(context),
                ),
                const SizedBox(height: 8),
                ShareableText(text: text),
              ],
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: const Text('Done'),
              ),
            ],
          ),
        );
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final users = _users;
    return Scaffold(
      appBar: pageBar(title: const Text('Remove a user')),
      body: Column(
        children: [
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                error,
                style: asTyped(
                  context,
                  TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          Expanded(
            child: switch (users) {
              null => const SizedBox.shrink(),
              [] => const Center(child: Text('Nobody else is in the group')),
              _ => ListView(
                children: [
                  for (final (i, m) in users.indexed)
                    BallRow(
                      index: i,
                      child: ListTile(
                        leading: AdminBall(
                          Icons.person_outline,
                          id: m.user.username,
                        ),
                        title: Text(_names.of(m.user), style: asTyped(context)),
                        subtitle: Text(devicesText(m.devices.length)),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            TextButton(
                              key: ValueKey('reinvite-${m.user.username}'),
                              onPressed: _busy ? null : () => _reinvite(m),
                              child: const Text('Re-invite'),
                            ),
                            TextButton(
                              key: ValueKey('remove-${m.user.username}'),
                              onPressed: _busy ? null : () => _remove(m),
                              child: const Text('Remove'),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            },
          ),
        ],
      ),
    );
  }
}
