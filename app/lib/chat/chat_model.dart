// app-ui: Chat screen; Notices in the chat. The chat's contents: the core's
// messages in server_seq order (always re-read from the core's history, so
// an own message accepted after a received one still lands in its place),
// with the notices the core emitted, each kept after the message that was
// last when it came. Nothing here is written anywhere: the core keeps the
// only copy of the messages.
//
// One ChatModel lives as long as the app (VyajenaApp makes it before the
// core opens), not the chat screen: notices the core emits while the chat
// is not on screen (on the "waiting" screen, or before the chat's first
// frame) are still shown, in order, once it is. It reads the history before
// the engine first starts, so a notice is placed after the message that was
// really last when it came.
import 'dart:async';

import 'package:flutter/foundation.dart';

import '../app/names.dart';
import '../core/core_service.dart';
import 'sticker_plugins.dart';
import 'video_plugins.dart' show ClipFrames;

/// How many messages the chat shows.
const historyLimit = 500;

/// Something the chat shows between messages.
sealed class Notice {
  const Notice();
}

/// Messages up to [newestExpiredAtMs] expired on the server before this device
/// fetched them.
class GapNotice extends Notice {
  const GapNotice(this.newestExpiredAtMs);
  final int newestExpiredAtMs;
}

/// This device was removed for inactivity; messages since [missedSinceMs]
/// were not kept for it.
class RemovedNotice extends Notice {
  const RemovedNotice(this.missedSinceMs);
  final int missedSinceMs;
}

/// This device is back in the group.
class RejoinedNotice extends Notice {
  const RejoinedNotice();
}

/// [user]'s safety number (identity key) changed and must be re-trusted.
/// [acknowledged] once the owner re-trusts it (admin-recovery: Admin re-key
/// forces peer re-trust).
class KeyChangedNotice extends Notice {
  KeyChangedNotice(this.user);
  final UserRef user;
  bool acknowledged = false;
}

/// A message from [sender] could not be read.
class UnreadableNotice extends Notice {
  const UnreadableNotice(this.sender, this.acceptedAtMs);
  final UserRef? sender;
  final int? acceptedAtMs;
}

/// no-games: this device removed [user], who turned games off, from this
/// chat's hidden game group. Shown on this device only.
class GamesOffRemovedNotice extends Notice {
  const GamesOffRemovedNotice(this.user);
  final UserRef user;
}

/// invite-proof: [user] came in with an invite that was revoked, or that let in
/// somebody else before.
class InviteMisusedNotice extends Notice {
  const InviteMisusedNotice(this.user);
  final UserRef user;
}

/// This device refused a commit and cannot follow the group until re-added.
class CommitRefusedNotice extends Notice {
  const CommitRefusedNotice(this.reason);
  final String reason;
}

/// invite-proof: A new device checks who let it in.
const falseLobbyReason =
    'the server offered a group that the person who invited you does not know. '
    'Tell them about it.';

/// The newest refusal the core reported (a Welcome or a commit this device
/// could not use) and when it came: what the "waiting" screen shows while
/// the device is in no group (app-ui: Join from an invite).
class Refusal {
  const Refusal(this.reason, this.atMs);
  final String reason;

  /// When the core reported it, in ms since the Unix epoch.
  final int atMs;
}

/// The server's TLS key does not match the pin; the core stopped connecting.
class ServerIdentityNotice extends Notice {
  const ServerIdentityNotice();
}

/// This device was removed from the group (revoked); the core stopped
/// connecting (qa-fixes design D4).
class DeviceRemovedNotice extends Notice {
  const DeviceRemovedNotice();
}

/// This device joined the conversation with no earlier history and none has
/// been copied from another device of the user yet (app-ui: A joining device
/// makes missing history clear). Shown at the top until a backfill arrives.
class HistoryFloorNotice extends Notice {
  const HistoryFloorNotice();
}

/// What a membership notice says (qa-fixes design D5).
enum MemberChange {
  /// [MemberNotice.user]'s first device was added: "bob joined".
  joined,

  /// Another device of a member was added: "bob added a device".
  addedDevice,

  /// A user removed one of their own devices: "bob removed a device".
  removedDevice,

  /// Another user removed some of [MemberNotice.user]'s devices, not all:
  /// "akira removed a device of bob".
  removedDeviceOf,

  /// All devices of a user were removed by another user: "akira removed
  /// bob".
  removedUser,
}

/// A change to the group's members.
class MemberNotice extends Notice {
  const MemberNotice(this.change, this.user, this.by);
  final MemberChange change;
  final UserRef user;

  /// Who committed it.
  final UserRef by;
}

/// Shown only to the admin: a member's device was removed for inactivity, or a
/// previously inactive member returned and was re-added (group-membership:
/// Admin is told when a member goes inactive). Other members see nothing for
/// these automatic changes (qa-fixes design D5).
class InactivityNotice extends Notice {
  const InactivityNotice(this.user, {required this.returned});
  final UserRef user;

  /// true: the member returned and was re-added; false: they went inactive and
  /// were removed.
  final bool returned;
}

/// The lobby's fixed name (multi-group: The system lobby): the app shows it
/// whatever any `GroupSettings` says.
const lobbyName = '#lobby';

/// The title of a named group before the admin sets a name (app-ui: Named
/// group screen).
const unnamedGroupName = 'Unnamed group';

/// One row of the chat.
sealed class ChatItem {
  const ChatItem();
}

/// A message.
class MessageItem extends ChatItem {
  const MessageItem(this.message);
  final ChatMessage message;
}

/// A notice.
class NoticeItem extends ChatItem {
  const NoticeItem(this.notice);
  final Notice notice;
}

class _Anchored {
  _Anchored(this.notice, this.afterId);
  final Notice notice;

  /// The message the notice follows; null: before every message.
  final int? afterId;
}

/// The chat's messages and notices, kept up to date from the core.
class ChatModel extends ChangeNotifier {
  /// Follows [core]'s events from now on; make it before the core opens.
  /// [chatId] 0 is the lobby; a DM's model (change `dms`) names its [peer]
  /// and a named group's model (change `lobby-multi-group`) is made with
  /// [group]; both live as long as their screen.
  ChatModel(
    this.core, {
    this.chatId = 0,
    this.peer,
    this.group = false,
    this.channel = false,
  }) : names = UserNames(core) {
    _subscription = core.events.listen(_onEvent);
    if (isMain) core.addBeforeStart(_prime);
  }

  final CoreService core;
  final UserNames names;

  /// The chat: 0 is the lobby, else a DM or a named group.
  final int chatId;

  /// Whether this is a named group's chat.
  final bool group;

  /// Whether this is a named group's chat.
  bool get isGroup => group;

  /// Whether this is a channel's chat (change `channels`).
  final bool channel;

  /// Whether this is a channel's chat (change `channels`).
  bool get isChannel => channel;

  bool _joined = false;

  /// A channel's model: whether the user joined it (channels: Join and leave a
  /// channel). Posting joins too.
  bool get joined => _joined;

  /// The DM's other user; null for the main group.
  final UserRef? peer;

  /// Whether this is the lobby's chat.
  bool get isMain => chatId == 0;

  bool _closed = false;
  bool _waiting = false;
  bool _historyFloor = false;

  /// This device holds no history from before it joined this chat, and none
  /// has been copied over yet (app-ui: A joining device makes missing history
  /// clear).
  bool get historyFloor => _historyFloor;

  /// The server closed this DM: its peer was removed (app-ui: DM screen).
  bool get closed => _closed;

  /// None of the peer's devices is in this DM yet: own messages wait
  /// ("Waiting for Bobby's devices", app-ui: Open a DM).
  bool get waiting => _waiting;

  bool _hasDms = false;
  int _dmUnread = 0;

  /// The group's model: whether this user has any DM (the group's chat then
  /// offers the chat list).
  bool get hasDms => _hasDms;

  /// The group's model: received DM messages not read yet, all DMs.
  int get dmUnread => _dmUnread;

  List<ChatMessage> _messages = const [];

  /// Whether the history was read at least once.
  bool get historyLoaded => _historyLoaded;
  bool _historyLoaded = false;

  /// The group's member devices as this model last knew them, by user:
  /// what a membership change is told apart by (first device, last
  /// device).
  final Map<String, Set<String>> _members = {};
  final Map<String, UserRef> _memberUsers = {};
  List<int> _unseen = const [];
  final Set<int> _marking = {};
  bool _removed = false;
  bool _admin = false;
  WaitingReturnView? _comingBack;
  List<UserRef> _retrust = const [];
  Refusal? _refusal;
  ReaddAnswer? _readd;
  final List<_Anchored> _notices = [];
  String? _groupName;
  late final StreamSubscription<CoreEvent> _subscription;

  /// The newest message as events and sends came, which a new notice
  /// follows; null: none yet.
  int? _lastId;
  bool _primed = false;
  bool _loading = false;
  bool _again = false;
  bool _disposed = false;

  /// The users with a device in the group, this device's user included, in
  /// the order the core listed them (the mention picker's members).
  List<UserRef> get memberUsers => [
    for (final e in _memberUsers.entries)
      if ((_members[e.key]?.isNotEmpty ?? false) &&
          (peer == null || _same(e.value, peer!)))
        e.value,
  ];

  /// The server's members who are not in this chat, this device's user left
  /// out (app-ui: Mention picker).
  List<UserRef> get outsiders {
    final inside = {for (final user in memberUsers) _key(user)};
    final me = core.user.value;
    return [
      for (final user in _everyone)
        if (!inside.contains(_key(user)) && (me == null || !_same(user, me)))
          user,
    ];
  }

  List<UserRef> _everyone = const [];

  /// Every channel this device knows, archived ones included, by id: what a
  /// channel mention can name (app-ui: Names in messages open what they name).
  Map<String, ChannelInfo> get channels => _channels;
  Map<String, ChannelInfo> _channels = const {};

  Future<void> _reloadChannels() async {
    try {
      _channels = {for (final c in await core.knownChannels()) c.channelId: c};
      if (isChannel) {
        for (final c in _channels.values) {
          if (c.chatId != chatId) continue;
          _groupName = c.name;
          _closed = c.archived;
          _joined = c.joined;
        }
      }
      _changed();
    } on Object {
      // Kept as it was; the next ChatsChanged reads it again.
    }
  }

  /// Local ids of messages whose mention of this user is not seen yet,
  /// oldest first (app-ui: Mentions of me).
  List<int> get unseenMentions => _unseen;

  /// A named group's name, once its admin set one; null for the lobby, whose
  /// name is the fixed "#lobby", and for a DM.
  String? get groupName => _groupName;

  /// The chat's title: "#lobby", a channel's name, a named group's name ("Unnamed group" until
  /// the admin sets one), or a DM's peer (the screen shows the peer's name).
  String get title => isMain
      ? lobbyName
      : isChannel
      ? (_groupName ?? '')
      : isGroup
      ? (_groupName ?? unnamedGroupName)
      : '';

  /// The newest refusal since the device last joined; null: none.
  Refusal? get refusal => _refusal;

  /// The server's newest answer to this device asking to be added again, since
  /// it last joined (group-membership: Re-add after an unusable Welcome);
  /// null: it did not ask, or the answer changes nothing it waits for.
  ReaddAnswer? get readd => _readd;

  /// This device is out of sync here and waits to be back, by itself or once a
  /// person agrees: the chat shows a banner (self-rejoin: A waiting return never
  /// blocks the user; app-ui: Out-of-sync re-sync affordance). Null once it is
  /// back or the user put the banner away.
  WaitingReturnView? get comingBack => _comingBack;

  Future<void> _reloadComingBack() async {
    try {
      final waiting = await core.waitingReturn(chatId);
      if (waiting == _comingBack) return;
      _comingBack = waiting;
      _changed();
    } on Object {
      // Kept as it was; the next event reads it again.
    }
  }

  /// Puts the coming-back banner away; works offline.
  Future<void> dismissComingBack() async {
    await core.dismissWaitingReturn(chatId);
    await _reloadComingBack();
  }

  /// The users in this chat whose changed safety number still awaits the
  /// owner's re-trust, read from the core so it holds without any event
  /// (admin-recovery: Pending re-trust stays visible). A DM names its peer
  /// only.
  List<UserRef> get retrustPending => [
    for (final u in _retrust)
      if (isMain || isGroup || (peer != null && _same(u, peer!))) u,
  ];

  Future<void> _reloadRetrust() async {
    try {
      _retrust = await core.identityRetrustPending();
      await names.load(_retrust);
      _changed();
    } on Object {
      // Kept as it was.
    }
  }

  /// Re-trusts [user] from the banner: acknowledges the key and settles any
  /// open card for it.
  Future<bool> retrust(UserRef user) async {
    final done = await core.acknowledgeIdentityKey(user);
    for (final n in _notices) {
      final notice = n.notice;
      if (notice is KeyChangedNotice && _same(notice.user, user)) {
        notice.acknowledged = true;
      }
    }
    _retrust = [
      for (final u in _retrust)
        if (!_same(u, user)) u,
    ];
    _changed();
    await _reloadRetrust();
    return done;
  }

  /// The chat, oldest first.
  List<ChatItem> get items {
    final out = <ChatItem>[];
    final ids = {for (final m in _messages) m.id};
    void noticesAfter(int? id) {
      for (final n in _notices) {
        if (n.afterId == id) out.add(NoticeItem(n.notice));
      }
    }

    if (_historyFloor) out.add(const NoticeItem(HistoryFloorNotice()));
    noticesAfter(null);
    for (final message in _gameCardsByTime(_messages)) {
      out.add(MessageItem(message));
      noticesAfter(message.id);
    }
    // Notices after a message no longer in the window go last.
    for (final n in _notices) {
      if (n.afterId != null && !ids.contains(n.afterId)) {
        out.add(NoticeItem(n.notice));
      }
    }
    return out;
  }

  /// [messages] with each game card moved below the messages right after it
  /// that their senders stamped earlier: a card is placed by its real time, not
  /// by when the server happened to accept it (app-ui: Game card by time).
  /// Every other message keeps its place.
  static List<ChatMessage> _gameCardsByTime(List<ChatMessage> messages) {
    final out = [...messages];
    for (var i = 0; i < out.length; i++) {
      final card = out[i];
      if (card.body is! ChatBody_Game) continue;
      final at = card.sentAtMs?.toInt();
      if (at == null) continue;
      var pos = i;
      while (pos + 1 < out.length) {
        final next = out[pos + 1];
        final sent = next.sentAtMs?.toInt();
        if (next.body is ChatBody_Game || sent == null || sent >= at) break;
        out[pos] = next;
        out[pos + 1] = card;
        pos++;
      }
    }
    return out;
  }

  /// Reads the group name and the history once, before the engine first
  /// starts (or when the chat opens, if that comes first).
  Future<void> _prime() async {
    if (_primed) return;
    _primed = true;
    try {
      await _reloadAdmin();
      await _reloadMembers();
      if (peer case final UserRef peer) await names.load([peer]);
      await _reloadChannels();
      await _reloadChat();
      await _reloadComingBack();
      await _reload();
      _lastId ??= _messages.isEmpty ? null : _messages.last.id;
    } on Object {
      // Not readable yet (the core failed to open): try again next time.
      _primed = false;
    }
  }

  /// admin-roles: whether this user is an admin of this chat's group (the
  /// lobby or a named group: its own admin set); false in a DM.
  bool get admin => _admin;

  Future<void> _reloadAdmin() async {
    bool admin;
    try {
      admin = await core.isGroupAdmin(chatId);
    } on Object {
      admin = false;
    }
    if (admin != _admin) {
      _admin = admin;
      if (!_disposed) notifyListeners();
    }
  }

  /// Makes sure the history is loaded; the chat screen calls it on open.
  Future<void> ensureLoaded() => _prime();

  /// A DM's state from the chat list: closed, or waiting for the peer. For
  /// the group's model, whether there are DMs and their unread count.
  Future<void> _reloadChat() async {
    _reloadRetrust();
    if (isMain) {
      try {
        final chats = await core.chats();
        _historyFloor = chats.any((c) => c.chatId == 0 && c.historyFloor);
        final dms = [
          for (final c in chats)
            if (c.kind is ChatKindInfo_Dm || c.kind is ChatKindInfo_Group) c,
        ];
        _hasDms = dms.isNotEmpty;
        // local-notifications: One unread rule. Muted and closed chats keep
        // their row count but stay out of the total.
        _dmUnread = dms
            .where((c) => c.countsInTotal)
            .fold(0, (sum, c) => sum + c.unread);
        _changed();
      } on Object {
        // Kept as it was.
      }
      return;
    }
    if (isChannel) return;
    try {
      for (final chat in await core.chats()) {
        if (chat.chatId != chatId) continue;
        if (chat.historyFloor != _historyFloor) {
          _historyFloor = chat.historyFloor;
          _changed();
        }
        if (chat.kind case ChatKindInfo_Dm(:final closed, :final waiting)) {
          _closed = closed;
          _waiting = waiting;
          _changed();
        }
        if (chat.kind case ChatKindInfo_Group(:final name, :final closed)) {
          _groupName = name;
          _closed = closed;
          _changed();
        }
      }
    } on Object {
      // Kept as it was; the next ChatsChanged reads it again.
    }
  }

  @override
  void dispose() {
    _disposed = true;
    if (isMain) core.removeBeforeStart(_prime);
    _subscription.cancel();
    super.dispose();
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  /// Re-reads the history from the core (and the senders' names).
  Future<void> _reload() async {
    if (_loading) {
      _again = true;
      return;
    }
    _loading = true;
    try {
      do {
        _again = false;
        final messages = isMain
            ? await core.history(historyLimit)
            : await core.historyIn(chatId, historyLimit);
        await names.load(
          {
            for (final m in messages) ...{
              _key(m.sender): m.sender,
              for (final span in m.mentions)
                if (span.target case MentionTarget_User(:final user))
                  _key(user): user,
              if (m.reply case final ReplyQuote reply) _key(reply.to): reply.to,
              for (final r in m.reactions) _key(r.user): r.user,
            },
          }.values,
        );
        _messages = messages;
        _historyLoaded = true;
        _unseen = isMain
            ? await core.unseenMentions()
            : await core.unseenMentionsIn(chatId);
        _changed();
      } while (_again && !_disposed);
    } finally {
      _loading = false;
    }
  }

  /// Re-reads the member devices (none while not in the group).
  Future<void> _reloadMembers() async {
    List<MemberDevice> devices;
    List<MemberDevice> everyone = const [];
    try {
      everyone = await core.members();
    } on Object {
      // Not in the lobby yet: nobody to list.
    }
    try {
      devices = isGroup ? await core.groupMembers(chatId) : everyone;
    } on Object {
      devices = const [];
    }
    _everyone = {for (final d in everyone) _key(d.user): d.user}.values.toList();
    _members.clear();
    for (final d in devices) {
      _members.putIfAbsent(_key(d.user), () => {}).add(d.device);
      _memberUsers[_key(d.user)] = d.user;
    }
    await names.load([..._memberUsers.values, ..._everyone]);
    _changed();
  }

  /// The notices for one `MembersChanged`, from what the model knew before
  /// (qa-fixes design D5). Updates the known members.
  void _membersChanged(
    List<MemberDevice> added,
    List<MemberDevice> removed,
    UserRef? by,
    List<MemberDevice> automatic,
  ) {
    if (by == null || (added.isEmpty && removed.isEmpty)) {
      // This device joined (or rejoined), or created the group: no notice;
      // learn the members afresh.
      _reloadMembers();
      return;
    }
    final quiet = {for (final d in automatic) '${_key(d.user)}/${d.device}'};
    bool loud(MemberDevice d) => !quiet.contains('${_key(d.user)}/${d.device}');
    final users = <String, UserRef>{};
    final before = {
      for (final e in _members.entries) e.key: Set<String>.of(e.value),
    };
    for (final d in removed) {
      _members[_key(d.user)]?.remove(d.device);
    }
    for (final d in added) {
      _members.putIfAbsent(_key(d.user), () => {}).add(d.device);
      _memberUsers[_key(d.user)] = d.user;
    }
    _members.removeWhere((_, devices) => devices.isEmpty);

    // group-membership: Admin is told when a member goes inactive. The admin
    // sees a notice for the automatic (inactivity) changes that other members
    // see nothing for: a member removed for inactivity, and a member returned
    // and re-added (the same device id back, so an automatic add wins over the
    // automatic remove of its old leaf).
    if (_admin) {
      final returned = <String, UserRef>{};
      for (final d in added) {
        if (quiet.contains('${_key(d.user)}/${d.device}')) {
          returned[_key(d.user)] = d.user;
        }
      }
      final gone = <String, UserRef>{};
      for (final d in removed) {
        final key = _key(d.user);
        if (quiet.contains('$key/${d.device}') && !returned.containsKey(key)) {
          gone[key] = d.user;
        }
      }
      final named = <UserRef>[];
      for (final user in gone.values) {
        _notice(InactivityNotice(user, returned: false));
        named.add(user);
      }
      for (final user in returned.values) {
        _notice(InactivityNotice(user, returned: true));
        named.add(user);
      }
      if (named.isNotEmpty) names.load(named).then((_) => _changed());
    }

    final notices = <Notice>[];
    // Removals first, then additions (a commit that does both reads that
    // way), each user once, in the commit's order.
    for (final d in removed.where(loud)) {
      final key = _key(d.user);
      if (users.containsKey('-$key')) continue;
      users['-$key'] = d.user;
      final MemberChange change;
      if (_same(d.user, by)) {
        change = MemberChange.removedDevice;
      } else if (_members[key]?.isNotEmpty ?? false) {
        change = MemberChange.removedDeviceOf;
      } else {
        change = MemberChange.removedUser;
      }
      notices.add(MemberNotice(change, d.user, by));
    }
    for (final d in added.where(loud)) {
      final key = _key(d.user);
      if (users.containsKey('+$key')) continue;
      users['+$key'] = d.user;
      final had = before[key]?.difference({
        for (final r in removed)
          if (_key(r.user) == key) r.device,
      });
      notices.add(
        MemberNotice(
          had == null || had.isEmpty
              ? MemberChange.joined
              : MemberChange.addedDevice,
          d.user,
          by,
        ),
      );
    }
    if (notices.isEmpty) return;
    names
        .load([by, for (final n in notices) (n as MemberNotice).user])
        .then((_) => _changed());
    notices.forEach(_notice);
  }

  /// A removal from a hidden game group shows in the chat it belongs to.
  Future<void> _gamesOffInGameGroup(CoreEvent_GamesOffRemoved event) async {
    try {
      if (await core.gameGroupParent(event.chatId) != chatId || _disposed) {
        return;
      }
    } on Object {
      return;
    }
    names.load([event.user]).then((_) => _changed());
    _notice(GamesOffRemovedNotice(event.user));
  }

  void _notice(Notice notice) {
    _notices.add(_Anchored(notice, _lastId));
    _changed();
  }

  /// Whether [event] is for another chat than this one (change `dms`):
  /// a DM's messages are not the group's, and a DM shows none of the
  /// group's membership or settings notices.
  bool _elsewhere(CoreEvent event) => switch (event) {
    CoreEvent_Message(:final message) => message.chatId != chatId,
    CoreEvent_Unreadable(chatId: final id) ||
    CoreEvent_Gap(chatId: final id) ||
    CoreEvent_ReactionsChanged(chatId: final id) ||
    CoreEvent_OutOfSync(chatId: final id) ||
    CoreEvent_PeopleJoined(chatId: final id) ||
    CoreEvent_GamesOffRemoved(chatId: final id) => id != chatId,
    CoreEvent_SendStatus() ||
    CoreEvent_ProfileChanged() ||
    CoreEvent_IdentityKeyChanged() ||
    CoreEvent_ChatsChanged() ||
    CoreEvent_Connection() ||
    CoreEvent_Other() => false,
    _ => !isMain,
  };

  void _onEvent(CoreEvent event) {
    if (isMain && event is CoreEvent_Message && event.message.chatId != 0) {
      _reloadChat();
    }
    if (event is CoreEvent_GamesOffRemoved && event.chatId != chatId) {
      _gamesOffInGameGroup(event);
      return;
    }
    if (event is CoreEvent_ReaddRequested || event is CoreEvent_Rejoined) {
      _reloadComingBack();
    }
    if (_elsewhere(event)) return;
    switch (event) {
      case CoreEvent_ChatsChanged():
        _reloadComingBack();
        _reloadChannels();
        _reloadChat();
        _reloadMembers();
        _reloadAdmin();
        // A device-history-sync backfill merge inserts earlier messages and
        // then emits ChatsChanged (not Message), so re-read the history too:
        // an open conversation refreshes live instead of staying on "No
        // messages yet" until the next restart. _reload is re-entrancy-guarded,
        // the same call the Message case makes.
        _reload();
      case CoreEvent_Message(:final message):
        _lastId = message.id;
        _reload();
      case CoreEvent_SendStatus() || CoreEvent_ReactionsChanged():
        _reload();
      case CoreEvent_ProfileChanged(:final user):
        names.forget(user);
        names.load([user]).then((_) => _changed());
      case CoreEvent_Unreadable(:final sender, :final acceptedAtMs, chatId: _):
        if (sender != null) {
          names.load([sender]).then((_) => _changed());
        }
        _notice(UnreadableNotice(sender, acceptedAtMs));
      case CoreEvent_Gap(:final newestExpiredAtMs, chatId: _):
        _notice(GapNotice(newestExpiredAtMs));
      case CoreEvent_RemovedForInactivity(:final missedSinceMs):
        _notice(RemovedNotice(missedSinceMs));
      case CoreEvent_IdentityKeyChanged(:final user):
        _reloadRetrust();
        // One warning per changed key until it is accepted (the core warns
        // again each time it meets the key).
        final open = _notices.any(
          (n) =>
              n.notice is KeyChangedNotice &&
              !(n.notice as KeyChangedNotice).acknowledged &&
              _same((n.notice as KeyChangedNotice).user, user),
        );
        if (!open) {
          names.load([user]).then((_) => _changed());
          _notice(KeyChangedNotice(user));
        }
      case CoreEvent_GamesOffRemoved(:final user):
        names.load([user]).then((_) => _changed());
        _notice(GamesOffRemovedNotice(user));
      case CoreEvent_InviteMisused(:final user):
        names.load([user]).then((_) => _changed());
        _notice(InviteMisusedNotice(user));
      case CoreEvent_FalseLobby():
        _refusal = Refusal(
          falseLobbyReason,
          DateTime.now().millisecondsSinceEpoch,
        );
        _changed();
      case CoreEvent_CommitRefused(:final reason):
        _refusal = Refusal(reason, DateTime.now().millisecondsSinceEpoch);
        _notice(CommitRefusedNotice(reason));
      case CoreEvent_ReaddRequested(:final outcome):
        if (outcome == ReaddAnswer.asked ||
            outcome == ReaddAnswer.limitReached) {
          _readd = outcome;
          _changed();
        }
      case CoreEvent_OutOfSync():
        _reloadComingBack();
      case CoreEvent_ServerIdentityError():
        _notice(const ServerIdentityNotice());
      case CoreEvent_MembersChanged(
        :final added,
        :final removed,
        :final by,
        :final automatic,
      ):
        _membersChanged(added, removed, by, automatic);
      case CoreEvent_Removed():
        // Emitted again on each start (an app restart): one notice.
        if (!_removed) {
          _removed = true;
          _notice(const DeviceRemovedNotice());
        }
      case CoreEvent_Rejoined():
        _refusal = null;
        _readd = null;
        _notice(const RejoinedNotice());
        _reloadMembers();
        _reload();
      case CoreEvent_JoinedGroup():
        _refusal = null;
        _readd = null;
        _reloadComingBack();
        _reloadMembers();
      case CoreEvent_PeopleJoined(:final users, chatId: _):
        // Who joined while this device was away, as for any person joining
        // (self-rejoin: A device returns without help).
        names.load(users).then((_) => _changed());
        for (final user in users) {
          _notice(MemberNotice(MemberChange.joined, user, user));
        }
        _reloadMembers();
      case CoreEvent_Connection() ||
          CoreEvent_MutePrefsChanged() ||
          CoreEvent_PresenceChanged() ||
          CoreEvent_ReaddPrompt() ||
          CoreEvent_ReaddQuestionsChanged() ||
          CoreEvent_DeviceNamesChanged() ||
          CoreEvent_WaitingPeopleChanged() ||
          CoreEvent_LobbyHeld() ||
          CoreEvent_QuietDevicesChanged() ||
          CoreEvent_RemovePrompt() ||
          CoreEvent_GameChanged() ||
          CoreEvent_ChatRead() ||
          CoreEvent_UpdateRequired() ||
          CoreEvent_Other():
        // Mute state and presence dots are tracked by their own widgets'
        // subscriptions (the conversation header's PresenceAvatar). The re-add
        // questions have their own row and screen (ReaddQuestionsEntry), the
        // remove prompts a dialog of the shell (RemovePromptHost). A game's join/move/resign
        // (la-pipopipette: GameChanged) is watched by the game card itself; its
        // GameStart arrives as a Message, which refreshes the list. The
        // update screen is the core service's (UpdateRequired).
        break;
    }
  }

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  static bool _same(UserRef a, UserRef b) =>
      a.username == b.username && a.serverId == b.serverId;

  /// Sends [text] with [mentions], answering message [replyTo] if set;
  /// returns once the core stored it (it shows ⏳ until the server accepts it).
  Future<void> send(
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  }) async {
    _lastId = !isMain
        ? await core.sendMessageIn(
            chatId,
            text,
            mentions: mentions,
            replyTo: replyTo,
          )
        : mentions.isEmpty && replyTo == null
        ? await core.sendText(text)
        : await core.sendMessage(text, mentions: mentions, replyTo: replyTo);
    await _reload();
  }

  /// Sends the picked picture [picked] with an optional [caption] and its
  /// [mentions] (app-ui: Send an image); returns once the core uploaded it
  /// and stored the message.
  Future<void> sendImage(
    Uint8List picked, {
    String? caption,
    List<MentionSpan> mentions = const [],
  }) async {
    _lastId = await core.sendImage(
      picked,
      chatId: chatId,
      caption: caption,
      mentions: mentions,
    );
    await _reload();
  }

  /// Posts a polaroid card in this channel (polaroid-cards: Post a card in a
  /// channel).
  Future<void> sendCard({
    Uint8List? picture,
    String? caption,
    String? link,
    String? note,
  }) async {
    _lastId = await core.sendCard(
      chatId: chatId,
      picture: picture,
      caption: caption,
      link: link,
      note: note,
    );
    await _reload();
  }

  /// Reads the messages again, for a change the core sends no event for.
  Future<void> refresh() => _reload();

  /// Sends the picture of own message [id] again, as a new message.
  Future<void> resendImage(int id) async {
    _lastId = await core.resendImage(id);
    await _reload();
  }

  /// Sends a subject cutout as a sticker (app-ui: Create a sticker); returns
  /// once the core stored it. The core encodes the RGBA to a transparent WebP
  /// and sends it down the image path.
  Future<void> sendSticker(Cutout cutout) async {
    _lastId = await core.sendSticker(
      cutout.pixels,
      source: cutout.source,
      width: cutout.width,
      height: cutout.height,
      text: cutout.text,
      chatId: chatId,
    );
    await _reload();
  }

  /// Sends [frames] as a video sticker (app-ui: Make a video sticker).
  Future<void> sendVideoSticker(ClipFrames frames) async {
    _lastId = await core.sendVideoSticker(
      frames.rgba,
      edge: frames.edge,
      text: frames.text,
      sound: frames.sound,
      chatId: chatId,
    );
    await _reload();
  }

  /// Deletes the message [id] in this chat (message-deletion: Who may delete).
  /// An own message the server never accepted is cleared locally with no
  /// tombstone; a delivered one is deleted for everyone and its tombstone
  /// arrives as a message event. Either way the reload below reflects it.
  /// Returns the id of the queued delete, or [id] itself when it was cleared
  /// locally. Throws if this device may not delete it.
  Future<int> deleteMessage(int id) async {
    final queued = await core.deleteMessage(chatId, id);
    await _reload();
    return queued;
  }

  /// Reacts to message [id] (pet-reactions: Picking and showing reactions).
  Future<void> react(int id, ReactionPose pose) async {
    await core.react(chatId, id, pose);
    await _reload();
  }

  /// Reports message [id] to the admin (moderation: Report a message; Report a
  /// DM message). The core composes the report and sends it over a DM.
  Future<void> report(int id, String reason) => core.reportMessage(id, reason);

  /// Blocks [user] on this device and refreshes the view (moderation: Block a
  /// user); the blocked user's messages and any DM disappear.
  Future<void> block(UserRef user) async {
    await core.blockUser(user);
    await _reloadChat();
    await _reload();
  }

  /// Unblocks [user] and refreshes the view (moderation: Block a user —
  /// Unblock); their messages and DM reappear.
  Future<void> unblock(UserRef user) async {
    await core.unblockUser(user);
    await _reloadChat();
    await _reload();
  }

  /// Sends the recording [wav] as a voice message (app-ui: Record a voice
  /// message); returns once the core stored it.
  Future<void> sendAudio(Uint8List wav, {int? replyTo}) async {
    _lastId = await core.sendAudio(wav, chatId: chatId, replyTo: replyTo);
    await _reload();
  }

  /// Sends the clip of own voice message [id] again, as a new message.
  Future<void> resendAudio(int id) async {
    _lastId = await core.resendAudio(id);
    await _reload();
  }

  /// Sends the already-normalized clip [mp4] as a video message (app-ui: Send a
  /// video); returns once the core stored it.
  Future<void> sendVideo(
    Uint8List mp4, {
    required int durationMs,
    required int width,
    required int height,
    Uint8List? firstFrameRgba,
    int frameWidth = 0,
    int frameHeight = 0,
    String? caption,
    List<MentionSpan> mentions = const [],
  }) async {
    _lastId = await core.sendVideo(
      mp4,
      chatId: chatId,
      durationMs: durationMs,
      width: width,
      height: height,
      firstFrameRgba: firstFrameRgba,
      frameWidth: frameWidth,
      frameHeight: frameHeight,
      caption: caption,
      mentions: mentions,
    );
    await _reload();
  }

  /// Sends the clip of own video message [id] again, as a new message.
  /// Sends the failed text message [message] again (same text, mentions and
  /// reply), then clears the failed one.
  Future<void> retryText(ChatMessage message) async {
    final body = message.body;
    if (body is! ChatBody_Text) return;
    await send(
      body.text,
      mentions: message.mentions,
      replyTo: message.reply?.originalId?.toInt(),
    );
    await core.deleteMessage(chatId, message.id);
    await _reload();
  }

  Future<void> resendVideo(int id) async {
    _lastId = await core.resendVideo(id);
    await _reload();
  }

  /// The user has seen this chat up to its newest message (the unread mark
  /// in the chat list).
  Future<void> markRead() async {
    try {
      await core.markChatRead(chatId);
    } on Object {
      // Not important enough to show; the mark moves on next time.
    }
  }

  /// The mention in message [id] was seen (on screen, or reached through
  /// the badge): the core forgets it (client-runtime: Unseen mentions).
  Future<void> markSeen(int id) async {
    if (!_unseen.contains(id) || !_marking.add(id)) return;
    try {
      await core.markMentionSeen(id);
      _unseen = [
        for (final u in _unseen)
          if (u != id) u,
      ];
      _changed();
    } finally {
      _marking.remove(id);
    }
  }

  /// Re-trusts the changed safety number of [notice]'s user (admin-recovery:
  /// Admin re-key forces peer re-trust). On admin devices the core also accepts
  /// a waiting key and re-adds the user (group-membership: Automatic add of new
  /// users). The identity is unverified until this is called.
  Future<bool> acknowledge(KeyChangedNotice notice) async {
    final done = await retrust(notice.user);
    notice.acknowledged = true;
    _changed();
    return done;
  }
}
