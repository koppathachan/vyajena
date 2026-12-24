// group-membership: Manual re-add by explicit action. When the core raises an
// advisory re-add prompt (`CoreEvent_ReaddPrompt`), the admin (in the lobby or
// a named group) or the DM peer confirms here. Nothing is added to the group
// until the user taps Re-add; the core verifies the returning device's
// certificate before it commits. Dismissing leaves the group unchanged.
import 'dart:async';
import 'dart:collection';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// Wraps [child] and shows a re-add confirmation dialog, one at a time, for
/// each [CoreEvent_ReaddPrompt] the core emits.
class ReaddPromptHost extends StatefulWidget {
  const ReaddPromptHost({super.key, required this.core, required this.child});

  final CoreService core;
  final Widget child;

  @override
  State<ReaddPromptHost> createState() => _ReaddPromptHostState();
}

class _ReaddPromptHostState extends State<ReaddPromptHost> {
  StreamSubscription<CoreEvent>? _subscription;
  final Queue<CoreEvent_ReaddPrompt> _pending = Queue();
  final Set<String> _queued = {};
  bool _showing = false;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_ReaddPrompt) _enqueue(event);
    });
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  String _key(CoreEvent_ReaddPrompt p) =>
      '${p.chatId}/${p.user.username}@${p.user.serverId}/${p.device}';

  void _enqueue(CoreEvent_ReaddPrompt prompt) {
    // Collapse a repeat for the same chat and device while one is waiting.
    if (!_queued.add(_key(prompt))) return;
    _pending.add(prompt);
    unawaited(_drain());
  }

  Future<void> _drain() async {
    if (_showing) return;
    _showing = true;
    try {
      while (_pending.isNotEmpty && mounted) {
        await _present(_pending.removeFirst());
      }
    } finally {
      _showing = false;
    }
  }

  Future<String> _chatLabel(int chatId) async {
    if (chatId == 0) return 'the lobby';
    try {
      for (final chat in await widget.core.chats()) {
        if (chat.chatId != chatId) continue;
        return switch (chat.kind) {
          ChatKindInfo_Group(:final name) => name ?? 'the group',
          ChatKindInfo_Channel(:final name) => '#${name ?? 'channel'}',
          ChatKindInfo_Dm(:final peer) => 'your chat with ${peer.username}',
          ChatKindInfo_Lobby() => 'the lobby',
        };
      }
    } catch (_) {
      // Fall through to the generic label.
    }
    return 'the group';
  }

  Future<String> _displayName(UserRef user) async {
    try {
      final name = (await widget.core.displayName(user)).trim();
      if (name.isNotEmpty) return name;
    } catch (_) {
      // Fall back to the username.
    }
    return user.username;
  }

  Future<void> _present(CoreEvent_ReaddPrompt prompt) async {
    final name = await _displayName(prompt.user);
    final label = await _chatLabel(prompt.chatId);
    _queued.remove(_key(prompt));
    if (!mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        key: const Key('readd-prompt'),
        title: Text('Re-add $name?', style: asTyped(dialog)),
        content: Text(
          "$name's device went offline and is asking to rejoin $label. "
          'Re-add it only if you recognise this is them returning.',
          style: asTyped(dialog),
        ),
        actions: [
          TextButton(
            key: const Key('readd-prompt-dismiss'),
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Not now'),
          ),
          FilledButton(
            key: const Key('readd-prompt-confirm'),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Re-add'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    final messenger = ScaffoldMessenger.of(context);
    try {
      await widget.core.confirmReadd(prompt.chatId, prompt.device);
      messenger.showSnackBar(typedSnackBar('Re-adding $name…'));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
