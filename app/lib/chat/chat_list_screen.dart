// app-shell: Chats list (the Chats tab); app-ui: Chat list (changes `dms`,
// `lobby-multi-group`, `chat-list-activity-order`). One unified list ordered by
// last activity (`lastMessageAtMs`, newest first; the lobby is not pinned),
// closed chats last and greyed. Each row is one compact tile: an avatar, the
// name on its own line and — on its own line under the name, muted — a subtitle
// (the newest message's preview; for an open DM whose peer set an `about`, a
// rotation of the preview and the `about`; for the lobby a fixed label), then
// its time, an unread count and the count of unseen mentions of this user. The
// under-name subtitle is the conventional chat-list layout (change
// `contact-about-visibility`, superseding the earlier inline-beside-the-name
// placement).
//
// app-ui: Create affordance (change `create-affordance`). A `+` button opens a
// menu to start a new conversation: New DM (everyone, when the server offers DMs)
// and New group (admin devices only, when the server offers named groups).
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../admin/create_named_group_screen.dart';
import '../app/shell_app_bar.dart';
import '../shell/avatars.dart';
import '../shell/inline_title.dart';
import '../core/core_service.dart';
import '../members/member.dart';
import '../members/readd_questions.dart';
import '../pet/member_pet_indicator.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/cabinet.dart';
import '../app/arcade/chain.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/push_button.dart';
import '../app/arcade/tokens.dart';
import '../app/arcade/sketch.dart';
import '../app/theme.dart';
import 'channel_screen.dart';
import 'chat_model.dart';
import 'chat_preview.dart';
import 'chat_screen.dart';
import 'dm_screen.dart';
import 'group_screen.dart';
import 'held_lobby.dart';
import 'lobby_row.dart';
import 'rotating_subtitle.dart';
import 'time_text.dart';

/// The chat list.
class ChatListScreen extends StatefulWidget {
  const ChatListScreen({
    super.key,
    required this.core,
    required this.chat,
    required this.admin,
    this.onOpenChat,
  });

  final CoreService core;

  /// The app-level model of the group's chat.
  final ChatModel chat;

  /// Whether this device's user is the admin.
  final bool admin;

  /// desktop-macos (two-pane desktop layout): when set, selecting a chat calls
  /// this instead of pushing the conversation full-screen, so the desktop shell
  /// can open it in the adjacent detail pane while this list stays visible. On
  /// mobile it is null and selecting a chat pushes as before.
  final void Function(ChatSummary chat)? onOpenChat;

  @override
  State<ChatListScreen> createState() => _ChatListScreenState();
}

class _ChatListScreenState extends State<ChatListScreen> {
  late final UserNames _names = UserNames(widget.core);
  List<ChatSummary> _chats = const [];

  /// The preview of each chat's newest message, by chat id.
  Map<int, ChatPreview> _previews = const {};

  /// The `lastMessageAtMs` each cached preview was built for, by chat id —
  /// present for every chat seen in the last load (including chats with no
  /// message, which have no [_previews] entry). A reload reuses a chat's cached
  /// preview when this still matches `lastMessageAtMs`, and re-queries the core
  /// (`historyIn`) only when it differs, the chat is new, or a `Message` event
  /// for that chat dropped it — so a send-status flicker, a mute toggle or a
  /// profile change re-renders without re-reading every chat's newest message.
  Map<int, int?> _previewAt = const {};

  /// Chats whose cached preview must be re-read on the next load regardless of
  /// `lastMessageAtMs` — a `Message` event (a new message, or an in-place
  /// delete tombstone whose timestamp may not move) marks its chat here. It is
  /// snapshotted and cleared at the start of a load, so a message that arrives
  /// while a load is in flight is still picked up by the coalesced rerun rather
  /// than lost when that load rebuilds the cache.
  Set<int> _dirtyChats = const {};

  /// Whether the server offers DMs: New DM is offered only then (app-ui: Create
  /// affordance).
  bool _dms = false;

  /// Whether the server offers named groups: New group is offered only then.
  bool _groups = false;

  /// Whether the server offers channels: the Channels list is offered only
  /// then (change `channels`).

  /// Whether whole-app mute is on (notification-prefs: Mute the whole app):
  /// shown as a banner, and it overrides the per-row mute markers.
  bool _appMuted = false;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      switch (event) {
        case CoreEvent_ProfileChanged(:final user):
          _names.forget(user);
          // A profile change (e.g. a rename) does not move any chat's
          // `lastMessageAtMs` and marks no chat dirty, so the
          // `(chatId, lastMessageAtMs)` preview cache would keep serving a
          // group/lobby preview with the renamed sender's OLD name baked into
          // its text. Drop the whole preview cache so the next load re-reads
          // every chat's newest message with the fresh name — profile changes
          // are rare, so re-reading all of them is acceptable. (DM row titles
          // already update live through `_names`, which `forget` refreshes.)
          _previews = const {};
          _previewAt = const {};
          _reload();
        case CoreEvent_Message(:final message):
          // Only this chat's newest message changed (a new message, or an
          // in-place delete tombstone): mark it to be re-read; every other
          // chat's preview stays cached.
          _dirtyChats = {..._dirtyChats, message.chatId};
          _reload();
        case CoreEvent_ChatsChanged() ||
            CoreEvent_GameChanged() ||
            CoreEvent_SendStatus() ||
            CoreEvent_MutePrefsChanged():
          _reload();
        // The server's features (DMs, named groups, channels) are known only
        // once the core connects; a cold start reads them before that, so
        // the `+` button and the Channels row wait for this reload (app-ui:
        // Create affordance).
        case CoreEvent_Connection(status: ConnectionStatus.connected):
          _reload();
        default:
          break;
      }
    });
    // Through _reload so the first load coalesces with any catch-up event the
    // engine emits while it runs, rather than racing a second concurrent load.
    _reload();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  bool _loading = false;
  bool _again = false;

  /// Whether rows built now belong to the list's first screen (app-ui: Arcade
  /// motion). Null until the list first has rows; true for the frame that
  /// builds them, so every row on that screen slides in evenly 60ms after the
  /// one above it, with no cap; false after, so a row first built later (scrolled
  /// into view) slides in without waiting behind rows that already landed.
  bool? _firstScreen;

  /// [_load], coalesced: a burst of events (a message, its send status, the
  /// chats change) runs one load, plus at most one more after it for what
  /// arrived meanwhile, instead of one full load per event.
  Future<void> _reload() async {
    if (_loading) {
      _again = true;
      return;
    }
    _loading = true;
    try {
      do {
        _again = false;
        await _load();
      } while (_again && mounted);
    } finally {
      _loading = false;
    }
  }

  Future<void> _load() async {
    // Snapshot and clear the dirty set before any await, so a `Message` that
    // arrives while this load is in flight re-marks its chat for the next load.
    final dirty = _dirtyChats;
    _dirtyChats = const {};
    final chats = _arranged(await widget.core.chats());
    // The flags, the DM peers' names and the previews below do not depend on
    // each other: they are read at the same time (the core serves them from
    // read-only connections in parallel; change `chat-list-fast-load`).
    final flags = (
      widget.core.dmsAvailable(),
      widget.core.namedGroupsAvailable(),
      widget.core.appMuted(),
    ).wait;
    final peerNames = _names.load([
      for (final c in chats)
        if (c.kind case ChatKindInfo_Dm(:final peer)) peer,
    ]);
    // Only re-read the newest message of chats whose preview isn't cached for
    // the current `lastMessageAtMs` (new chats, a changed newest, or one a
    // `Message` event dropped); the rest reuse their cached preview.
    final toFetch = [
      for (final c in chats)
        if (dirty.contains(c.chatId) ||
            !_previewAt.containsKey(c.chatId) ||
            _previewAt[c.chatId] != c.lastMessageAtMs)
          c,
    ];
    final fetchedPreviews = Future.wait([
      for (final c in toFetch) widget.core.historyIn(c.chatId, 1),
    ]);
    final ((dms, groups, appMuted), _, fetched) = await (
      flags,
      peerNames,
      fetchedPreviews,
    ).wait;
    final newestByChat = <int, ChatMessage?>{
      for (var i = 0; i < toFetch.length; i++)
        toFetch[i].chatId: fetched[i].lastOrNull,
    };
    // The group senders of the newly fetched messages need their names.
    await _names.load([
      for (final c in toFetch)
        if (c.kind is! ChatKindInfo_Dm)
          if (newestByChat[c.chatId] case final m?) m.sender,
    ]);
    final previews = <int, ChatPreview>{};
    final previewAt = <int, int?>{};
    for (final c in chats) {
      previewAt[c.chatId] = c.lastMessageAtMs;
      if (newestByChat.containsKey(c.chatId)) {
        final message = newestByChat[c.chatId];
        if (message == null) continue;
        previews[c.chatId] = previewOf(
          message,
          from: c.kind is ChatKindInfo_Dm ? null : _names.short(message.sender),
        );
      } else {
        final cached = _previews[c.chatId];
        if (cached != null) previews[c.chatId] = cached;
      }
    }
    if (mounted) {
      setState(() {
        _chats = chats;
        _previews = previews;
        _previewAt = previewAt;
        _dms = dms;
        _groups = groups;
        _appMuted = appMuted;
      });
    }
  }

  Future<void> _open(ChatSummary chat) async {
    // desktop-macos: in the two-pane desktop shell the conversation opens in the
    // adjacent detail pane, not as a full-screen push.
    if (widget.onOpenChat case final open?) {
      open(chat);
      return;
    }
    switch (chat.kind) {
      case ChatKindInfo_Lobby():
        await Navigator.of(context).push(
          MaterialPageRoute<void>(
            builder: (_) => ChatScreen(
              core: widget.core,
              chat: widget.chat,
              admin: widget.admin,
            ),
          ),
        );
      case ChatKindInfo_Group():
        await showGroup(context, widget.core, chat.chatId, admin: widget.admin);
      case ChatKindInfo_Channel():
        await showChannel(
          context,
          widget.core,
          chat.chatId,
          admin: widget.admin,
        );
      case ChatKindInfo_Dm(:final peer):
        await showDm(context, widget.core, chat.chatId, peer);
    }
    await _load();
  }

  /// The `+` menu: the actions this device can start (app-ui: Create
  /// affordance). A non-admin on a server without DMs has none, so no button.
  void _showNewMenu() {
    showModalBottomSheet<void>(
      context: context,
      builder: (sheet) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (_dms)
              ListTile(
                key: const Key('new-dm'),
                leading: const Icon(Icons.person_add_alt_1),
                title: const Text('New DM'),
                onTap: () {
                  Navigator.of(sheet).pop();
                  _newDm();
                },
              ),
            if (widget.admin && _groups)
              ListTile(
                key: const Key('new-group'),
                leading: const Icon(Icons.group_add),
                title: const Text('New group'),
                onTap: () {
                  Navigator.of(sheet).pop();
                  _newGroup();
                },
              ),
          ],
        ),
      ),
    );
  }

  /// New DM: pick another member, then open the DM through the core's
  /// `openDm` and show it at once (the same path as the members list's
  /// "Message").
  Future<void> _newDm() async {
    final me = widget.core.user.value;
    final List<MemberUser> members;
    try {
      members = [
        for (final m in byUser(await widget.core.members()))
          if (me == null ||
              m.user.username != me.username ||
              m.user.serverId != me.serverId)
            m,
      ];
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(typedSnackBar(errorText(error)));
      }
      return;
    }
    await _names.load(members.map((m) => m.user));
    if (!mounted) return;
    final picked = await showModalBottomSheet<UserRef>(
      context: context,
      builder: (sheet) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final m in members)
              ListTile(
                key: ValueKey('pick-${m.user.username}'),
                leading: const Icon(Icons.person_outline),
                title: Text(_names.of(m.user), style: asTyped(sheet)),
                onTap: () => Navigator.of(sheet).pop(m.user),
              ),
          ],
        ),
      ),
    );
    if (picked == null || !mounted) return;
    await messageUser(context, widget.core, picked);
    await _load();
  }

  /// New group: the admin names it and picks its members; the core creates
  /// a named group and adds them (admin devices only; the server rejects a
  /// non-admin's group RPCs anyway).
  Future<void> _newGroup() async {
    final chatId = await Navigator.of(context).push<int>(
      MaterialPageRoute<int>(
        builder: (_) => CreateNamedGroupScreen(core: widget.core),
      ),
    );
    await _load();
    if (chatId != null && mounted) {
      await showGroup(context, widget.core, chatId, admin: widget.admin);
      await _load();
    }
  }

  /// The active chats by last activity — newest message first, the lobby not
  /// pinned, a chat with no message yet after those that have one — then the
  /// closed ones (closed groups, then closed DMs), each by activity too
  /// (app-shell: Chats list).
  static List<ChatSummary> _arranged(List<ChatSummary> chats) {
    bool closed(ChatSummary c) => switch (c.kind) {
      ChatKindInfo_Lobby() => false,
      ChatKindInfo_Group(:final closed) => closed,
      ChatKindInfo_Channel(:final archived) => archived,
      ChatKindInfo_Dm(:final closed) => closed,
    };
    int band(ChatSummary c) => switch (c.kind) {
      ChatKindInfo_Lobby() => 0,
      ChatKindInfo_Group() || ChatKindInfo_Channel() => closed(c) ? 1 : 0,
      ChatKindInfo_Dm() => closed(c) ? 2 : 0,
    };
    final indexed = [for (var i = 0; i < chats.length; i++) (i, chats[i])];
    indexed.sort((a, b) {
      final byBand = band(a.$2).compareTo(band(b.$2));
      if (byBand != 0) return byBand;
      // Newest first; no timestamp (nothing said yet) sorts last, and ties keep
      // the core's order.
      final byTime = (b.$2.lastMessageAtMs ?? -1).compareTo(
        a.$2.lastMessageAtMs ?? -1,
      );
      return byTime != 0 ? byTime : a.$1.compareTo(b.$1);
    });
    return [for (final e in indexed) e.$2];
  }

  /// A DM row also shows the counterpart's pet (app-ui: Other members' pets
  /// show in lists); a member with no pet adds nothing.
  Widget? _withPet(ChatSummary chat, Widget? trailing) {
    final kind = chat.kind;
    if (kind is! ChatKindInfo_Dm || kind.closed) return trailing;
    final pet = _names.pet(kind.peer);
    if (pet == null) return trailing;
    final indicator = MemberPetIndicator(
      key: ValueKey('chat-pet-${chat.chatId}'),
      core: widget.core,
      pet: pet,
      walks: true,
    );
    if (trailing == null) return indicator;
    return Row(
      mainAxisSize: MainAxisSize.min,
      // app-shell: A Chats row ends with the pet.
      children: [trailing, const SizedBox(width: 8), indicator],
    );
  }

  Widget? _trailing(ChatSummary chat) {
    final scheme = Theme.of(context).colorScheme;
    final at = chat.lastMessageAtMs;
    final marks = <Widget>[
      if (chat.unseenMentions > 0)
        Badge(
          key: ValueKey('chat-mentions-${chat.chatId}'),
          label: CountText(chat.unseenMentions),
          child: const Icon(Icons.alternate_email),
        ),
      if (chat.unread > 0)
        BallPop(
          of: chat.unread,
          child: Badge(
            key: ValueKey('chat-unread-${chat.chatId}'),
            backgroundColor: context.arcade.cabinet ? Colors.transparent : null,
            textColor: context.arcade.cabinet ? scheme.primary : null,
            textStyle: context.arcade.cabinet
                ? const TextStyle(fontFamily: pixelFont, fontSize: 12)
                : null,
            label: CountText(chat.unread),
          ),
        ),
    ];
    if (marks.isEmpty && at == null) return null;
    return Column(
      mainAxisAlignment: MainAxisAlignment.center,
      crossAxisAlignment: CrossAxisAlignment.end,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (at != null)
          Text(
            listTimeText(context, at),
            key: ValueKey('chat-time-${chat.chatId}'),
            style: Theme.of(context).textTheme.labelSmall?.copyWith(
              color: chat.unread > 0 ? scheme.primary : scheme.onSurfaceVariant,
            ),
          ),
        if (marks.isNotEmpty) ...[
          const SizedBox(height: 4),
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final m in marks)
                Padding(padding: const EdgeInsets.only(left: 8), child: m),
            ],
          ),
        ],
      ],
    );
  }

  /// The row's inline subtitle (app-shell: Chats list): the closed notice; the
  /// lobby's fixed label; for an open DM whose peer set an `about`, the preview
  /// and that `about` in rotation; else the newest message's preview with its
  /// media glyph, else nothing.
  Widget? _subtitle(ChatSummary chat, String? closedText) {
    final theme = Theme.of(context);
    if (closedText != null) {
      return Text(
        closedText,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: asTyped(
          context,
          inlineSubtitleStyle(context).copyWith(color: theme.disabledColor),
        ),
      );
    }
    if (chat.kind is ChatKindInfo_Lobby) {
      return Text(
        lobbySubtitle,
        key: const ValueKey('chat-lobby-label'),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: inlineSubtitleStyle(context),
      );
    }
    final style = inlineSubtitleStyle(context);
    final preview = _previews[chat.chatId];
    final previewLine = preview == null
        ? null
        : Row(
            children: [
              if (preview.icon != null) ...[
                Icon(preview.icon, size: 14, color: style.color),
                const SizedBox(width: 3),
              ],
              Expanded(
                child: Text(
                  preview.text,
                  key: ValueKey('chat-preview-${chat.chatId}'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: asTyped(context, style),
                ),
              ),
            ],
          );
    final about = switch (chat.kind) {
      ChatKindInfo_Dm(:final peer) => _names.about(peer),
      _ => null,
    };
    if (about == null) return previewLine;
    // Calm stillness: the line does not change by turns.
    if (previewLine != null && context.arcade.calm != null) return previewLine;
    final aboutLine = Text(
      about,
      key: ValueKey('chat-about-${chat.chatId}'),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: asTyped(context, inlineSubtitleStyle(context, italic: true)),
    );
    // Nothing said yet: the `about` alone, nothing to rotate to.
    if (previewLine == null) return aboutLine;
    return RotatingSubtitle(
      key: ValueKey('chat-rotator-${chat.chatId}'),
      preview: previewLine,
      about: aboutLine,
      seed: chat.chatId,
    );
  }

  /// Calm: an unread chat's name is bold, the others are plain; the other
  /// themes keep their own weight.
  static FontWeight? _nameWeight(CalmFills? calm, bool unread) => calm == null
      ? null
      : unread
      ? FontWeight.w700
      : FontWeight.w500;

  /// One row. Closed chats are greyed; a closed DM can be swiped away.
  Widget _row(ChatSummary chat) {
    final bouncy = context.arcade.bouncy;
    final calm = context.arcade.calm;
    final unread = calm != null && chat.unread > 0;
    final rowRadius = bouncy
        ? ballRowRadius
        : calm != null
        ? calmRowAvatarRadius
        : compactAvatarRadius;
    final disabled = Theme.of(context).disabledColor;
    final (
      Key key,
      String title,
      String? closedText,
      bool closed,
      Widget avatar,
    ) = switch (chat.kind) {
      ChatKindInfo_Lobby() => (
        const ValueKey('chat-main'),
        lobbyName,
        null,
        false,
        LobbyHashTile(radius: rowRadius),
      ),
      ChatKindInfo_Group(:final name, :final closed) => (
        ValueKey('chat-${chat.chatId}'),
        name ?? unnamedGroupName,
        closed ? groupClosedText : null,
        closed,
        // app-ui: Groups distinct from DMs: a stack of tiles, not one.
        GroupAvatar(
          name: name ?? unnamedGroupName,
          seed: 'group-${chat.chatId}',
          radius: rowRadius,
          muted: closed,
          burns: true,
        ),
      ),
      ChatKindInfo_Channel(:final name, :final archived) => (
        ValueKey('chat-${chat.chatId}'),
        '#${name ?? ''}',
        archived ? channelArchivedText : null,
        archived,
        GroupAvatar(
          name: '#${name ?? ''}',
          seed: 'channel-${chat.chatId}',
          radius: rowRadius,
          muted: archived,
          burns: true,
        ),
      ),
      ChatKindInfo_Dm(:final peer, :final closed) => (
        ValueKey('chat-${chat.chatId}'),
        _names.short(peer),
        closed ? dmClosedText(_names.short(peer)) : null,
        closed,
        // manual-presence: Presence indicator on avatars. A DM row shows the
        // peer's manual presence dot (none while the DM is closed).
        PresenceAvatar(
          core: widget.core,
          user: closed ? null : peer,
          name: _names.short(peer),
          seed: peer.username,
          radius: rowRadius,
          muted: closed,
          burns: true,
        ),
      ),
    };
    // notification-prefs: Mute a conversation. A muted row shows a bell-off
    // marker, unless whole-app mute is on (then the banner conveys it, per-row
    // markers would be misleading).
    final showMuteMarker = chat.muted && !_appMuted;
    // lobby-distinct: the lobby, and only the lobby, is styled as the system
    // space: italic name, its own coral tile and a faint accent tint — it is
    // not pinned, so that is how it is found.
    final lobby = chat.kind is ChatKindInfo_Lobby;
    // Arcade motion: each row's icon bobs on its own beat, a little askew.
    final leading = ArcadeFloat(
      distance: 3,
      phase: floatPhase('chat-${chat.chatId}'),
      // Bouncy Balls motion: an unread chat's ball keeps hopping.
      hopping: chat.unread > 0,
      child: Askew(seed: chat.chatId + 1, degrees: 3, child: avatar),
    );
    final row = ListTile(
      key: key,
      leading: leading,
      tileColor: unread ? calm.row : null,
      contentPadding: calm != null
          ? const EdgeInsets.symmetric(horizontal: 8, vertical: 6)
          : null,
      enabled: true,
      dense: true,
      visualDensity: compactRowDensity,
      minVerticalPadding: compactRowPadding,
      minTileHeight: bouncy ? ballRowHeight : null,
      title: InlineTitle(
        name: title,
        nameStyle: closed
            ? TextStyle(color: disabled)
            : lobby
            ? TextStyle(
                fontStyle: FontStyle.italic,
                fontWeight: _nameWeight(calm, unread),
              )
            : TextStyle(fontWeight: _nameWeight(calm, unread)),
        leading: [
          if (showMuteMarker) ...[
            Icon(
              Icons.notifications_off_outlined,
              key: ValueKey('chat-muted-${chat.chatId}'),
              size: 16,
              color: disabled,
            ),
            const SizedBox(width: 4),
          ],
        ],
        subtitle: _subtitle(chat, closedText),
        end: _withPet(chat, _trailing(chat)),
      ),
      onTap: () => _open(chat),
      onLongPress: () => chat.kind is ChatKindInfo_Channel
          ? _leaveSheet(chat)
          : _muteSheet(chat),
    );
    final tile = calm == null
        ? row
        : Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
            child: row,
          );
    if (!_removable(chat)) return tile;
    // message-deletion: Remove a closed DM; Remove a closed group. The swipe
    // never deletes by itself: it asks first (a delete is never a bare swipe).
    return Dismissible(
      key: ValueKey('dismiss-${chat.chatId}'),
      direction: DismissDirection.endToStart,
      background: Container(
        color: Theme.of(context).colorScheme.errorContainer,
        alignment: Alignment.centerRight,
        padding: const EdgeInsets.symmetric(horizontal: 24),
        child: Icon(
          Icons.delete_outline,
          color: Theme.of(context).colorScheme.onErrorContainer,
        ),
      ),
      // Always false: the row leaves through the reload that follows the core's
      // `ChatsChanged`, not through the Dismissible.
      confirmDismiss: (_) async {
        await _removeClosed(chat);
        return false;
      },
      child: tile,
    );
  }

  /// notification-prefs: Mute a conversation. The chat-row long-press menu:
  /// mute or unmute this conversation (offered for the lobby, a DM and a named
  /// group alike).
  /// channels: a channel has no mute of its own; its row offers Leave.
  Future<void> _leaveSheet(ChatSummary chat) async {
    final leave = await showModalBottomSheet<bool>(
      context: context,
      builder: (sheet) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            ListTile(
              key: ValueKey('chat-leave-${chat.chatId}'),
              leading: const Icon(Icons.logout),
              title: const Text('Leave channel'),
              onTap: () => Navigator.of(sheet).pop(true),
            ),
          ],
        ),
      ),
    );
    if (leave != true || !mounted) return;
    await setChannelJoined(context, widget.core, chat.chatId, false);
    if (mounted) await _load();
  }

  Future<void> _muteSheet(ChatSummary chat) async {
    final muted = chat.muted;
    final action = await showModalBottomSheet<_RowAction>(
      context: context,
      builder: (sheet) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            ListTile(
              key: ValueKey('chat-mute-toggle-${chat.chatId}'),
              leading: Icon(
                muted
                    ? Icons.notifications_active_outlined
                    : Icons.notifications_off_outlined,
              ),
              title: Text(
                muted ? 'Unmute notifications' : 'Mute notifications',
              ),
              onTap: () => Navigator.of(
                sheet,
              ).pop(muted ? _RowAction.unmute : _RowAction.mute),
            ),
            if (_removable(chat))
              ListTile(
                key: ValueKey('chat-remove-${chat.chatId}'),
                leading: const Icon(Icons.delete_outline),
                title: const Text('Remove chat'),
                onTap: () => Navigator.of(sheet).pop(_RowAction.remove),
              ),
          ],
        ),
      ),
    );
    if (action == null) return;
    if (action == _RowAction.remove) return _removeClosed(chat);
    try {
      await widget.core.setConversationMuted(
        chat.chatId,
        action == _RowAction.mute,
      );
      if (mounted) await _load();
    } catch (error) {
      if (!mounted) return;
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// A closed DM or a closed named group can be removed (message-deletion).
  static bool _removable(ChatSummary chat) => switch (chat.kind) {
    ChatKindInfo_Dm(:final closed) => closed,
    ChatKindInfo_Group(:final closed) => closed,
    _ => false,
  };

  Future<void> _removeClosed(ChatSummary chat) async {
    final group = chat.kind is ChatKindInfo_Group;
    final what = switch (chat.kind) {
      ChatKindInfo_Dm(:final peer) => 'The chat with ${_names.short(peer)}',
      ChatKindInfo_Group(:final name) =>
        'The group ${name ?? unnamedGroupName}',
      _ => 'This chat',
    };
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        key: const Key('remove-closed-dialog'),
        title: Text(group ? 'Remove this group?' : 'Remove this chat?'),
        content: Text(
          '$what and its messages are deleted from this device and your '
          'other devices. This cannot be undone.',
        ),
        actions: [
          TextButton(
            key: const Key('remove-closed-cancel'),
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('remove-closed-confirm'),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Remove'),
          ),
        ],
      ),
    );
    if (confirmed != true) return;
    try {
      if (group) {
        await widget.core.removeClosedGroup(chat.chatId);
      } else {
        await widget.core.removeClosedDm(chat.chatId);
      }
      if (mounted) await _load();
    } catch (error) {
      if (!mounted) return;
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.chat,
    builder: (context, _) => Scaffold(
      appBar: shellAppBar(widget.core, title: 'Chats'),
      floatingActionButton: (_dms || (widget.admin && _groups))
          ? ArcadeFloat(
              distance: 4,
              child: PageAction(
                key: const Key('new-chat-fab'),
                icon: Icons.add,
                picture: PixelPicture.plus,
                tooltip: 'New chat',
                onPressed: _showNewMenu,
              ),
            )
          : null,
      // Pull down to retry the connection at once (connect-feedback D2);
      // the core makes it a no-op when already connected.
      // Rows are built lazily (ListView.builder), so off-screen conversation
      // rows — and their avatar subscriptions, subtitle timers and animation
      // controllers — are not constructed until scrolled into view.
      body: RefreshIndicator(
        onRefresh: () => widget.core.reconnectNow(),
        child: Builder(
          builder: (context) {
            // notification-prefs: Mute the whole app. While it is on, a leading
            // banner conveys that notifications are globally off (not per row).
            final hasBanner = _appMuted;
            // The devices asking to come back lead the list, taking no room
            // while there are none.
            final leading = hasBanner ? 2 : 1;
            if (_firstScreen == null && _chats.isNotEmpty) {
              _firstScreen = true;
              WidgetsBinding.instance.addPostFrameCallback(
                (_) => _firstScreen = false,
              );
            }
            return ListView.builder(
              padding: underChain(context),
              physics: const AlwaysScrollableScrollPhysics(),
              itemCount: leading + _chats.length,
              itemBuilder: (context, index) {
                if (index == 0) {
                  return Column(
                    children: [
                      HeldLobbyCard(core: widget.core),
                      ReaddQuestionsEntry(core: widget.core),
                    ],
                  );
                }
                if (index < leading) {
                  return MaterialBanner(
                    key: const Key('app-muted-banner'),
                    leading: const Icon(Icons.notifications_off_outlined),
                    content: const Text(
                      'All notifications are muted. Turn it off in Profile.',
                    ),
                    actions: const [SizedBox.shrink()],
                  );
                }
                final i = index - leading;
                final chat = _chats[i];
                // Arcade motion: the first screen's rows slide in once, evenly
                // 60ms apart down to the last one (no cap, so the end does not
                // bunch up); a row first built later enters without a delay.
                //
                // The top-level builder item carries a stable per-chat key so
                // the element survives cross-slot reconciliation: when the
                // mute banner appears or disappears at index 0 every row's
                // slot shifts by one, and when chats reorder their slots
                // change — without a key here Flutter would match by position
                // and tear down each row (its presence-avatar subscription,
                // rotating-subtitle timer and entrance animation) only to
                // rebuild it one slot over. (The `ValueKey('chat-<id>')` on the
                // ListTile is one level down and does not survive that; the key
                // here is a distinct `chat-row-<id>` so it does not duplicate
                // that one.)
                return ArcadeEntrance(
                  key: ValueKey('chat-row-${chat.chatId}'),
                  id: 'chat-row-${chat.chatId}',
                  index: _firstScreen == true ? i : 0,
                  maxIndex: null,
                  child: _row(chat),
                );
              },
            );
          },
        ),
      ),
    ),
  );
}

/// What a Chats row's long-press menu picked.
enum _RowAction { mute, unmute, remove }
