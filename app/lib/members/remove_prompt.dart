// group-roster: Reconciler surfaces drift (change `roster-of-record`). When the
// core raises an advisory remove prompt (`CoreEvent_RemovePrompt`) — a device is
// in a group but its user is not a member of the roster of record — the admin
// (lobby or named group) confirms the removal here. Nothing changes until the
// admin taps Remove; the core then removes that user from the group. Dismissing
// leaves the group unchanged.
import 'dart:async';
import 'dart:collection';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// Wraps [child] and shows a remove confirmation dialog, one at a time, for each
/// [CoreEvent_RemovePrompt] the core emits.
class RemovePromptHost extends StatefulWidget {
  const RemovePromptHost({super.key, required this.core, required this.child});

  final CoreService core;
  final Widget child;

  @override
  State<RemovePromptHost> createState() => _RemovePromptHostState();
}

class _RemovePromptHostState extends State<RemovePromptHost> {
  StreamSubscription<CoreEvent>? _subscription;
  final Queue<CoreEvent_RemovePrompt> _pending = Queue();
  final Set<String> _queued = {};
  bool _showing = false;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_RemovePrompt) _enqueue(event);
    });
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  String _key(CoreEvent_RemovePrompt p) =>
      '${p.chatId}/${p.user.username}@${p.user.serverId}/${p.device}';

  void _enqueue(CoreEvent_RemovePrompt prompt) {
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

  Future<void> _present(CoreEvent_RemovePrompt prompt) async {
    final name = await _displayName(prompt.user);
    final label = await _chatLabel(prompt.chatId);
    _queued.remove(_key(prompt));
    if (!mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        key: const Key('remove-prompt'),
        title: Text('Remove $name?', style: asTyped(dialog)),
        content: Text(
          "$name has a device in $label but is no longer a member. "
          'Remove it only if you recognise this is someone who should be out.',
          style: asTyped(dialog),
        ),
        actions: [
          TextButton(
            key: const Key('remove-prompt-dismiss'),
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Not now'),
          ),
          FilledButton(
            key: const Key('remove-prompt-confirm'),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Remove'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    final messenger = ScaffoldMessenger.of(context);
    try {
      await widget.core.removeFromGroup(prompt.chatId, prompt.user);
      messenger.showSnackBar(typedSnackBar('Removing $name…'));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
