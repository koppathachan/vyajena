// app-shell: Share a channel or a person (change `channel-sharing`). Sends one
// message holding only the name, as a mention every reader can tap, into the
// chat the user picks.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'forward_picker.dart';
import 'mentions.dart';

/// Shares the channel [chatId].
Future<void> shareChannel(
  BuildContext context,
  CoreService core,
  int chatId,
) async {
  final messenger = ScaffoldMessenger.of(context);
  final ChannelInfo? channel;
  try {
    channel = (await core.knownChannels())
        .where((c) => c.chatId == chatId)
        .firstOrNull;
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
    return;
  }
  if (channel == null || !context.mounted) return;
  await shareMention(
    context,
    core,
    MentionTarget.channel(channelId: channel.channelId),
    channel.name,
    excludeChatId: chatId,
  );
}

/// Sends [target], shown as [label], into the chat the user picks;
/// [excludeChatId] is not offered.
Future<void> shareMention(
  BuildContext context,
  CoreService core,
  MentionTarget target,
  String label, {
  int? excludeChatId,
}) async {
  final messenger = ScaffoldMessenger.of(context);
  final text = '${mentionSigil(target)}$label';
  try {
    final to = await ForwardPicker.pick(
      context,
      core,
      excludeChatId: excludeChatId,
      title: shareToTitle,
      allChannels: true,
    );
    if (to == null) return;
    final mentions = [
      MentionSpan(target: target, start: 0, length: text.length),
    ];
    if (to.chatId == 0) {
      await core.sendMessage(text, mentions: mentions);
    } else {
      await core.sendMessageIn(to.chatId, text, mentions: mentions);
    }
    messenger.showSnackBar(typedSnackBar('Shared to ${to.title}'));
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
  }
}
