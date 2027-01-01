// app-ui: Chat screen; Notices in the chat; Admin screens (the menu shows
// the admin entries only on admin devices).
//
// app-ui: Mentions of me; Reply to a message (change `mentions`, design D5,
// D6). The app bar's "@" badge counts unseen mentions; a mention is seen
// once its bubble was on screen while the app is in the foreground, or
// when the badge takes the user to it. Tapping a reply's quote scrolls to
// the original when it is among the loaded messages.
//
// app-shell: Conversation screen; Conversation day separators (changes
// `conversation-title-shrink`, `conversation-day-separators`). The app bar
// shows the avatar and a title alone — two lines at most, shrinking to a
// readable floor, a very long name capped — and no members/presence subtitle;
// a centered day header sits between messages when the calendar day changes.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/cabinet.dart';
import '../app/arcade/fire.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/power_ball.dart';
import '../app/arcade/push_button.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/errors.dart';
import '../app/moderation.dart';
import '../app/page_bar.dart';
import '../app/platform.dart';
import '../app/connection_indicator.dart';
import '../app/theme.dart';
import '../shell/avatars.dart';
import '../core/core_service.dart';
import '../members/member_profile_screen.dart';
import '../members/safety_number.dart';
import '../vyrds/vyrds_card.dart';
import '../vyrds/vyrds_games.dart';
import 'channel_screen.dart';
import 'chat_model.dart';
import 'composer.dart';
import 'forward_picker.dart';
import 'gallery.dart';
import 'group_info_screen.dart';
import 'group_menu.dart';
import 'mentions.dart';
import 'game_card.dart';
import 'game_picker.dart';
import 'message_tile.dart';
import 'new_card_screen.dart';
import 'polaroid.dart';
import 'new_game_dialog.dart';
import 'new_vyrds_dialog.dart';
import 'notice_tile.dart';
import 'open_chats.dart';
import 'picture_picker.dart';
import 'report_tile.dart';
import 'send_sound.dart';
import 'time_text.dart';
import 'sticker_library.dart';
import 'sticker_plugins.dart';
import 'video_plugins.dart';
import 'sticker_sound.dart';
import 'voice_playback.dart';
import 'voice_plugins.dart';

/// The banner of a closed named group (app-ui: Named group screen).
const groupClosedText = 'This group was closed';

/// The in-chat banner when a chat is out of sync: this device fell behind the
/// group's epoch and could not re-sync on its own (app-ui: Out-of-sync re-sync
/// affordance). The held message is kept, not lost.
const outOfSyncText =
    'This chat is out of sync and is coming back by itself. Your old messages '
    'stay here.';

/// The same when a person must agree first: in a DM the other member [peer], else
/// an admin.
String needsApprovalText({String? peer}) =>
    'This chat is out of sync. ${peer ?? 'An admin'}, or you on another of your '
    'devices, has to agree before this device is back. Your old messages stay '
    'here.';

/// "Waiting for Bobby's devices": a DM before the peer's first device is
/// in it (app-ui: Open a DM).
String dmWaitingText(String name) =>
    "Waiting for $name's devices. Your messages go out once one is added.";

/// The lasting banner while [name]'s changed safety number awaits re-trust.
String retrustBannerText(String name) =>
    "⚠️ $name's safety number changed. Re-trust to continue.";

/// The waiting hint when the peer's re-key awaits re-trust.
String dmRetrustHintText(String name) =>
    "Waiting for $name's devices. Tap Re-trust above to let them in.";

/// The banner of a closed DM (app-ui: DM screen).
String dmClosedText(String name) => '$name was removed';

/// A chat: the group's, or a DM's when [chat] is a DM's model (change
/// `dms`; app-ui: DM screen).
class ChatScreen extends StatefulWidget {
  const ChatScreen({
    super.key,
    required this.core,
    required this.chat,
    required this.admin,
  });

  final CoreService core;

  /// The app-level chat model (it outlives this screen).
  final ChatModel chat;

  /// Whether this device's user is the admin.
  final bool admin;

  @override
  State<ChatScreen> createState() => _ChatScreenState();
}

/// What the chat says when a reply's original is not on this device.
const originalMissingText = 'The original message is not on this device.';

class _ChatScreenState extends State<ChatScreen> {
  ChatModel get _model => widget.chat;
  final _scroll = ScrollController();
  final _list = GlobalKey();
  final Map<int, GlobalKey> _tiles = {};

  ReplyDraft? _reply;

  /// The chat's one voice player: one clip plays at a time, and it stops when
  /// the chat closes (app-ui: Play a voice message).
  VoicePlayback? _playback;

  /// The sound of the chat's video stickers, which takes turns with [_playback]
  /// (app-ui: Hear a video sticker).
  StickerSound? _stickerSound;
  bool _checkQueued = false;

  /// While the chat scrolls on its own (to a quote's original or the
  /// badge's mention), what it passes on the way is not counted as seen.
  bool _jumping = false;

  int? _readUpTo;

  /// Whether this conversation is muted individually (notification-prefs: Mute
  /// a conversation), for the overflow menu's label.
  bool _muted = false;
  StreamSubscription<CoreEvent>? _muteSub;

  /// no-games: whether this user has games off, or (hidden-game-groups:
  /// Games need the server's referee) the server offers no games: every game
  /// view is hidden. And whether a DM's peer has games off (no game is
  /// started with them).
  bool _gamesOff = false;
  bool _peerGamesOff = false;

  /// vyrds-games: Only Vyrds players are offered and invited. Whether the
  /// "Vyrds" entry is hidden here (the server's referee does not play it, this
  /// user has it off, or the chat is a channel), and whether a DM's peer has
  /// not turned Vyrds on.
  bool _vyrdsOff = true;
  bool _peerVyrdsOff = false;

  /// vyrds-games: A Vyrds game shows like any game and opens its own board.
  /// The chat's Vyrds games, for their cards and their chips in the pinned
  /// bar; it holds none while [_vyrdsOff].
  late final VyrdsGames _vyrds = VyrdsGames(
    widget.core,
    _model.chatId,
    _model.names,
  );

  /// The read mark as it stood when this screen opened: the "New messages"
  /// divider pins to it, so it stays put while the stored mark advances
  /// (app-ui: Unread divider). Null until [_snapshotLoaded].
  int? _openMark;
  bool _snapshotLoaded = false;

  /// The newest message shown so far; null until the history is read.
  int? _newestId;

  /// The message that just arrived or was sent, for the frame that first
  /// builds it (app-ui: Bouncy Balls motion).
  int? _freshId;

  void _noteNewest(List<ChatItem> items) {
    if (!_model.historyLoaded) return;
    var newest = 0;
    for (final item in items) {
      if (item is MessageItem && item.message.id > newest) {
        newest = item.message.id;
      }
    }
    final before = _newestId;
    if (before != null && newest <= before) return;
    _newestId = newest;
    if (before == null) return;
    _freshId = newest;
    WidgetsBinding.instance.addPostFrameCallback((_) => _freshId = null);
  }

  /// Whether the open-time scroll (to the first unread message, else the
  /// bottom) has run.
  bool _openPositioned = false;

  /// Whether the list is at (or near) the newest message: the
  /// scroll-to-bottom button shows only when it is not.
  bool _atBottom = true;

  /// How far from offset 0 (the newest message, the list is reversed) still
  /// counts as "at the bottom".
  static const _bottomThreshold = 80.0;

  @override
  void initState() {
    super.initState();
    OpenChats.add(_model.chatId);
    _model.ensureLoaded();
    _loadSnapshot();
    _loadMuted();
    _loadGamesOff();
    _muteSub = widget.core.events.listen((event) {
      if (event is CoreEvent_MutePrefsChanged) _loadMuted();
      if (event is CoreEvent_ProfileChanged) _loadGamesOff();
      if (event case CoreEvent_SendStatus(:final id, :final status)) {
        _onDeleteStatus(id, status);
      }
    });
    _scroll.addListener(_onScroll);
  }

  /// Reads whether this conversation is muted, for the menu's label
  /// (notification-prefs: Mute a conversation).
  Future<void> _loadMuted() async {
    try {
      final chats = await widget.core.chats();
      bool? muted;
      for (final c in chats) {
        if (c.chatId == _model.chatId) {
          muted = c.muted;
          break;
        }
      }
      if (mounted && muted != null && muted != _muted) {
        setState(() => _muted = muted!);
      }
    } on Object {
      // The label falls back to "Mute"; not critical.
    }
  }

  /// no-games: Games are hidden from an opted-out user, and Others' devices do
  /// not invite an opted-out member.
  Future<void> _loadGamesOff() async {
    try {
      final offered =
          await widget.core.gameOffered(GameName.pipopipette) &&
          (!_model.isChannel || await widget.core.channelGamesOffered());
      final off = !offered || !await widget.core.plays(GameName.pipopipette);
      final peer = _model.peer;
      final peerOff =
          peer != null &&
          !await widget.core.userPlays(peer, GameName.pipopipette);
      final vyrdsOff =
          _model.isChannel ||
          !await widget.core.gameOffered(GameName.vyrds) ||
          !await widget.core.plays(GameName.vyrds);
      final peerVyrdsOff =
          peer != null && !await widget.core.userPlays(peer, GameName.vyrds);
      if (mounted &&
          (off != _gamesOff ||
              peerOff != _peerGamesOff ||
              vyrdsOff != _vyrdsOff ||
              peerVyrdsOff != _peerVyrdsOff)) {
        setState(() {
          _gamesOff = off;
          _peerGamesOff = peerOff;
          _vyrdsOff = vyrdsOff;
          _peerVyrdsOff = peerVyrdsOff;
        });
      }
      if (mounted) _vyrds.on = !vyrdsOff;
    } on Object {
      // Not readable yet: games stay shown.
    }
  }

  /// Reads the read mark once, before [_markRead] advances it, so the
  /// divider pins to where the user was (app-ui: Unread divider).
  Future<void> _loadSnapshot() async {
    int mark;
    try {
      mark = await widget.core.chatReadMark(_model.chatId);
    } on Object {
      mark = 0;
    }
    if (!mounted) return;
    setState(() {
      _openMark = mark;
      _snapshotLoaded = true;
    });
  }

  void _onScroll() {
    if (!_scroll.hasClients) return;
    final atBottom = _scroll.offset <= _bottomThreshold;
    if (atBottom != _atBottom) setState(() => _atBottom = atBottom);
  }

  void _toBottom() => _scroll.animateTo(
    0,
    duration: const Duration(milliseconds: 250),
    curve: Curves.easeOut,
  );

  /// On open, lands on the first unread message (else stays at the bottom),
  /// once the read mark and the history are both loaded.
  void _positionOnOpen(int? firstUnreadId, List<ChatItem> items) {
    if (_openPositioned || !_snapshotLoaded) return;
    if (!items.any((item) => item is MessageItem)) return;
    _openPositioned = true;
    if (firstUnreadId != null) _jumpTo(firstUnreadId);
  }

  /// The chat list's unread mark follows what this screen showed while the
  /// app is in the foreground.
  void _markRead(List<ChatItem> items) {
    // Hold off until the divider has snapshotted the old mark (app-ui:
    // Unread divider), so reading it always wins the race with this write.
    if (!_snapshotLoaded) return;
    final last = items.whereType<MessageItem>().lastOrNull?.message.id;
    if (last == null || last == _readUpTo) return;
    final state = WidgetsBinding.instance.lifecycleState;
    if (state != null && state != AppLifecycleState.resumed) return;
    _readUpTo = last;
    _model.markRead();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final voice = VoiceScope.of(context);
    final playback = _playback ??= VoicePlayback(voice.newPlayer);
    _stickerSound ??= StickerSound(voice.newMixingPlayer, voice: playback);
  }

  @override
  void dispose() {
    OpenChats.remove(_model.chatId);
    _muteSub?.cancel();
    _scroll.removeListener(_onScroll);
    _scroll.dispose();
    _stickerSound?.dispose();
    _playback?.dispose();
    _vyrds.dispose();
    super.dispose();
  }

  /// notification-prefs: Mute a conversation. Toggles this conversation's mute
  /// from the overflow menu.
  Future<void> _toggleMuted() async {
    try {
      await widget.core.setConversationMuted(_model.chatId, !_muted);
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(typedSnackBar(errorText(error)));
      }
    }
  }

  String _name(Object user) => _model.names.of(user as UserRef);

  final GlobalKey _sendKey = GlobalKey();

  GlobalKey _tileKey(int id) => _tiles.putIfAbsent(id, GlobalKey.new);

  /// Draws the "New messages" divider above [tile] when [id] is the first
  /// unread message (app-ui: Unread divider).
  /// Whether [b], right after [a], joins [a]'s run of one sender's messages
  /// (app-ui: Compact message runs). A notice, a report, or the new-messages
  /// divider ends a run.
  bool _joins(ChatItem a, ChatItem b, int? dividerBeforeId) {
    if (a is! MessageItem || b is! MessageItem) return false;
    if (b.message.id == dividerBeforeId) return false;
    // A day separator ends a run too, so the earlier day's last message keeps
    // its time.
    if (_dayStarts.containsKey(b.message.id)) return false;
    if (_reportText(a.message) != null || _reportText(b.message) != null) {
      return false;
    }
    return sameRun(a.message, b.message);
  }

  bool _startsRun(List<ChatItem> items, int at, int? dividerBeforeId) =>
      at == 0 || !_joins(items[at - 1], items[at], dividerBeforeId);

  bool _endsRun(List<ChatItem> items, int at, int? dividerBeforeId) =>
      at == items.length - 1 ||
      !_joins(items[at], items[at + 1], dividerBeforeId);

  /// The messages that open a calendar day, by id, with that day's label
  /// (app-shell: Conversation day separators). Set on every build, before the
  /// run checks read it.
  Map<int, String> _dayStarts = const {};

  /// The label of each day's first message: "Today", "Yesterday", a weekday or
  /// the date, from the same rule as the chats list's times. A message with no
  /// time has no say; notices carry none.
  Map<int, String> _dayLabels(List<ChatItem> items) {
    final starts = <int, String>{};
    DateTime? previous;
    for (final item in items) {
      if (item is! MessageItem) continue;
      final message = item.message;
      final ms = messageTimeMs(message);
      if (ms == null) continue;
      final when = DateTime.fromMillisecondsSinceEpoch(ms);
      if (previous == null || !sameDay(previous, when)) {
        starts[message.id] = dayLabel(context, ms);
      }
      previous = when;
    }
    return starts;
  }

  /// [tile] under what may sit above it: its day's separator, then the "New
  /// messages" divider (app-ui: Unread divider).
  Widget _withDivider(int id, int? dividerBeforeId, Widget tile) {
    final day = _dayStarts[id];
    if (day == null && id != dividerBeforeId) return tile;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (day != null) _DaySeparator(day, key: ValueKey('day-separator-$id')),
        if (id == dividerBeforeId) const _NewMessagesDivider(),
        tile,
      ],
    );
  }

  /// Whether [item] may share a box with its run's other texts
  /// (app-ui: One box for texts in a row): a text or the trace of a deleted
  /// message. A mention of this user keeps a box of its own, in the mention
  /// colour.
  bool _joinable(ChatItem item) =>
      item is MessageItem &&
      !item.message.mentionsMe &&
      switch (item.message.body) {
        ChatBody_Text() || ChatBody_Deleted() => true,
        _ => false,
      };

  /// The list's rows, oldest first, as the first and last of the [items] each
  /// one shows: a row per item, or one for the texts that share a box.
  List<(int, int)> _rows(List<ChatItem> items, int? dividerBeforeId) {
    final joins = context.arcade.joinsTexts;
    final rows = <(int, int)>[];
    for (var at = 0; at < items.length; at++) {
      final (from, to) = rows.lastOrNull ?? (0, -1);
      if (joins &&
          at > 0 &&
          at - from < maxJoinedTexts &&
          _joinable(items[to]) &&
          _joinable(items[at]) &&
          _joins(items[to], items[at], dividerBeforeId)) {
        rows.last = (from, at);
      } else {
        rows.add((at, at));
      }
    }
    return rows;
  }

  Widget _row(List<ChatItem> items, (int, int) row, int? dividerBeforeId) {
    final (from, to) = row;
    return switch (items[from]) {
      MessageItem(:final message) => _withDivider(
        message.id,
        dividerBeforeId,
        from == to
            ? _tile(items, from, dividerBeforeId)
            : JoinedTexts(
                id: message.id,
                own: message.ownUser,
                firstInRun: _startsRun(items, from, dividerBeforeId),
                lastInRun: _endsRun(items, to, dividerBeforeId),
                children: [
                  for (var at = from; at <= to; at++)
                    _tile(items, at, dividerBeforeId, joined: true),
                ],
              ),
      ),
      NoticeItem(:final notice) => NoticeTile(
        notice: notice,
        text: noticeText(context, notice, _name),
        onAccept: notice is KeyChangedNotice && !notice.acknowledged
            ? () => _retrust(notice.user)
            : null,
      ),
    };
  }

  /// The message at [at].
  Widget _tile(
    List<ChatItem> items,
    int at,
    int? dividerBeforeId, {
    bool joined = false,
  }) {
    final message = (items[at] as MessageItem).message;
    final report = _reportText(message);
    final fresh = message.id == _freshId;
    return KeyedSubtree(
      key: _tileKey(message.id),
      child: report != null
          ? ReportTile(core: widget.core, text: report)
          : PowerBall(
              fresh: fresh && message.outgoing,
              button: _sendKey,
              child: MessageSlide(
                fresh: fresh && !message.outgoing,
                child: BubbleBounce(
                  fresh: fresh,
                  own: message.ownUser,
                  child: MessageTile(
                    key: ValueKey('message-${message.id}'),
                    message: message,
                    sender: _model.names.of(message.sender),
                    showSender: _model.peer == null,
                    firstInRun: _startsRun(items, at, dividerBeforeId),
                    lastInRun: _endsRun(items, at, dividerBeforeId),
                    joined: joined,
                    mentionLabel: _mentionLabel,
                    onMention: _openMention,
                    me: widget.core.user.value,
                    replyTo: switch (message.reply) {
                      final ReplyQuote r => _model.names.of(r.to),
                      null => null,
                    },
                    core: widget.core,
                    onResendImage: () => _resendImage(message),
                    onResendAudio: () => _resendAudio(message),
                    onResendVideo: () => _resendVideo(message),
                    onRetryText: () => _retryText(message),
                    playback: _playback,
                    stickerSound: _stickerSound,
                    onReply: widget.core.removed.value || isRefereeCard(message)
                        ? null
                        : () => _startReply(message),
                    onCopy: _copyText(message) != null
                        ? () => _copyMessage(message)
                        : null,
                    onForward: _forwardText(message) != null || _hasMedia(message)
                        ? (context) => _forwardMessage(context, message)
                        : null,
                    onSave: switch (GalleryScope.of(context)) {
                      final gallery? when _hasMedia(message) =>
                        (context) => _saveMedia(context, gallery, message),
                      _ => null,
                    },
                    onReact: _canReact(message)
                        ? (pose) => _react(message, pose)
                        : null,
                    reactorName: _model.names.of,
                    onDelete: _canDelete(message, _model.peer == null)
                        ? () => _deleteMessage(message)
                        : null,
                    onReport: _canModerate(message)
                        ? () => _reportMessage(message)
                        : null,
                    onBlock: _canModerate(message)
                        ? () => _blockUser(message.sender)
                        : null,
                    onSaveSticker:
                        (!message.outgoing &&
                            message.body is ChatBody_Image &&
                            StickerLibraryScope.maybeOf(context) != null)
                        ? () => _saveReceivedSticker(message)
                        : null,
                    onQuoteTap: switch (message.reply) {
                      final ReplyQuote r => () => _openOriginal(r),
                      null => null,
                    },
                  ),
                ),
              ),
            ),
    );
  }

  String? _mentionLabel(MentionTarget target) => switch (target) {
    MentionTarget_User(:final user) => _model.names.short(user),
    MentionTarget_Everyone() => everyoneLabel,
    MentionTarget_Channel(:final channelId) => _model.channels[channelId]?.name,
  };

  /// Opens what a tapped mention names (app-ui: Names in messages open what
  /// they name); this channel's own name is already open.
  Future<void> _openMention(MentionTarget target) async {
    switch (target) {
      case MentionTarget_User(:final user):
        await openUser(context, widget.core, user, _model.names.short(user));
      case MentionTarget_Channel(:final channelId):
        final channel = _model.channels[channelId];
        if (channel == null || channel.chatId == _model.chatId) return;
        await openChannel(context, widget.core, channel.chatId);
      case MentionTarget_Everyone():
        break;
    }
  }

  /// The picker's choices: the other members, everyone (not in a DM), the
  /// server's members who are not in this chat, then the channels.
  List<MentionChoice> _choices() {
    final me = widget.core.user.value;
    return [
      for (final user in _model.memberUsers)
        if (me == null ||
            user.username != me.username ||
            user.serverId != me.serverId)
          MentionChoice.user(
            user,
            _model.names.short(user),
            _model.names.of(user),
          ),
      // `@everyone` means everyone in this chat: the lobby or a named group
      // (a DM has just the two).
      if (_model.isMain || _model.isGroup) const MentionChoice.everyone(),
      for (final user in _model.outsiders)
        MentionChoice.user(user, _model.names.short(user), notInChatText),
      for (final channel in _model.channels.values)
        if (!channel.archived) MentionChoice.channel(channel),
    ];
  }

  void _startReply(ChatMessage message) {
    final body = message.body;
    setState(
      () => _reply = ReplyDraft(
        id: message.id,
        name: message.ownUser ? 'yourself' : _model.names.of(message.sender),
        quote: switch (body) {
          ChatBody_Text(:final text) => text,
          ChatBody_Image(:final image) =>
            image.caption ?? (image.card == null ? pictureQuote : cardQuote),
          ChatBody_Audio() => voiceQuote,
          ChatBody_Video(:final video) => video.caption ?? videoQuote,
          _ => unsupportedText,
        },
        // So the reply bar previews a voice, picture or video original correctly
        // (message-content: Reply quote describes the original's kind).
        kind: switch (body) {
          ChatBody_Image() => ReplyKind.image,
          ChatBody_Audio() => ReplyKind.audio,
          ChatBody_Video() => ReplyKind.video,
          _ => ReplyKind.text,
        },
        durationMs: switch (body) {
          ChatBody_Audio(:final audio) => audio.durationMs,
          _ => 0,
        },
        thumbhash: switch (body) {
          ChatBody_Image(:final image) => image.thumbhash,
          _ => const [],
        },
      ),
    );
  }

  /// The text Copy puts on the clipboard for [message], or null when it has no
  /// text to copy (message-actions: Copy a message): a text body, or an image or
  /// video with a non-empty caption. Media-only messages, tombstones and
  /// unsupported bodies have none.
  String? _copyText(ChatMessage message) {
    final body = message.body;
    final text = switch (body) {
      ChatBody_Text(:final text) => text,
      ChatBody_Image(:final image) => image.caption,
      ChatBody_Video(:final video) => video.caption,
      _ => null,
    };
    return (text != null && text.isNotEmpty) ? text : null;
  }

  /// The text Forward sends, or null when [message] is not a text.
  String? _forwardText(ChatMessage message) {
    final body = message.body;
    return body is ChatBody_Text && body.text.isNotEmpty ? body.text : null;
  }

  /// Whether [message] is a photo, sticker or video that can still be had: a
  /// card stays in its channel, and expired media is gone (app-ui: Save a photo
  /// or video; Forward a message).
  static bool _hasMedia(ChatMessage message) => switch (message.body) {
    ChatBody_Image(:final image) =>
      image.card == null && image.state != MediaStatus.expired,
    ChatBody_Video(:final video) => video.state != MediaStatus.expired,
    _ => false,
  };

  /// Copies [message]'s text to the clipboard and confirms (message-actions:
  /// Copy a message). Nothing leaves the device.
  Future<void> _copyMessage(ChatMessage message) async {
    final text = _copyText(message);
    if (text == null) return;
    final messenger = ScaffoldMessenger.of(context);
    await Clipboard.setData(ClipboardData(text: text));
    messenger.showSnackBar(const SnackBar(content: Text('Copied')));
  }

  /// Forwards [message]'s text, photo or video into a chat the user picks over
  /// [context] (app-ui: Forward a message): a new standalone message, carrying
  /// neither the original's mentions nor its reply quote.
  Future<void> _forwardMessage(
    BuildContext context,
    ChatMessage message,
  ) async {
    final text = _forwardText(message);
    final messenger = ScaffoldMessenger.of(context);
    final target = await ForwardPicker.pick(
      context,
      widget.core,
      excludeChatId: _model.chatId,
    );
    if (target == null) return;
    try {
      if (text == null) {
        _tellDownloading(messenger, message);
        await widget.core.forwardMedia(message.id, target.chatId);
      } else if (target.chatId == 0) {
        await widget.core.sendText(text);
      } else {
        await widget.core.sendMessageIn(target.chatId, text);
      }
      messenger
        ..hideCurrentSnackBar()
        ..showSnackBar(typedSnackBar('Forwarded to ${target.title}'));
    } catch (error) {
      messenger
        ..hideCurrentSnackBar()
        ..showSnackBar(typedSnackBar(errorText(error)));
    }
    await _refreshMedia(message);
  }

  /// Saves [message]'s photo or video to the phone's gallery (app-ui: Save a
  /// photo or video), downloading it first when it is not on this device.
  Future<void> _saveMedia(
    BuildContext context,
    PhoneGallery gallery,
    ChatMessage message,
  ) async {
    final messenger = ScaffoldMessenger.of(context);
    final saved = savesStill(message, widget.core)
        ? savedStillText
        : savedToGalleryText;
    _tellDownloading(messenger, message);
    try {
      await saveAndTell(messenger, gallery, () async {
        if (message.body is ChatBody_Video) {
          await gallery.saveVideo(await widget.core.downloadVideo(message.id));
        } else {
          final image = await widget.core.galleryImage(message.id);
          await gallery.saveImage(image.bytes, png: image.png);
        }
      }, saved: saved);
    } catch (error) {
      messenger
        ..hideCurrentSnackBar()
        ..showSnackBar(typedSnackBar(errorText(error)));
    }
    await _refreshMedia(message);
  }

  /// Whether [message]'s photo or video is not on this device yet.
  bool _awaitsDownload(ChatMessage message) => switch (message.body) {
    ChatBody_Image(:final image) => image.state != MediaStatus.available,
    ChatBody_Video(:final video) => video.state != MediaStatus.available,
    _ => false,
  };

  /// Says that [message]'s photo or video is on its way, when it has to be
  /// downloaded before it can be forwarded or saved.
  void _tellDownloading(ScaffoldMessengerState messenger, ChatMessage message) {
    if (!_awaitsDownload(message)) return;
    messenger.showSnackBar(const SnackBar(content: Text('Downloading…')));
  }

  /// Shows [message] as the core now has it: downloaded, or expired.
  Future<void> _refreshMedia(ChatMessage message) async {
    if (mounted && _awaitsDownload(message)) await _model.refresh();
  }

  /// Saves what the chat's camera just took when the user turned that on
  /// (app-ui: Save camera photos and videos). A failure is said and never stops
  /// the photo or video from being sent.
  Future<void> _keepTaken(
    Future<void> Function(PhoneGallery gallery) save,
  ) async {
    final gallery = GalleryScope.of(context);
    if (gallery == null || !await gallery.savesCamera() || !mounted) return;
    final messenger = ScaffoldMessenger.of(context);
    try {
      await save(gallery);
    } on GalleryDenied {
      tellDenied(messenger, gallery);
    } on Exception {
      messenger.showSnackBar(const SnackBar(content: Text(galleryFailedText)));
    }
  }

  /// Takes a photo with the camera for the compose tray.
  Future<Uint8List?> _takePhoto() async {
    final photo = await PicturePickerScope.of(context).capture();
    if (photo != null && mounted) {
      await _keepTaken(
        (gallery) => gallery.saveImage(photo, png: photo.firstOrNull == 0x89),
      );
    }
    return photo;
  }

  Future<void> _send(String text, List<MentionSpan> mentions) async {
    await _model.send(text, mentions: mentions, replyTo: _reply?.id);
    if (mounted) setState(() => _reply = null);
  }

  Future<NewCardResult?> _newCard([CardStart? start]) => showNewCard(
    context,
    widget.core,
    title: _model.title,
    send: _model.sendCard,
    link: start?.link,
    note: start?.note,
  );

  Future<void> _sendImage(
    Uint8List picked,
    String? caption,
    List<MentionSpan> mentions,
  ) async {
    await _model.sendImage(picked, caption: caption, mentions: mentions);
    // Picking a picture keeps the reply pending; sending it consumes the reply.
    if (mounted) setState(() => _reply = null);
  }

  Future<void> _sendSticker(Cutout cutout) => _model.sendSticker(cutout);

  /// vyrds-games: One "Game" entry. The games this chat offers, each with why it
  /// cannot be started now, if so.
  Map<GameName, String?> _startable(String peerName) => {
    if (!_gamesOff)
      GameName.pipopipette: _peerGamesOff ? '$peerName has games off' : null,
    if (!_vyrdsOff)
      GameName.vyrds: _peerVyrdsOff
          ? '$peerName has not turned Vyrds on'
          : null,
  };

  /// Asks which game to start where the chat offers more than one.
  Future<void> _chooseGame(Map<GameName, String?> games) async {
    final game = games.length == 1
        ? games.keys.single
        : await showGamePicker(context, games);
    if (!mounted) return;
    switch (game) {
      case GameName.pipopipette:
        await _startGame();
      case GameName.vyrds:
        await _startVyrds();
      case null:
    }
  }

  /// la-pipopipette: the "new game" entry point. Opens the setup dialog, then
  /// starts the game through the core in this conversation (a DM, named group,
  /// the lobby or a channel, which has open seats only); the core plays it in the chat's hidden game group and it shows
  /// here. Owned here so the composer stays free of game UI.
  Future<void> _startGame() async {
    final me = widget.core.user.value;
    final peer = _model.peer;
    final everyone = _model.isChannel
        ? const <UserRef>[]
        : peer != null
        ? [peer]
        : [
            for (final user in _model.memberUsers)
              if (me == null ||
                  user.username != me.username ||
                  user.serverId != me.serverId)
                user,
          ];
    // no-games: the picker leaves out members who do not play Pipopipette.
    final candidates = <UserRef>[];
    for (final user in everyone) {
      bool off;
      try {
        off = !await widget.core.userPlays(user, GameName.pipopipette);
      } on Object {
        off = false;
      }
      if (!off) candidates.add(user);
    }
    final boardMax = await widget.core.gameBoardMax();
    if (!mounted) return;
    final choice = await showNewGameDialog(
      context,
      candidates: candidates,
      names: _model.names,
      isDm: peer != null,
      isLobby: _model.isMain,
      isChannel: _model.isChannel,
      maxBoxRows: boardMax.boxRows,
      maxBoxCols: boardMax.boxCols,
    );
    if (choice == null || !mounted) return;
    final messenger = ScaffoldMessenger.of(context);
    try {
      await widget.core.startGame(
        _model.chatId,
        choice.boxRows,
        choice.boxCols,
        choice.invitees,
        choice.openSeats,
        choice.moveTimeoutMs,
      );
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// vyrds-games: Only Vyrds players are offered and invited. The "Vyrds"
  /// entry point: in a DM the game starts with the peer; in a group or the
  /// lobby the picker offers the members who play Vyrds.
  Future<void> _startVyrds() async {
    final messenger = ScaffoldMessenger.of(context);
    final me = widget.core.user.value;
    final peer = _model.peer;
    List<UserRef>? invitees;
    if (peer != null) {
      invitees = [peer];
    } else {
      final candidates = <UserRef>[];
      for (final user in _model.memberUsers) {
        if (me != null &&
            user.username == me.username &&
            user.serverId == me.serverId) {
          continue;
        }
        try {
          if (await widget.core.userPlays(user, GameName.vyrds)) {
            candidates.add(user);
          }
        } on Object {
          // Not readable: left out, as a member who does not play.
        }
      }
      if (!mounted) return;
      invitees = await showNewVyrdsDialog(
        context,
        candidates: candidates,
        names: _model.names,
      );
    }
    if (invitees == null) return;
    try {
      await widget.core.startVyrdsGame(_model.chatId, invitees);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _sendAudio(Uint8List wav, {int? replyTo}) async {
    await _model.sendAudio(wav, replyTo: replyTo);
    if (mounted) setState(() => _reply = null);
  }

  Future<void> _resendAudio(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.resendAudio(message.id);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _resendImage(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.resendImage(message.id);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// The deletes queued from this screen that the server has not answered.
  final Set<int> _deletes = {};

  /// Says when the server refused a delete, whose message stays (app-ui: An
  /// unsent message always offers Delete).
  void _onDeleteStatus(int id, SendState status) {
    switch (status) {
      case SendState_Accepted():
        _deletes.remove(id);
      case SendState_Failed(:final reason):
        if (_deletes.remove(id) && mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            typedSnackBar('Not deleted: ${failureReason(reason)}'),
          );
        }
      case SendState_Sending() || SendState_OutOfSync():
        break;
    }
  }

  Future<void> _deleteMessage(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      final queued = await _model.deleteMessage(message.id);
      if (queued != message.id) _deletes.add(queued);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _react(ChatMessage message, ReactionPose pose) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.react(message.id, pose);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// no-games: Each game has its own switch. Whether [message] is the entry
  /// of a game this user does not play, which the chat leaves out.
  bool _gameHidden(ChatMessage message) => switch (message.body) {
    ChatBody_Game(:final game) =>
      game == GameName.vyrds ? _vyrdsOff : _gamesOff,
    _ => false,
  };

  /// Whether [message] can be reacted to (pet-reactions: React with a pet
  /// pose); the core checks it again.
  bool _canReact(ChatMessage message) =>
      !widget.core.removed.value &&
      !_model.closed &&
      message.acceptedAtMs != null &&
      message.body is! ChatBody_Game &&
      message.body is! ChatBody_Deleted &&
      message.body is! ChatBody_Unsupported;

  /// Whether Report and Block are offered on [message] (moderation: Report a
  /// message; Block a user): only on another user's real message, never on an
  /// own message, a tombstone, or a report block itself.
  bool _canModerate(ChatMessage message) =>
      !message.ownUser &&
      !isRefereeCard(message) &&
      message.body is! ChatBody_Deleted &&
      _reportText(message) == null;

  /// The report `Content.Text` of [message] if it is a report DM (moderation:
  /// The admin sees reports), else `null`; only a text body can be a report.
  String? _reportText(ChatMessage message) {
    final body = message.body;
    return body is ChatBody_Text && isReportText(body.text) ? body.text : null;
  }

  /// Reports [message] to the admin after asking for a short reason (moderation:
  /// Report a message; app-ui: Report a message or a user).
  Future<void> _reportMessage(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    final reason = await askReportReason(context);
    if (reason == null) return;
    try {
      await _model.report(message.id, reason);
      messenger.showSnackBar(const SnackBar(content: Text('Report sent')));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// Saves a received image to the user's sticker library through the core
  /// (sticker-library: Save a sticker). The saved copy outlives the message;
  /// a full library is reported and nothing is saved.
  Future<void> _saveReceivedSticker(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    final library = StickerLibraryScope.maybeOf(context);
    if (library == null) return;
    try {
      await library.saveReceived(message.id);
      messenger.showSnackBar(
        const SnackBar(content: Text('Saved to your stickers')),
      );
    } on StickerSaveException catch (e) {
      final text = e.reason == StickerSaveError.full
          ? 'Your sticker library is full'
          : 'That image could not be saved as a sticker';
      messenger.showSnackBar(SnackBar(content: Text(text)));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// Blocks [user] after a confirm that it hides them on this device only
  /// (moderation: Block a user; app-ui: Block and unblock a user).
  Future<void> _blockUser(UserRef user) async {
    final messenger = ScaffoldMessenger.of(context);
    final name = _model.names.of(user);
    if (!await confirmBlock(context, name)) return;
    try {
      await _model.block(user);
      messenger.showSnackBar(typedSnackBar('Blocked $name'));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// Shows the Record / gallery sub-sheet and returns the normalized clips for
  /// the compose tray (app-ui: Send a video; Compose tray). Owned here so the
  /// composer stays free of the camera, picker and plugin; the native normalize
  /// (the ~5 s step the tray shows a "processing video…" state for) runs here.
  Future<List<NormalizedVideo>> _pickVideos() async {
    final source = VideoScope.of(context);
    final choice = await showModalBottomSheet<String>(
      context: context,
      builder: (sheet) => SafeArea(
        child: Column(
          key: const Key('video-source-sheet'),
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              key: const Key('video-record'),
              leading: const Icon(Icons.videocam),
              title: const Text('Record'),
              onTap: () => Navigator.of(sheet).pop('record'),
            ),
            ListTile(
              key: const Key('video-gallery'),
              leading: const Icon(Icons.video_library_outlined),
              title: const Text('Choose from gallery'),
              onTap: () => Navigator.of(sheet).pop('gallery'),
            ),
          ],
        ),
      ),
    );
    if (choice == null) return const [];
    // Recording makes one clip; the gallery can pick several. Each is normalized
    // before it lands in the tray. Errors propagate to the composer, which shows
    // them (app-ui: Compose tray).
    return choice == 'record'
        ? [
            await source.record(
              onTaken: (path) =>
                  _keepTaken((gallery) => gallery.saveVideo(path)),
            ),
          ].whereType<NormalizedVideo>().toList()
        : await source.pickMultiple();
  }

  /// Sends one staged video with an optional caption and its mentions (app-ui:
  /// Compose tray). The reply bar goes once a staged item is sent, as for a text
  /// or image send.
  Future<void> _sendStagedVideo(
    NormalizedVideo clip,
    String? caption,
    List<MentionSpan> mentions,
  ) async {
    await _model.sendVideo(
      clip.mp4,
      durationMs: clip.durationMs,
      width: clip.width,
      height: clip.height,
      firstFrameRgba: clip.firstFrameRgba,
      frameWidth: clip.frameWidth,
      frameHeight: clip.frameHeight,
      caption: caption,
      mentions: mentions,
    );
    if (mounted) setState(() => _reply = null);
  }

  /// Whether this device may delete [message] (message-deletion: Who may
  /// delete): an admin in the lobby or a named group (`isGroup`), or the user's
  /// own message in a DM. Never a tombstone, and never once this device is
  /// removed.
  /// Whether [message] is the user's own message the server never accepted —
  /// still sending, failed, or out of sync. Its sender may always clear such a
  /// message (cancel-send + remove) in any chat, the lobby and named groups
  /// included (message-deletion: a sender clears their own unsent message).
  static bool _isUnsent(ChatMessage message) =>
      message.outgoing &&
      switch (message.status) {
        SendState_Sending() ||
        SendState_Failed() ||
        SendState_OutOfSync() => true,
        _ => false,
      };

  bool _canDelete(ChatMessage message, bool isGroup) {
    // Asked before any other rule, so no message the server never accepted can
    // get stuck, a failed tombstone included (app-ui: An unsent message always
    // offers Delete).
    if (_isUnsent(message)) return true;
    if (widget.core.removed.value ||
        message.body is ChatBody_Deleted ||
        isRefereeCard(message)) {
      return false;
    }
    return isGroup ? _model.admin : message.ownUser;
  }

  /// Re-trusts [user]; the owner's changed key only after comparing their safety
  /// number (invite-proof: A new device checks who let it in).
  Future<void> _retrust(UserRef user) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.retrust(user);
    } on CoreError catch (error) {
      if (error.kind != CoreErrorKind.notProven || !mounted) {
        messenger.showSnackBar(typedSnackBar(errorText(error)));
        return;
      }
      final same = await compareSafetyNumber(
        context,
        widget.core,
        user,
        _model.names.short(user),
      );
      if (same) await _model.retrust(user);
    }
  }

  Future<void> _dismissComingBack() async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.dismissComingBack();
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _retryText(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.retryText(message);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _resendVideo(ChatMessage message) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await _model.resendVideo(message.id);
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// Whether the tile of message [id] is at least partly inside the list's
  /// viewport.
  bool _onScreen(int id) {
    final tile = _tiles[id]?.currentContext?.findRenderObject();
    final list = _list.currentContext?.findRenderObject();
    if (tile is! RenderBox || list is! RenderBox) return false;
    if (!tile.attached || !list.attached || !tile.hasSize) return false;
    final top = tile.localToGlobal(Offset.zero);
    final rect = top & tile.size;
    final view = list.localToGlobal(Offset.zero) & list.size;
    return rect.overlaps(view);
  }

  /// Marks every unseen mention on screen seen, while the app is in the
  /// foreground (app-ui: Mentions of me).
  void _checkSeen() {
    _checkQueued = false;
    if (!mounted || _jumping) return;
    final state = WidgetsBinding.instance.lifecycleState;
    if (state != null && state != AppLifecycleState.resumed) return;
    for (final id in List.of(_model.unseenMentions)) {
      if (_onScreen(id)) _model.markSeen(id);
    }
  }

  void _queueCheck() {
    if (_checkQueued) return;
    _checkQueued = true;
    WidgetsBinding.instance.addPostFrameCallback((_) => _checkSeen());
  }

  /// Scrolls until message [id]'s tile is built, then brings it into view.
  /// False if it is not among the loaded messages.
  Future<bool> _jumpTo(int id) async {
    _jumping = true;
    try {
      return await _scrollTo(id);
    } finally {
      _jumping = false;
      _queueCheck();
    }
  }

  Future<bool> _scrollTo(int id) async {
    final loaded = _model.items.any(
      (item) => item is MessageItem && item.message.id == id,
    );
    if (!loaded || !_scroll.hasClients) return false;
    // Newest first is offset 0 (the list is reversed): walk towards older
    // messages a screen at a time until the tile exists.
    if (_tiles[id]?.currentContext == null) _scroll.jumpTo(0);
    for (var step = 0; step < 200; step++) {
      final context = _tiles[id]?.currentContext;
      if (context != null && context.mounted) {
        await Scrollable.ensureVisible(context, alignment: 0.5);
        return true;
      }
      final position = _scroll.position;
      if (position.pixels >= position.maxScrollExtent) return false;
      _scroll.jumpTo(
        (position.pixels + position.viewportDimension * 0.8).clamp(
          0,
          position.maxScrollExtent,
        ),
      );
      await WidgetsBinding.instance.endOfFrame;
      if (!mounted) return false;
    }
    return false;
  }

  Future<void> _openOriginal(ReplyQuote reply) async {
    final id = reply.originalId;
    final found = id != null && await _jumpTo(id);
    if (!found && mounted) {
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(const SnackBar(content: Text(originalMissingText)));
    }
  }

  /// The badge: jump to the oldest unseen mention and count it seen.
  Future<void> _nextMention() async {
    final unseen = _model.unseenMentions;
    if (unseen.isEmpty) return;
    final id = unseen.first;
    await _model.markSeen(id);
    await _jumpTo(id);
  }

  Widget _mentionBadge() {
    final count = _model.unseenMentions.length;
    if (count == 0) return const SizedBox.shrink();
    return IconButton(
      key: const Key('mention-badge'),
      tooltip: count == 1 ? '1 unseen mention' : '$count unseen mentions',
      onPressed: _nextMention,
      icon: Badge(
        label: CountText(count),
        child: const Icon(Icons.alternate_email),
      ),
    );
  }

  /// Back (the route's own), the avatar, the title, the connection indicator
  /// and the screen's [actions]. No subtitle: the member and device details
  /// live on the member profile (app-shell: Conversation screen).
  AppBar _appBar({
    required String title,
    required Widget avatar,
    required List<Widget> actions,
  }) => pageBar(
    titleSpacing: 0,
    title: Row(
      children: [
        avatar,
        const SizedBox(width: 12),
        Expanded(child: ShrinkingTitle(title)),
      ],
    ),
    actions: [
      ConnectionIndicator(core: widget.core),
      ...actions,
    ],
  );

  @override
  Widget build(BuildContext context) => VyrdsGamesScope(
    games: _vyrds,
    child: ListenableBuilder(
    listenable: _model,
    builder: (context, _) {
      final items = _gamesOff || _vyrdsOff
          ? [
              for (final item in _model.items)
                if (item is! MessageItem || !_gameHidden(item.message)) item,
            ]
          : _model.items;
      final peer = _model.peer;
      final peerName = peer == null ? '' : _model.names.short(peer);
      final games = _startable(peerName);
      // The unread divider pins to the read mark as it was on open: the
      // first received message past it is the first unread; the divider sits
      // above it unless it is the oldest message shown (app-ui: Unread
      // divider).
      final snapshot = _openMark;
      int? firstUnreadId;
      int? dividerBeforeId;
      if (snapshot != null) {
        var sawMessage = false;
        for (final item in items) {
          if (item is! MessageItem) continue;
          final message = item.message;
          if (!message.ownUser &&
              !isRefereeCard(message) &&
              message.id > snapshot) {
            firstUnreadId = message.id;
            if (sawMessage) dividerBeforeId = message.id;
            break;
          }
          sawMessage = true;
        }
      }
      _dayStarts = _dayLabels(items);
      final rows = _rows(items, dividerBeforeId);
      _noteNewest(items);
      _queueCheck();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _positionOnOpen(firstUnreadId, items);
        _markRead(items);
      });
      return Scaffold(
        // The fire burns behind the messages only.
        backgroundColor: context.arcade.cabinet ? context.arcade.bg : null,
        appBar: _appBar(
          title: peer == null ? _model.title : peerName,
          // manual-presence: Presence indicator on avatars. A DM header shows
          // the peer's presence dot; the lobby and named groups show none.
          avatar: PresenceAvatar(
            key: const Key('conversation-avatar'),
            core: widget.core,
            user: peer,
            name: peer == null ? _model.title : peerName,
            seed: peer?.username ?? 'group-${_model.chatId}',
            radius: context.arcade.bouncy ? 16 : 18,
            // The lobby carries the groups icon; a named group and a DM none.
            icon: _model.isMain ? Icons.groups_outlined : null,
          ),
          actions: [
            _mentionBadge(),
            // A DM shows no admin actions (app-ui: DM screen); a named
            // group has its own menu (app-ui: Named group screen).
            if (_model.isChannel)
              ChannelMenu(
                core: widget.core,
                chatId: _model.chatId,
                admin: _model.admin,
                joined: _model.joined,
                archived: _model.closed,
                title: _model.title,
              )
            else if (_model.isGroup)
              GroupMenu(
                core: widget.core,
                chatId: _model.chatId,
                admin: _model.admin,
                names: _model.names,
                title: _model.title,
                muted: _muted,
                closed: _model.closed,
                onToggleMute: _toggleMuted,
              )
            else
              ChatMenu(
                lobby: _model.isMain,
                muted: _muted,
                onToggleMute: _toggleMuted,
                onInfo: _model.isMain
                    ? () => showGroupInfo(
                        context,
                        widget.core,
                        0,
                        title: _model.title,
                      )
                    : null,
              ),
          ],
        ),
        body: Column(
          children: [
            if (!_gamesOff || !_vyrdsOff)
              ListenableBuilder(
                listenable: _vyrds,
                builder: (context, _) => GamePinnedBar(
                  core: widget.core,
                  chatId: _model.chatId,
                  pipopipette: !_gamesOff,
                  more: vyrdsChips(widget.core, _vyrds),
                ),
              ),
            Expanded(
              child: FireBackdrop(
                strength: chatFire,
                child: Stack(
                children: [
                  if (items.isEmpty)
                    const Center(child: FirePlate(child: Text('No messages yet')))
                  else
                    NotificationListener<ScrollNotification>(
                      onNotification: (_) {
                        _queueCheck();
                        return false;
                      },
                      child: ListView.builder(
                        key: _list,
                        controller: _scroll,
                        reverse: true,
                        padding: const EdgeInsets.symmetric(vertical: 8),
                        itemCount: rows.length,
                        itemBuilder: (context, index) => _row(
                          items,
                          rows[rows.length - 1 - index],
                          dividerBeforeId,
                        ),
                      ),
                    ),
                  if (items.isNotEmpty && !_atBottom)
                    Positioned(
                      right: 16,
                      bottom: 16,
                      child: PageAction(
                        key: const Key('scroll-to-bottom'),
                        icon: Icons.arrow_downward,
                        picture: PixelPicture.down,
                        tooltip: 'Scroll to latest',
                        onPressed: _toBottom,
                        small: true,
                      ),
                    ),
                ],
                ),
              ),
            ),
            if (_model.closed && _model.isChannel)
              const MaterialBanner(
                key: Key('channel-archived'),
                content: Text(channelArchivedText),
                actions: [SizedBox.shrink()],
              )
            else if (_model.closed && _model.isGroup)
              const MaterialBanner(
                key: Key('group-closed'),
                content: Text(groupClosedText),
                actions: [SizedBox.shrink()],
              )
            else if (_model.closed)
              MaterialBanner(
                key: const Key('dm-closed'),
                content: Text(dmClosedText(peerName), style: asTyped(context)),
                actions: const [SizedBox.shrink()],
              )
            else ...[
              if (_model.comingBack case final comingBack?)
                MaterialBanner(
                  key: const Key('out-of-sync'),
                  content: Text(
                    comingBack.needsApproval
                        ? needsApprovalText(
                            peer: peer == null ? null : peerName,
                          )
                        : outOfSyncText,
                    style: asTyped(context),
                  ),
                  actions: [
                    TextButton(
                      key: const Key('coming-back-dismiss'),
                      onPressed: _dismissComingBack,
                      child: const Text('Dismiss'),
                    ),
                    TextButton(
                      key: const Key('re-sync'),
                      onPressed: () async {
                        final messenger = ScaffoldMessenger.of(context);
                        await widget.core.requestResync();
                        messenger.showSnackBar(
                          const SnackBar(content: Text('Re-syncing…')),
                        );
                      },
                      child: const Text('Re-sync'),
                    ),
                  ],
                ),
              for (final u in _model.retrustPending)
                MaterialBanner(
                  key: Key('retrust-banner-${u.username}'),
                  content: Text(
                    retrustBannerText(_model.names.short(u)),
                    style: asTyped(context),
                  ),
                  actions: [
                    TextButton(
                      key: Key('retrust-${u.username}'),
                      onPressed: () => _retrust(u),
                      child: const Text('Re-trust'),
                    ),
                  ],
                ),
              if (_model.waiting)
                Padding(
                  key: const Key('dm-waiting'),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 16,
                    vertical: 4,
                  ),
                  child: Text(
                    _model.retrustPending.isNotEmpty
                        ? dmRetrustHintText(peerName)
                        : dmWaitingText(peerName),
                    style: asTyped(
                      context,
                      Theme.of(context).textTheme.bodySmall,
                    ),
                  ),
                ),
              if (_model.isChannel && !_model.joined)
                Padding(
                  key: const Key('channel-not-joined'),
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          channelNotJoinedText,
                          style: Theme.of(context).textTheme.bodySmall,
                        ),
                      ),
                      TextButton(
                        key: const Key('channel-join'),
                        onPressed: () => setChannelJoined(
                          context,
                          widget.core,
                          _model.chatId,
                          true,
                        ),
                        child: const Text('Join'),
                      ),
                    ],
                  ),
                ),
              Composer(
                core: widget.core,
                send: _send,
                chatId: _model.chatId,
                pickImage: PicturePickerScope.of(context).pick,
                captureImage: _takePhoto,
                pickImages: PicturePickerScope.of(context).pickMultiple,
                sendImage: _sendImage,
                // desktop-macos: the macOS client withholds the capture-only
                // composer affordances. Sticker cutout is a mobile on-device
                // segmentation feature (desktop-macos-shell: no sticker cutout
                // on desktop in v1), and outbound video is off in v1 — the core
                // refuses a send either way (desktop-macos-runtime: no outbound
                // video on desktop in v1), so the Video entry is hidden too.
                // Text and image send stay; received video still renders.
                segmenter: isDesktop ? null : SegmenterScope.of(context),
                sendSticker: _sendSticker,
                stickerClips: isDesktop ? null : VideoScope.stickerClipsOf(context),
                sendVideoSticker: _model.sendVideoSticker,
                sendAudio: _sendAudio,
                pickVideos: isDesktop ? null : _pickVideos,
                sendVideo: _sendStagedVideo,
                onNewCard: _model.isMain || _model.isChannel ? _newCard : null,
                offerCard: _newCard,
                onStartGame: games.isEmpty ? null : () => _chooseGame(games),
                gameDisabledReason: games.values.contains(null)
                    ? null
                    : games.values.firstOrNull,
                onOtherSound: () {
                  _playback?.stop();
                  _stickerSound?.stop();
                },
                choices: _choices,
                reply: _reply,
                onCancelReply: () => setState(() => _reply = null),
                sendKey: _sendKey,
                playSend: SendSoundScope.maybeOf(context),
              ),
            ],
          ],
        ),
      );
    },
    ),
  );
}

/// A centered day header between messages when the calendar day changes
/// (app-shell: Conversation day separators).
class _DaySeparator extends StatelessWidget {
  const _DaySeparator(this.label, {super.key});

  final String label;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
          decoration: sketchBox(
            rough: context.arcade.rough,
            radius: context.arcade.radius,
            fill: scheme.surfaceContainerHighest,
            border: scheme.outline,
            width: 1.5,
            seed: sketchSeed(label),
          ),
          child: Text(
            label,
            style: Theme.of(context).textTheme.labelSmall?.copyWith(
              color: scheme.onSurfaceVariant,
              fontWeight: FontWeight.w600,
            ),
          ),
        ),
      ),
    );
  }
}

/// The "New messages" line above the first unread message (app-ui: Unread
/// divider).
class _NewMessagesDivider extends StatelessWidget {
  const _NewMessagesDivider();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      key: const Key('unread-divider'),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
      child: Row(
        children: [
          Expanded(child: SketchDivider(seed: 1, color: scheme.primary)),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: FirePlate(
              child: Text(
                'New messages',
                style: Theme.of(context).textTheme.labelSmall?.copyWith(
                  color: scheme.primary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ),
          Expanded(child: SketchDivider(seed: 2, color: scheme.primary)),
        ],
      ),
    );
  }
}

/// The lobby/DM conversation menu: only conversation-scoped actions
/// (app-shell: Conversation screen). It carries mute/unmute and, for the lobby,
/// the greyed notes that its name is fixed and it cannot be closed. It no longer
/// lists Members, Profile, Link a new device or the admin Invite/Invites/Remove
/// actions: those are the Contacts and Profile tabs. With nothing to show it
/// renders no button at all.
///
/// The mute/unmute entry's value in [ChatMenu].
const String _muteAction = '__mute_toggle__';

/// The value of the lobby's info entry in [ChatMenu].
const String _infoAction = '__info__';

class ChatMenu extends StatelessWidget {
  const ChatMenu({
    super.key,
    this.lobby = false,
    this.muted = false,
    this.onToggleMute,
    this.onInfo,
  });

  /// Opens the lobby's info screen; null in a DM.
  final VoidCallback? onInfo;

  /// Whether this is the lobby's menu: it lists "Rename group" and "Close
  /// group" greyed out, so the fixed name and the missing close show
  /// (app-ui: Lobby is fixed; change `lobby-multi-group`).
  final bool lobby;

  /// Whether this conversation is muted (notification-prefs: Mute a
  /// conversation).
  final bool muted;

  /// Mutes or unmutes this conversation.
  final Future<void> Function()? onToggleMute;

  @override
  Widget build(BuildContext context) {
    // Nothing conversation-scoped to offer: show no overflow button
    // (app-shell: Conversation screen).
    if (onToggleMute == null && !lobby) return const SizedBox.shrink();
    return PopupMenuButton<Object>(
      tooltip: 'Menu',
      onSelected: (entry) {
        if (entry == _muteAction) onToggleMute?.call();
        if (entry == _infoAction) onInfo?.call();
      },
      itemBuilder: (context) => [
        if (onToggleMute != null)
          PopupMenuItem<Object>(
            key: const Key('conversation-mute-toggle'),
            value: _muteAction,
            child: Text(muted ? 'Unmute notifications' : 'Mute notifications'),
          ),
        if (onInfo != null)
          const PopupMenuItem<Object>(
            key: Key('group-info'),
            value: _infoAction,
            child: Text('Group info'),
          ),
        if (lobby) ...const [
          PopupMenuDivider(),
          PopupMenuItem<Object>(
            key: ValueKey('lobby-rename-disabled'),
            enabled: false,
            child: Text('Rename group (the lobby is fixed)'),
          ),
          PopupMenuItem<Object>(
            key: ValueKey('lobby-close-disabled'),
            enabled: false,
            child: Text('Close group (the lobby cannot be closed)'),
          ),
        ],
      ],
    );
  }
}

/// The longest name the conversation title shows; a longer one is cut here and
/// ends in an ellipsis (app-shell: Conversation screen). Sized for the title's
/// up-to-three-line wrap (~22 chars/line) so a long name fills three lines
/// before the cap trims it.
const titleMaxChars = 66;

/// The smallest the conversation title shrinks to: below this it stops
/// shrinking and ellipsises instead.
const titleFloorSize = 11.0;

/// The conversation's title: [name] (capped at [titleMaxChars]) on at most
/// three lines, in the app bar's own title style, shrunk one pixel at a time — but
/// never below [titleFloorSize] — until it fits. When the (wide) heading font
/// cannot fit even at the floor, the narrower body font is tried the same way,
/// so a name within the cap is shown whole; only past both does it ellipsise.
class ShrinkingTitle extends StatelessWidget {
  const ShrinkingTitle(this.name, {super.key});

  final String name;

  @override
  Widget build(BuildContext context) {
    final capped = name.characters.length > titleMaxChars
        ? '${name.characters.take(titleMaxChars - 1)}…'
        : name;
    final base = asTyped(context, DefaultTextStyle.of(context).style)!;
    final direction = Directionality.of(context);
    final scaler = MediaQuery.textScalerOf(context);
    return LayoutBuilder(
      builder: (context, box) {
        final start = base.fontSize ?? 20;
        bool fits(TextStyle style, double s) {
          final painter = TextPainter(
            text: TextSpan(
              text: capped,
              style: style.copyWith(fontSize: s, height: 1.1),
            ),
            textDirection: direction,
            textScaler: scaler,
            maxLines: 3,
          )..layout(maxWidth: box.maxWidth);
          final ok = !painter.didExceedMaxLines;
          painter.dispose();
          return ok;
        }

        // The largest size, from [start] down to the floor, at which [style]
        // fits; null when it does not fit even at the floor.
        double? fitting(TextStyle style) {
          for (var s = start; s >= titleFloorSize; s -= 1) {
            if (fits(style, s)) return s;
          }
          return null;
        }

        // The narrow fallback keeps the heading's offset shadow, at half the
        // offset so it does not smear the thinner letters.
        final body = base.copyWith(
          fontFamily: context.arcade.bouncy
              ? ballTextFont
              : plainFont(context.arcade),
          fontFamilyFallback: bodyFontFallback,
          fontWeight: FontWeight.w700,
          letterSpacing: 0,
          shadows: [
            for (final s in base.shadows ?? const <Shadow>[])
              Shadow(color: s.color, offset: s.offset / 2, blurRadius: 0),
          ],
        );
        final heading = fitting(base);
        final narrow = heading == null ? fitting(body) : null;
        final style = switch ((heading, narrow)) {
          (final double s, _) => base.copyWith(fontSize: s),
          (_, final double s) => body.copyWith(fontSize: s),
          _ => body.copyWith(fontSize: titleFloorSize),
        };
        return Text(
          capped,
          key: const Key('conversation-title'),
          maxLines: 3,
          overflow: TextOverflow.ellipsis,
          style: style.copyWith(height: 1.1),
        );
      },
    );
  }
}
