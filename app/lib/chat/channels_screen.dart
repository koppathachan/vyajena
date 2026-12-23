// app-shell: Channels tab (changes `channels`, `channels-tab-and-cards`): the
// Channels list. `#lobby` first, then every live channel by name, joined or not,
// plus archived ones the user still joined. Anyone opens a channel to read it; a
// channel not joined has a Join button, a row's long press joins or leaves it,
// and the admin's devices also archive it. The admin creates a channel with the
// `+` button.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/shell_app_bar.dart';
import '../core/core_service.dart';
import 'channel_screen.dart';
import 'chat_model.dart';
import 'chat_screen.dart';

/// The Channels list.
class ChannelsScreen extends StatefulWidget {
  const ChannelsScreen({
    super.key,
    required this.core,
    required this.chat,
    required this.admin,
    required this.inView,
    this.onSeen,
    this.onOpen,
  });

  final CoreService core;

  /// The app-level model of the lobby's chat.
  final ChatModel chat;

  /// Whether this device's user is the admin.
  final bool admin;

  /// Whether the tab is the one on screen: only then do its channels count as
  /// seen (app-shell: A new channel shows a dot).
  final bool inView;

  /// Called once the core recorded the channels as seen.
  final VoidCallback? onSeen;

  /// When set, opening a channel calls this with its chat id (0 is the lobby)
  /// instead of pushing the conversation: the desktop opens it in its detail
  /// pane.
  final void Function(int chatId)? onOpen;

  @override
  State<ChannelsScreen> createState() => _ChannelsScreenState();
}

class _ChannelsScreenState extends State<ChannelsScreen> {
  List<ChannelInfo> _channels = const [];
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_ChatsChanged || event is CoreEvent_Message) {
        _load();
      }
    });
    _load();
  }

  @override
  void didUpdateWidget(ChannelsScreen old) {
    super.didUpdateWidget(old);
    if (widget.inView && !old.inView) _load();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final channels = await widget.core.channels();
      if (!mounted) return;
      setState(() => _channels = channels);
      if (widget.inView && (ModalRoute.of(context)?.isCurrent ?? true)) {
        await widget.core.markChannelsSeen();
        widget.onSeen?.call();
      }
    } on Object {
      // Kept as it was; the next ChatsChanged reads it again.
    }
  }

  void _fail(Object error) {
    if (!mounted) return;
    ScaffoldMessenger.of(
      context,
    ).showSnackBar(SnackBar(content: Text(errorText(error))));
  }

  Future<void> _openLobby() async {
    final onOpen = widget.onOpen;
    if (onOpen != null) return onOpen(0);
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ChatScreen(
          core: widget.core,
          chat: widget.chat,
          admin: widget.admin,
        ),
      ),
    );
    await _load();
  }

  Future<void> _open(ChannelInfo channel) async {
    final onOpen = widget.onOpen;
    if (onOpen != null) return onOpen(channel.chatId);
    await showChannel(
      context,
      widget.core,
      channel.chatId,
      admin: widget.admin,
    );
    await _load();
  }

  Future<void> _create() async {
    final name = await showDialog<String>(
      context: context,
      builder: (_) => const _NewChannelDialog(),
    );
    if (name == null || name.isEmpty) return;
    try {
      await widget.core.createChannel(name);
      await _load();
    } catch (error) {
      _fail(error);
    }
  }

  Future<void> _join(ChannelInfo channel) async {
    await setChannelJoined(context, widget.core, channel.chatId, true);
    await _load();
  }

  Future<void> _actions(ChannelInfo channel) async {
    final entries = [
      if (!channel.joined && !channel.archived) ChannelMenuEntry.join,
      if (channel.joined) ChannelMenuEntry.leave,
      if (widget.admin && !channel.archived) ChannelMenuEntry.archive,
    ];
    final picked = await showModalBottomSheet<ChannelMenuEntry>(
      context: context,
      builder: (sheet) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final entry in entries)
              ListTile(
                key: Key('channel-${entry.name}-${channel.chatId}'),
                title: Text(switch (entry) {
                  ChannelMenuEntry.join => 'Join channel',
                  ChannelMenuEntry.leave => 'Leave channel',
                  ChannelMenuEntry.archive => 'Archive channel',
                }),
                onTap: () => Navigator.of(sheet).pop(entry),
              ),
          ],
        ),
      ),
    );
    if (picked == null || !mounted) return;
    switch (picked) {
      case ChannelMenuEntry.join:
        await setChannelJoined(context, widget.core, channel.chatId, true);
      case ChannelMenuEntry.leave:
        await setChannelJoined(context, widget.core, channel.chatId, false);
      case ChannelMenuEntry.archive:
        await confirmArchiveChannel(
          context,
          widget.core,
          channel.chatId,
          channel.name,
        );
    }
    await _load();
  }

  Widget _row(ChannelInfo channel) {
    final disabled = Theme.of(context).disabledColor;
    return ListTile(
      key: ValueKey('channel-${channel.chatId}'),
      leading: const Icon(Icons.tag),
      title: Text(
        channel.name,
        style: channel.archived ? TextStyle(color: disabled) : null,
      ),
      subtitle: channel.archived ? const Text(channelArchivedText) : null,
      trailing: !channel.joined && !channel.archived
          ? OutlinedButton(
              key: ValueKey('channel-join-${channel.chatId}'),
              onPressed: () => _join(channel),
              child: const Text('Join'),
            )
          : channel.unread > 0
          ? Badge(
              key: ValueKey('channel-unread-${channel.chatId}'),
              label: Text('${channel.unread}'),
            )
          : null,
      onTap: () => _open(channel),
      onLongPress: () => _actions(channel),
    );
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: shellAppBar(widget.core, title: 'Channels'),
    floatingActionButton: widget.admin
        ? FloatingActionButton(
            key: const Key('new-channel-fab'),
            // The Chats tab beside this one has a button of its own.
            heroTag: 'new-channel-fab',
            tooltip: 'New channel',
            onPressed: _create,
            child: const Icon(Icons.add),
          )
        : null,
    body: ListView(
      children: [
        ListTile(
          key: const Key('channel-lobby'),
          leading: const Icon(Icons.tag),
          title: const Text(
            lobbyName,
            style: TextStyle(fontStyle: FontStyle.italic),
          ),
          subtitle: const Text('Everyone, always'),
          onTap: _openLobby,
        ),
        for (final channel in _channels) _row(channel),
      ],
    ),
  );
}

/// The admin's "New channel" dialog; pops the trimmed name.
class _NewChannelDialog extends StatefulWidget {
  const _NewChannelDialog();

  @override
  State<_NewChannelDialog> createState() => _NewChannelDialogState();
}

class _NewChannelDialogState extends State<_NewChannelDialog> {
  final _controller = TextEditingController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _done() => Navigator.of(context).pop(_controller.text.trim());

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: const Text('New channel'),
    content: TextField(
      key: const Key('channel-name'),
      controller: _controller,
      autofocus: true,
      decoration: const InputDecoration(
        prefixText: '#',
        hintText: 'music',
        helperText: 'Lowercase letters, digits and dashes',
      ),
      onSubmitted: (_) => _done(),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      TextButton(
        key: const Key('create-channel'),
        onPressed: _done,
        child: const Text('Create'),
      ),
    ],
  );
}
