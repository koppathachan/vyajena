// app-ui: A notification opens its conversation. Opens the chat a tapped
// notification names (by its conversation id), starting from the chat list, as a
// tap in the list would. A game push names a hidden game group: it opens the chat
// that group belongs to. An admin-event notification names no chat, or one that
// is gone: it opens the chat list.
import 'package:flutter/material.dart';

import '../chat/channel_screen.dart';
import '../chat/chat_model.dart';
import '../chat/chat_screen.dart';
import '../chat/dm_screen.dart';
import '../chat/group_screen.dart';
import '../admin/quiet_devices_screen.dart';
import '../core/core_service.dart';
import '../members/readd_questions.dart';
import '../shell/desktop_pane.dart';
import 'device_notice.dart';
import 'game_push.dart';
import 'push_platform.dart';

/// Opens what [tap] names on [navigator].
Future<void> openTappedConversation({
  required NavigatorState navigator,
  required CoreService core,
  required ChatModel chat,
  required NotificationTap tap,
}) async {
  // The chat list is the first screen; a conversation sits on top of it.
  navigator.popUntil((route) => route.isFirst);
  if (tap.notice case final notice?) {
    return switch (notice) {
      DeviceNotice.readd => showReaddQuestions(navigator.context, core),
      DeviceNotice.quiet => showQuietDevices(navigator.context, core),
    };
  }
  final group = tap.groupId == null ? null : groupIdBytes(tap.groupId!);
  final found =
      tap.chatId ?? (group == null ? null : await core.chatForGroupId(group));
  // game-push: A game push opens its game group, which is the chat its hidden
  // game group belongs to; one with no valid parent is in no list and opens
  // nothing.
  final id = found == null ? null : await core.gameGroupParent(found) ?? found;
  if (id == null || !navigator.mounted) return;
  final chats = await core.chats();
  final target = chats.where((c) => c.chatId == id).firstOrNull;
  if (target == null || !navigator.mounted) return;
  // desktop-macos-shell: Desktop notifications — in the detail pane.
  if (desktopOpenChat case final open?) {
    open(target);
    return;
  }
  final admin = await core.isAdmin();
  if (!navigator.mounted) return;
  final context = navigator.context;
  switch (target.kind) {
    case ChatKindInfo_Lobby():
      await navigator.push(
        MaterialPageRoute<void>(
          builder: (_) => ChatScreen(core: core, chat: chat, admin: admin),
        ),
      );
    case ChatKindInfo_Group():
      // ignore: use_build_context_synchronously
      await showGroup(context, core, id, admin: admin);
    case ChatKindInfo_Channel():
      // ignore: use_build_context_synchronously
      await showChannel(context, core, id, admin: admin);
    case ChatKindInfo_Dm(:final peer):
      // ignore: use_build_context_synchronously
      await showDm(context, core, id, peer);
  }
}
