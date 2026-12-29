// channels (change `channels`): one channel's screen. It is the chat screen over
// the channel's own chat model, readable whether joined or not; its menu joins
// or leaves it, and the admin's devices also archive it.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../shell/desktop_pane.dart';
import 'chat_model.dart';
import 'chat_screen.dart';
import 'group_info_screen.dart';
import 'share_mention.dart';

/// The banner of an archived channel.
const channelArchivedText = 'This channel was archived';

/// The hint above the composer of a channel the user has not joined.
const channelNotJoinedText = 'Join to get notified. Posting joins too.';

/// The channel [chatId].
class ChannelScreen extends StatefulWidget {
  const ChannelScreen({
    super.key,
    required this.core,
    required this.chatId,
    required this.admin,
  });

  final CoreService core;
  final int chatId;

  /// Whether this device's user is the admin.
  final bool admin;

  @override
  State<ChannelScreen> createState() => _ChannelScreenState();
}

class _ChannelScreenState extends State<ChannelScreen> {
  late final ChatModel _model = ChatModel(
    widget.core,
    chatId: widget.chatId,
    channel: true,
  );

  @override
  void dispose() {
    _model.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      ChatScreen(core: widget.core, chat: _model, admin: widget.admin);
}

/// Opens the channel [chatId].
Future<void> showChannel(
  BuildContext context,
  CoreService core,
  int chatId, {
  required bool admin,
}) => Navigator.of(context).push(
  MaterialPageRoute<void>(
    builder: (_) => ChannelScreen(core: core, chatId: chatId, admin: admin),
  ),
);

/// Opens the channel [chatId] from inside a chat: in the desktop shell's detail
/// pane, else as a screen.
Future<void> openChannel(
  BuildContext context,
  CoreService core,
  int chatId,
) async {
  final pane = DesktopPane.maybeOf(context);
  if (pane != null) return pane.openChannel(chatId);
  final admin = await core.isAdmin();
  if (!context.mounted) return;
  await showChannel(context, core, chatId, admin: admin);
}

/// The entries of a channel's menu.
enum ChannelMenuEntry {
  join('Join channel'),
  leave('Leave channel'),
  share('Share channel'),
  info('Channel info'),
  archive('Archive channel');

  const ChannelMenuEntry(this.label);

  final String label;

  /// The entries for a channel in this state; the admin also archives.
  static List<ChannelMenuEntry> of({
    required bool joined,
    required bool archived,
    required bool admin,
  }) => [
    if (!joined && !archived) join,
    if (joined) leave,
    if (!archived) share,
    info,
    if (admin && !archived) archive,
  ];

  /// Does this to the channel [chatId], called [title].
  Future<void> run(
    BuildContext context,
    CoreService core,
    int chatId,
    String title,
  ) => switch (this) {
    join => setChannelJoined(context, core, chatId, true),
    leave => setChannelJoined(context, core, chatId, false),
    share => shareChannel(context, core, chatId),
    info => showGroupInfo(context, core, chatId, title: title, channel: true),
    archive => confirmArchiveChannel(context, core, chatId, title),
  };
}

/// Joins or leaves the channel [chatId], telling the user if it failed. Leaving
/// one the user is playing in asks first (channels: Leaving a channel resigns
/// its games).
Future<void> setChannelJoined(
  BuildContext context,
  CoreService core,
  int chatId,
  bool join,
) async {
  final messenger = ScaffoldMessenger.of(context);
  try {
    if (join) {
      await core.joinChannel(chatId);
    } else {
      final playing = (await core.unfinishedGames())
          .where((game) => game.chatId == chatId)
          .length;
      if (playing > 0) {
        if (!context.mounted) return;
        if (!await _confirmLeave(context, playing)) return;
      }
      await core.leaveChannel(chatId);
    }
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
  }
}

Future<bool> _confirmLeave(BuildContext context, int games) async =>
    await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        key: const Key('leave-channel-dialog'),
        title: const Text('Leave channel?'),
        content: Text(
          'You will resign $games unfinished '
          '${games == 1 ? 'game' : 'games'} in it.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Cancel'),
          ),
          TextButton(
            key: const Key('leave-channel-confirm'),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Leave'),
          ),
        ],
      ),
    ) ??
    false;

/// Admin: asks, then archives the channel [chatId] for everyone.
Future<void> confirmArchiveChannel(
  BuildContext context,
  CoreService core,
  int chatId,
  String title,
) async {
  final messenger = ScaffoldMessenger.of(context);
  final yes = await showDialog<bool>(
    context: context,
    builder: (dialog) => AlertDialog(
      title: Text('Archive $title?', style: asTyped(dialog)),
      content: const Text(
        'It becomes read-only for everyone and leaves the Channels list. '
        'Its history stays, and unfinished games in it are cancelled.',
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(dialog).pop(false),
          child: const Text('Cancel'),
        ),
        TextButton(
          key: const Key('archive-channel-confirm'),
          onPressed: () => Navigator.of(dialog).pop(true),
          child: const Text('Archive'),
        ),
      ],
    ),
  );
  if (yes != true) return;
  try {
    await core.archiveChannel(chatId);
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
  }
}

/// The menu of the channel [chatId]: join or leave, and share; the admin also
/// archives.
class ChannelMenu extends StatelessWidget {
  const ChannelMenu({
    super.key,
    required this.core,
    required this.chatId,
    required this.admin,
    required this.joined,
    required this.archived,
    required this.title,
  });

  final CoreService core;
  final int chatId;
  final bool admin;
  final bool joined;
  final bool archived;
  final String title;

  @override
  Widget build(BuildContext context) {
    final entries = ChannelMenuEntry.of(
      joined: joined,
      archived: archived,
      admin: admin,
    );
    if (entries.isEmpty) return const SizedBox.shrink();
    return PopupMenuButton<ChannelMenuEntry>(
      key: const Key('channel-menu'),
      tooltip: 'Menu',
      onSelected: (entry) => entry.run(context, core, chatId, title),
      itemBuilder: (context) => [
        for (final entry in entries)
          PopupMenuItem(
            key: Key('channel-${entry.name}'),
            value: entry,
            child: Text(entry.label),
          ),
      ],
    );
  }
}
