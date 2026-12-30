// A CoreService for widget tests (flutter-app design D7): no Rust, no server.
// Tests set its state, push events with [emit] and read [calls].
import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:vyajena/core/core_service.dart';

/// An in-memory core.
class FakeCoreService extends CoreService {
  FakeCoreService({this.storedUser, this.openFails});

  /// The user this device already has when the app opens.
  UserRef? storedUser;

  /// Thrown by [openCore], to show the failed state.
  Object? openFails;

  /// The advisory [serverAdvisory] returns (app-ui: Update nudge). Empty by
  /// default, so no nudge.
  UpdateAdvisory advisory = const UpdateAdvisory(
    latestAppVersion: '',
    minAppVersion: '',
    displayName: '',
  );

  /// Thrown by [serverAdvisory], to exercise the fail-open path.
  Object? advisoryFails;

  /// How many times [serverAdvisory] was read (a read, so not in [calls]).
  int advisoryChecks = 0;

  /// What [runningVersion] returns (the running app's `major.minor.patch`).
  String appVersion = '1.0.0';

  /// The user [register] and [completeLink] return.
  UserRef newUser = const UserRef(username: 'bob', serverId: 'chat');

  /// Every core call that acts, by name, in order (reads such as history,
  /// members or names are not recorded).
  final List<String> calls = [];

  /// What [history] returns.
  List<ChatMessage> messages = [];

  /// What [members] returns.
  List<MemberDevice> memberDevices = [];

  /// What [listInvites] returns.
  List<InviteInfo> invites = [];

  /// What [isAdmin] returns.
  bool admin = false;

  /// What [holdsIdentityKey] returns: whether this device holds the user
  /// identity key (the user's first device).
  bool holdsIdentity = false;

  /// The limit [textFits] applies, in UTF-16 code units.
  int maxTextLength = 1000;

  /// What [epoch] returns: null while this device is not in the group.
  BigInt? epochValue = BigInt.one;

  /// What [displayName] returns, by `user@server`; else the username.
  Map<String, String> displayNames = {};

  /// What [profile] returns, by `user@server`.
  Map<String, ProfileInfo> profiles = {};

  /// Errors a call throws, by call name (as in [calls]).
  Map<String, Object> fails = {};

  /// The texts [sendText] and [sendMessage] stored, in order.
  final List<String> sent = [];

  /// What [unseenMentions] returns; [markMentionSeen] removes from it.
  List<int> unseen = [];

  /// The arguments of the last calls that take one, by call name.
  final Map<String, Object?> args = {};

  /// Runs inside [startCore], as the real core emits catch-up events right
  /// after it starts (before any screen has drawn).
  void Function()? onStart;

  int _nextId = 1;

  /// A 1x1 PNG: what [thumbhashPreview] returns, so the blur is a real image,
  /// and the picture the fake's server holds.
  static final Uint8List blurPng = base64Decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  );

  /// The pictures this device has cached, by message id ([cachedImage]).
  final Map<int, Uint8List> cachedPictures = {};

  /// The pictures the server still has, by message id: what [downloadImage]
  /// downloads. A message not here has expired.
  final Map<int, Uint8List> piPictures = {};

  /// The pictures [sendImage] was given, in order.
  final List<Uint8List> sentPictures = [];

  /// The clips this device has cached, by message id: the path
  /// [cachedAudio] returns.
  final Map<int, String> cachedClips = {};

  /// The clips the server still has, by message id: what [downloadAudio]
  /// downloads. A message not here has expired.
  final Map<int, String> serverClips = {};

  /// The recordings [sendAudio] was given, in order.
  final List<Uint8List> sentRecordings = [];

  /// The clips this device has cached, by message id: the path [cachedVideo]
  /// returns.
  final Map<int, String> cachedVideoClips = {};

  /// The video clips the server still has, by message id: what [downloadVideo]
  /// downloads. A message not here has expired.
  final Map<int, String> serverVideoClips = {};

  /// The normalized clips [sendVideo] was given, in order.
  final List<Uint8List> sentVideos = [];

  /// A new local id, after every id in [messages].
  int _newId() {
    for (final m in messages) {
      if (m.id >= _nextId) _nextId = m.id + 1;
    }
    return _nextId++;
  }

  /// Pushes [event] as if the core emitted it. As in the core, a chat out of
  /// sync waits to be back until it is.
  void emit(CoreEvent event) {
    if (event case CoreEvent_OutOfSync(:final chatId)
        when !_dismissedReturns.contains(chatId)) {
      waitingReturns.putIfAbsent(
        chatId,
        () => const WaitingReturnView(needsApproval: false),
      );
    }
    if (event is CoreEvent_Rejoined) {
      waitingReturns.clear();
      _dismissedReturns.clear();
    }
    handleEvent(event);
  }

  void _call(String name, [Object? arg]) {
    calls.add(name);
    args[name] = arg;
    final error = fails[name];
    if (error != null) throw error;
  }

  /// A received picture from [sender], with an optional [caption]. The server
  /// still has it ([piPictures]) unless [expired]; it is not cached yet.
  ChatMessage receiveImage(
    UserRef sender, {
    String? caption,
    List<MentionSpan> mentions = const [],
    bool expired = false,
    int width = 640,
    int height = 480,
    int chatId = 0,
    CardView? card,
    Uint8List? thumbhash,
  }) {
    final id = _newId();
    final message = ChatMessage(
      id: id,
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.image(
        image: ImageView(
          width: width,
          height: height,
          thumbhash: thumbhash ?? Uint8List.fromList([1, 2, 3]),
          size: BigInt.from(1200 * 1024),
          caption: caption,
          state: expired ? MediaStatus.expired : MediaStatus.notDownloaded,
          card: card,
        ),
      ),
      mentions: mentions,
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    if (!expired) piPictures[id] = blurPng;
    emit(CoreEvent.message(message: message));
    return message;
  }

  /// A received voice message from [sender]. The server still has its clip
  /// ([serverClips]) unless [expired]; it is not cached yet.
  ChatMessage receiveAudio(
    UserRef sender, {
    bool expired = false,
    int durationMs = 7000,
    int chatId = 0,
  }) {
    final id = _newId();
    final message = ChatMessage(
      id: id,
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.audio(
        audio: AudioView(
          durationMs: durationMs,
          waveform: Uint8List.fromList([for (var i = 0; i < 64; i++) i * 4]),
          size: BigInt.from(21 * 1024),
          state: expired ? MediaStatus.expired : MediaStatus.notDownloaded,
        ),
      ),
      mentions: const [],
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    if (!expired) serverClips[id] = '/media/clip-$id.opus';
    emit(CoreEvent.message(message: message));
    return message;
  }

  /// A received video from [sender]. The server still has its clip
  /// ([serverVideoClips]) unless [expired]; it is not cached yet.
  ChatMessage receiveVideo(
    UserRef sender, {
    String? caption,
    List<MentionSpan> mentions = const [],
    bool expired = false,
    int durationMs = 12000,
    int width = 854,
    int height = 480,
    int chatId = 0,
  }) {
    final id = _newId();
    final message = ChatMessage(
      id: id,
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.video(
        video: VideoView(
          width: width,
          height: height,
          durationMs: durationMs,
          thumbhash: Uint8List.fromList([1, 2, 3]),
          size: BigInt.from(4 * 1024 * 1024),
          caption: caption,
          state: expired ? MediaStatus.expired : MediaStatus.notDownloaded,
        ),
      ),
      mentions: mentions,
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    if (!expired) serverVideoClips[id] = '/media/clip-$id.mp4';
    emit(CoreEvent.message(message: message));
    return message;
  }

  /// A received message from [sender], appended to [messages] and emitted
  /// as the core would. A message that [mentionsMe] is also listed in
  /// [unseen], as the core stores it.
  ChatMessage receive(
    UserRef sender,
    String text, {
    List<MentionSpan> mentions = const [],
    bool mentionsMe = false,
    ReplyQuote? reply,
    bool emitEvent = true,
    int chatId = 0,
  }) {
    final message = ChatMessage(
      id: _newId(),
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.text(text: text),
      mentions: mentions,
      mentionsMe: mentionsMe,
      reply: reply,
      acceptedAtMs: 1,
    );
    messages.add(message);
    if (mentionsMe) unseen.add(message.id);
    if (emitEvent) emit(CoreEvent.message(message: message));
    return message;
  }

  /// Sets the status of own message [id] and emits it as the core would.
  void setStatus(int id, SendState status) {
    messages = [
      for (final m in messages)
        if (m.id == id)
          ChatMessage(
            id: m.id,
            chatId: m.chatId,
            sender: m.sender,
            senderDevice: m.senderDevice,
            outgoing: m.outgoing,
            ownUser: m.ownUser,
            body: m.body,
            mentions: m.mentions,
            mentionsMe: m.mentionsMe,
            reply: m.reply,
            sentAtMs: m.sentAtMs,
            acceptedAtMs: status is SendState_Accepted ? 2 : m.acceptedAtMs,
            status: status,
          )
        else
          m,
    ];
    emit(CoreEvent.sendStatus(id: id, status: status));
  }

  /// Moves the picture of image message [id] to [state] ([MediaStatus]) and
  /// emits it as the core's status change does; the next history read shows it.
  void setMediaState(int id, MediaStatus state) {
    messages = [
      for (final m in messages)
        if (m.id == id && m.body is ChatBody_Image)
          ChatMessage(
            id: m.id,
            chatId: m.chatId,
            sender: m.sender,
            senderDevice: m.senderDevice,
            outgoing: m.outgoing,
            ownUser: m.ownUser,
            body: ChatBody.image(
              image: ImageView(
                width: (m.body as ChatBody_Image).image.width,
                height: (m.body as ChatBody_Image).image.height,
                thumbhash: (m.body as ChatBody_Image).image.thumbhash,
                size: (m.body as ChatBody_Image).image.size,
                caption: (m.body as ChatBody_Image).image.caption,
                state: state,
                card: (m.body as ChatBody_Image).image.card,
              ),
            ),
            mentions: m.mentions,
            mentionsMe: m.mentionsMe,
            reply: m.reply,
            sentAtMs: m.sentAtMs,
            acceptedAtMs: m.acceptedAtMs,
            status: m.status,
          )
        else
          m,
    ];
  }

  @override
  Future<void> openCore() async {
    calls.add('open');
    final error = openFails;
    if (error != null) throw error;
  }

  @override
  Future<void> startCore() async {
    calls.add('start');
    onStart?.call();
  }

  @override
  Future<UpdateAdvisory> serverAdvisory() async {
    // A read (GetServerInfo), so it is counted, not added to [calls].
    advisoryChecks++;
    final error = advisoryFails;
    if (error != null) throw error;
    return advisory;
  }

  @override
  Future<String> runningVersion() async => appVersion;

  @override
  Future<void> stopCore() async => calls.add('stop');

  @override
  Future<void> deleteAccountCore() async => _call('deleteAccount');

  @override
  Future<void> logoutCore() async => _call('logout');

  @override
  Future<bool> holdsIdentityKey() async => holdsIdentity;

  @override
  Future<void> reconnectNow() async => calls.add('reconnectNow');

  @override
  Future<void> requestResync() async => calls.add('requestResync');

  /// What [readdQuestions] returns.
  List<ReaddQuestionView> readdQuestionList = [];

  /// What [waitingReturn] returns per chat.
  final Map<int, WaitingReturnView> waitingReturns = {};

  /// What [returnSetting] returns per chat.
  final Map<int, ReturnSettingView> returnSettings = {};

  /// What [awayMembers] returns per chat.
  final Map<int, List<UserRef>> awayUsers = {};

  @override
  Future<List<ReaddQuestionView>> readdQuestions() async => readdQuestionList;

  @override
  Future<void> dismissReadd(int chatId, String device) async {
    _call('dismissReadd', [chatId, device]);
    readdQuestionList = [
      for (final q in readdQuestionList)
        if (q.chatId != chatId || q.device != device) q,
    ];
  }

  @override
  Future<WaitingReturnView?> waitingReturn(int chatId) async =>
      waitingReturns[chatId];

  /// The chats whose banner the user put away until this device is back.
  final Set<int> _dismissedReturns = {};

  @override
  Future<void> dismissWaitingReturn(int chatId) async {
    _call('dismissWaitingReturn', chatId);
    _dismissedReturns.add(chatId);
    waitingReturns.remove(chatId);
  }

  @override
  Future<ReturnSettingView?> returnSetting(int chatId) async =>
      returnSettings[chatId];

  @override
  Future<void> setAutoReturn(int chatId, bool on) async {
    _call('setAutoReturn', [chatId, on]);
    final before = returnSettings[chatId];
    if (before == null) return;
    returnSettings[chatId] = ReturnSettingView(
      autoReturn: on,
      isAdmin: before.isAdmin,
      needsUpdate: before.needsUpdate,
    );
  }

  @override
  Future<List<UserRef>> awayMembers(int chatId) async =>
      awayUsers[chatId] ?? const [];

  /// Set to throw from [confirmReadd], to exercise the prompt's error path.
  Object? confirmReaddError;

  @override
  Future<void> confirmReadd(int chatId, String device) async {
    calls.add('confirmReadd chat=$chatId device=$device');
    final error = confirmReaddError;
    if (error != null) throw error;
    readdQuestionList = [
      for (final q in readdQuestionList)
        if (q.chatId != chatId || q.device != device)
          q
        else
          ReaddQuestionView(
            chatId: q.chatId,
            user: q.user,
            device: q.device,
            agreed: true,
            askedAtMs: q.askedAtMs,
          ),
    ];
  }

  @override
  Future<UserRef?> userId() async => storedUser;

  @override
  Future<String?> deviceId() async => storedUser == null ? null : 'ab12';

  @override
  InvitePreview parseInvite(String text) {
    calls.add('parseInvite');
    if (!text.startsWith('vyajena-invite:')) {
      throw const CoreError(
        kind: CoreErrorKind.invalidPayload,
        message: 'not an invite',
      );
    }
    return InvitePreview(user: newUser, relayAddress: '127.0.0.1:8443');
  }

  @override
  bool textFits(String text) => text.length <= maxTextLength;

  @override
  Future<UserRef> register(String inviteText) async {
    _call('register', inviteText);
    storedUser = newUser;
    await becameUser(newUser);
    return newUser;
  }

  @override
  Future<String> linkRequest() async {
    _call('linkRequest');
    return 'vyajena-link:request';
  }

  @override
  Future<UserRef> completeLink(String approvalText) async {
    _call('completeLink', approvalText);
    storedUser = newUser;
    await becameUser(newUser);
    return newUser;
  }

  @override
  Future<String> approveLink(String requestText) async {
    _call('approveLink', requestText);
    return 'vyajena-approval:approval';
  }

  /// What [ownDevices] and [refreshOwnDevices] return.
  List<OwnDeviceView> ownDeviceList = [];

  @override
  Future<List<OwnDeviceView>> ownDevices() async => ownDeviceList;

  @override
  Future<List<OwnDeviceView>> refreshOwnDevices() async {
    _call('refreshOwnDevices');
    return ownDeviceList;
  }

  @override
  Future<List<DeviceNameView>> deviceNames() async => [
    for (final d in ownDeviceList)
      if (d.name case final name?) DeviceNameView(device: d.device, name: name),
  ];

  @override
  Future<void> renameDevice(String device, String name) async {
    _call('renameDevice', [device, name]);
    ownDeviceList = [
      for (final d in ownDeviceList)
        if (d.device != device)
          d
        else
          OwnDeviceView(
            device: d.device,
            name: name,
            thisDevice: d.thisDevice,
            createdAtMs: d.createdAtMs,
            lastSeenAtMs: d.lastSeenAtMs,
            paused: d.paused,
            holdsIdentityKey: d.holdsIdentityKey,
          ),
    ];
    emit(const CoreEvent.deviceNamesChanged());
  }

  @override
  Future<void> revokeDevice(String device) async {
    _call('revokeDevice', device);
    ownDeviceList = [
      for (final d in ownDeviceList)
        if (d.device != device) d,
    ];
    // The revoked device leaves the group, so a later [members] no longer
    // lists it (so a screen that reloads sees it gone).
    memberDevices = [
      for (final m in memberDevices)
        if (m.device != device) m,
    ];
  }

  @override
  Future<void> setPushToken(PushPlatform platform, String token) async =>
      _call('setPushToken', (platform, token));

  @override
  Future<void> clearPushToken() async => _call('clearPushToken');

  /// What [hasUnsent] answers.
  bool unsent = false;

  @override
  Future<bool> hasUnsent() async => unsent;

  @override
  Future<List<ChatMessage>> history(int limit) => historyIn(0, limit);

  /// Every ([chatId], [limit]) passed to [historyIn], in call order — tests
  /// assert the chat list only re-queries the previews it must
  /// (chat-list-performance). The list uses `limit: 1`; a chat screen/model
  /// uses a larger limit, so tests filter on the limit to isolate the list.
  final List<({int chatId, int limit})> historyInCalls = [];

  @override
  Future<List<ChatMessage>> historyIn(int chatId, int limit) async {
    historyInCalls.add((chatId: chatId, limit: limit));
    final inChat = [
      for (final m in messages)
        // moderation: A blocked user is hidden — a blocked sender's messages are
        // omitted from the displayed history (own messages are never hidden).
        if (m.chatId == chatId &&
            (m.ownUser || !blocked.containsKey(_key(m.sender))))
          m,
    ];
    final start = inChat.length > limit ? inChat.length - limit : 0;
    return inChat.sublist(start);
  }

  @override
  Future<ChatMessage?> message(int id) async {
    for (final message in messages) {
      if (message.id == id) return message;
    }
    return null;
  }

  /// The user's own species, which [react] puts on an own reaction.
  PetSpecies? ownSpecies = PetSpecies.raccoon;

  /// Puts [reactions] on message [id], as others' reactions arrive.
  void setReactions(int id, List<ReactionView> reactions) {
    final index = messages.indexWhere((m) => m.id == id);
    final m = messages[index];
    messages[index] = ChatMessage(
      id: m.id,
      chatId: m.chatId,
      sender: m.sender,
      senderDevice: m.senderDevice,
      outgoing: m.outgoing,
      ownUser: m.ownUser,
      body: m.body,
      mentions: m.mentions,
      mentionsMe: m.mentionsMe,
      reply: m.reply,
      sentAtMs: m.sentAtMs,
      acceptedAtMs: m.acceptedAtMs,
      status: m.status,
      reactions: reactions,
    );
    emit(CoreEvent.reactionsChanged(chatId: m.chatId));
  }

  @override
  Future<void> react(int chatId, int id, ReactionPose pose) async {
    _call('react', (chatId: chatId, id: id, pose: pose));
    final before = messages.firstWhere((m) => m.id == id).reactions;
    final same = before.any((r) => r.own && r.pose == pose);
    setReactions(id, [
      for (final r in before)
        if (!r.own) r,
      if (!same)
        ReactionView(
          user: storedUser!,
          own: true,
          pose: pose,
          species: ownSpecies,
        ),
    ]);
  }

  /// Every [reactionSprite] request, in order.
  final List<(PetSpecies, ReactionPose)> reactionSprites = [];

  @override
  PetSprite reactionSprite(PetSpecies species, ReactionPose pose) {
    reactionSprites.add((species, pose));
    return PetSprite(
      size: 2,
      palette: Uint32List.fromList([0, 0xFF17112E]),
      frames: [
        Uint8List.fromList([1, 0, 0, 0]),
      ],
      frameMs: 1000,
    );
  }

  /// Whether a [deleteMessage] marks the tombstone "by the admin"; tests set it
  /// for an admin deleting another user's message in a group.
  bool deleteByAdmin = false;

  /// The id of the last delete queued for a delivered message.
  int? lastQueuedDelete;

  @override
  Future<int> deleteMessage(int chatId, int id) async {
    _call('deleteMessage', (chatId: chatId, id: id));
    final index = messages.indexWhere((m) => m.id == id);
    if (index == -1) {
      throw const CoreError(
        kind: CoreErrorKind.noSuchMessage,
        message: 'no such message',
      );
    }
    final original = messages[index];
    // A sender clearing their OWN unsent (sending/failed/out-of-sync) message:
    // the real core removes it with no tombstone (message-deletion: a sender
    // clears their own unsent message). The chat model reloads after the call.
    final unsent =
        original.outgoing &&
        (original.status is SendState_Sending ||
            original.status is SendState_Failed ||
            original.status is SendState_OutOfSync);
    if (unsent) {
      messages.removeAt(index);
      return id;
    }
    // A delete is final, DMs included: the message becomes a tombstone, with
    // nothing kept to reveal.
    messages[index] = ChatMessage(
      id: original.id,
      chatId: original.chatId,
      sender: original.sender,
      senderDevice: original.senderDevice,
      outgoing: original.outgoing,
      ownUser: original.ownUser,
      body: ChatBody.deleted(byAdmin: deleteByAdmin),
      mentions: const [],
      mentionsMe: false,
      reply: null,
      sentAtMs: original.sentAtMs,
      acceptedAtMs: original.acceptedAtMs,
      status: original.status,
    );
    emit(CoreEvent.message(message: messages[index]));
    return lastQueuedDelete = _newId();
  }

  @override
  Future<int> sendText(String text) async {
    _call('sendText', text);
    return _storeOwn(text, const [], null, 0);
  }

  @override
  Future<int> sendMessage(
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  }) async {
    _call('sendMessage', (text: text, mentions: mentions, replyTo: replyTo));
    ReplyQuote? reply;
    if (replyTo != null) {
      final original = await message(replyTo);
      if (original == null) {
        throw const CoreError(
          kind: CoreErrorKind.noSuchMessage,
          message: 'no such message',
        );
      }
      final body = original.body;
      reply = ReplyQuote(
        to: original.sender,
        quote: body is ChatBody_Text ? body.text : '',
        kind: switch (body) {
          ChatBody_Image() => ReplyKind.image,
          ChatBody_Audio() => ReplyKind.audio,
          _ => ReplyKind.text,
        },
        durationMs: body is ChatBody_Audio ? body.audio.durationMs : 0,
        thumbhash: body is ChatBody_Image ? body.image.thumbhash : Uint8List(0),
        originalId: original.id,
        originalDeleted: body is ChatBody_Deleted,
      );
    }
    return _storeOwn(text, mentions, reply, 0);
  }

  @override
  Future<int> sendMessageIn(
    int chatId,
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  }) async {
    _call('sendMessageIn', (chatId: chatId, text: text, mentions: mentions));
    return _storeOwn(text, mentions, null, chatId);
  }

  int _storeOwn(
    String text,
    List<MentionSpan> mentions,
    ReplyQuote? reply,
    int chatId,
  ) {
    sent.add(text);
    final id = _newId();
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.text(text: text),
        mentions: mentions,
        mentionsMe: false,
        reply: reply,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  @override
  Future<int> sendImage(
    Uint8List picked, {
    int chatId = 0,
    String? caption,
    List<MentionSpan> mentions = const [],
  }) async {
    _call('sendImage', (chatId: chatId, caption: caption, mentions: mentions));
    sentPictures.add(picked);
    final id = _newId();
    cachedPictures[id] = picked;
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.image(
          image: ImageView(
            width: 640,
            height: 480,
            thumbhash: Uint8List.fromList([1, 2, 3]),
            size: BigInt.from(1200 * 1024),
            caption: caption,
            state: MediaStatus.available,
          ),
        ),
        mentions: mentions,
        mentionsMe: false,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  /// What [cardFromLink] finds, by link; a link not here gives nothing.
  final Map<String, CardDefaultsView> cardPages = {};

  /// Holds [cardFromLink] back until it completes, when set.
  Completer<void>? cardGate;

  @override
  Future<CardDefaultsView> cardFromLink(String link) async {
    _call('cardFromLink', link);
    if (!link.startsWith('https://')) {
      throw const CoreError(
        kind: CoreErrorKind.invalidCardLink,
        message: 'the link must start with https://',
      );
    }
    await cardGate?.future;
    final page = cardPages[link];
    return CardDefaultsView(
      caption: page?.caption,
      picture: page?.picture,
      link: cardLink(link),
    );
  }

  @override
  Future<int> sendCard({
    int chatId = 0,
    Uint8List? picture,
    String? caption,
    String? link,
    String? note,
  }) async {
    _call('sendCard', (
      chatId: chatId,
      picture: picture,
      caption: caption,
      link: link,
      note: note,
    ));
    final id = _newId();
    cachedPictures[id] = picture ?? blurPng;
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.image(
          image: ImageView(
            width: 512,
            height: 512,
            thumbhash: Uint8List.fromList([1, 2, 3]),
            size: BigInt.from(40 * 1024),
            caption: caption,
            state: MediaStatus.available,
            card: CardView(
              link: link == null ? null : cardLink(link),
              note: note,
              tiltMillidegrees: 2000,
            ),
          ),
        ),
        mentions: const [],
        mentionsMe: false,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  static CardLinkView cardLink(String link) {
    final host = Uri.parse(link).host;
    return CardLinkView(
      url: link,
      host: host,
      plays: host.endsWith('spotify.com'),
    );
  }

  @override
  Future<Uint8List> downloadImage(int id) async {
    _call('downloadImage', id);
    final cached = cachedPictures[id];
    if (cached != null) return cached;
    final picture = piPictures[id];
    if (picture == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaExpired,
        message: 'the picture has expired',
      );
    }
    cachedPictures[id] = picture;
    setMediaState(id, MediaStatus.available);
    return picture;
  }

  @override
  Future<Uint8List?> cachedImage(int id) async => cachedPictures[id];

  @override
  Future<int> resendImage(int id) async {
    _call('resendImage', id);
    final picture = cachedPictures[id];
    if (picture == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaNotOnDevice,
        message: 'not on this device',
      );
    }
    return sendImage(picture);
  }

  /// The ThumbHash the fake marks as transparent, so
  /// [thumbhashIsTransparent] reports a sticker.
  static final Uint8List stickerThumbhash = Uint8List.fromList([7, 7, 7]);

  /// The cutouts [sendSticker] was given, in order.
  final List<({StickerSource source, int width, int height, Uint8List rgba})>
  sentStickers = [];

  /// The text of every sticker sent or saved, in order; null for none.
  final List<StickerText?> stickerTexts = [];

  /// The sound of every video sticker sent or saved, in order; null for none.
  final List<Uint8List?> stickerSounds = [];

  /// The sound files of video sticker messages, by id. While it is empty no sticker
  /// has sound.
  final Map<int, String> soundFiles = {};

  @override
  bool stickerHasSound(Uint8List webp) => soundFiles.isNotEmpty;

  @override
  Future<String?> stickerSound(int id) async => soundFiles[id];

  /// What [stickerText] finds, by the first byte of the picture.
  final Map<int, String> writtenOn = {};

  @override
  String? stickerText(Uint8List webp) =>
      webp.isEmpty ? null : writtenOn[webp.first];

  @override
  Future<int> sendSticker(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
    int chatId = 0,
  }) async {
    stickerTexts.add(text);
    _call('sendSticker', (chatId: chatId, source: source, w: width, h: height));
    sentStickers.add((
      source: source,
      width: width,
      height: height,
      rgba: rgba,
    ));
    final id = _newId();
    cachedPictures[id] = rgba;
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.image(
          image: ImageView(
            width: width,
            height: height,
            thumbhash: stickerThumbhash,
            size: BigInt.from(40 * 1024),
            state: MediaStatus.available,
          ),
        ),
        mentions: const [],
        mentionsMe: false,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  /// The pictures [sendVideoSticker] was given, in order.
  final List<({int chatId, int edge, Uint8List rgba})> sentVideoStickers = [];

  @override
  Future<int> sendVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
    int chatId = 0,
  }) async {
    stickerTexts.add(text);
    stickerSounds.add(sound);
    _call('sendVideoSticker', (chatId: chatId, edge: edge));
    sentVideoStickers.add((chatId: chatId, edge: edge, rgba: rgba));
    return _newId();
  }

  /// A received sticker (a transparent image) from [sender].
  ChatMessage receiveSticker(UserRef sender, {int chatId = 0}) {
    final id = _newId();
    final message = ChatMessage(
      id: id,
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.image(
        image: ImageView(
          width: 240,
          height: 240,
          thumbhash: stickerThumbhash,
          size: BigInt.from(40 * 1024),
          state: MediaStatus.notDownloaded,
        ),
      ),
      mentions: const [],
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    piPictures[id] = blurPng;
    emit(CoreEvent.message(message: message));
    return message;
  }

  @override
  bool thumbhashIsTransparent(Uint8List thumbhash) =>
      thumbhash.length == stickerThumbhash.length &&
      thumbhash.every((b) => b == stickerThumbhash.first);

  // --- Sticker library (sticker-library). An in-memory stand-in for the
  // device-local store; [savedLibrary] is front-first, as [savedStickers]
  // returns it. ---

  /// The saved stickers, front first (newest on top).
  final List<({int id, int width, int height, Uint8List webp})> savedLibrary =
      [];
  int _nextStickerId = 1;

  int _addSaved(int width, int height, Uint8List webp) {
    final id = _nextStickerId++;
    savedLibrary.insert(0, (id: id, width: width, height: height, webp: webp));
    return id;
  }

  @override
  Future<int> saveStickerCutout(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
  }) async {
    stickerTexts.add(text);
    _call('saveStickerCutout', (source: source, w: width, h: height));
    return _addSaved(width, height, rgba);
  }

  @override
  Future<int> saveVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
  }) async {
    stickerTexts.add(text);
    stickerSounds.add(sound);
    _call('saveVideoSticker', edge);
    return _addSaved(edge, edge, rgba);
  }

  @override
  Future<int> saveStickerImported(Uint8List image) async {
    _call('saveStickerImported', image.length);
    return _addSaved(0, 0, image);
  }

  @override
  Future<int> saveStickerFromMessage(int id) async {
    _call('saveStickerFromMessage', id);
    final webp = cachedPictures[id] ?? piPictures[id] ?? blurPng;
    return _addSaved(0, 0, webp);
  }

  @override
  Future<List<SavedStickerView>> savedStickers() async {
    _call('savedStickers');
    return [
      for (final s in savedLibrary)
        SavedStickerView(
          id: s.id,
          width: s.width,
          height: s.height,
          thumbhash: stickerThumbhash,
          addedAtMs: 1,
        ),
    ];
  }

  @override
  Future<Uint8List> savedStickerImage(int id) async {
    _call('savedStickerImage', id);
    return savedLibrary.firstWhere((s) => s.id == id).webp;
  }

  @override
  Future<void> deleteSavedSticker(int id) async {
    _call('deleteSavedSticker', id);
    savedLibrary.removeWhere((s) => s.id == id);
  }

  @override
  Future<void> reorderSavedStickers(List<int> ids) async {
    _call('reorderSavedStickers', ids);
    savedLibrary.sort((a, b) => ids.indexOf(a.id).compareTo(ids.indexOf(b.id)));
  }

  @override
  Future<int> sendSavedSticker(int id, {int chatId = 0}) async {
    _call('sendSavedSticker', (id: id, chatId: chatId));
    final s = savedLibrary.firstWhere((e) => e.id == id);
    final msgId = _newId();
    cachedPictures[msgId] = s.webp;
    messages.add(
      ChatMessage(
        id: msgId,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.image(
          image: ImageView(
            width: s.width,
            height: s.height,
            thumbhash: stickerThumbhash,
            size: BigInt.from(40 * 1024),
            state: MediaStatus.available,
          ),
        ),
        mentions: const [],
        mentionsMe: false,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return msgId;
  }

  @override
  Future<int> sendAudio(Uint8List wav, {int chatId = 0, int? replyTo}) async {
    _call('sendAudio', chatId);
    sentRecordings.add(wav);
    final id = _newId();
    cachedClips[id] = '/media/clip-$id.opus';
    ReplyQuote? reply;
    if (replyTo != null) {
      ChatMessage? original;
      for (final m in messages) {
        if (m.id == replyTo) {
          original = m;
          break;
        }
      }
      if (original != null) {
        final body = original.body;
        reply = ReplyQuote(
          to: original.sender,
          quote: body is ChatBody_Text ? body.text : '',
          kind: switch (body) {
            ChatBody_Image() => ReplyKind.image,
            ChatBody_Audio() => ReplyKind.audio,
            _ => ReplyKind.text,
          },
          durationMs: body is ChatBody_Audio ? body.audio.durationMs : 0,
          thumbhash: body is ChatBody_Image
              ? body.image.thumbhash
              : Uint8List(0),
          originalId: original.id,
          originalDeleted: body is ChatBody_Deleted,
        );
      }
    }
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.audio(
          audio: AudioView(
            durationMs: 3000,
            waveform: Uint8List.fromList([10, 80, 255, 120]),
            size: BigInt.from(9 * 1024),
            state: MediaStatus.available,
          ),
        ),
        mentions: const [],
        mentionsMe: false,
        reply: reply,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  @override
  Future<String> downloadAudio(int id) async {
    _call('downloadAudio', id);
    final cached = cachedClips[id];
    if (cached != null) return cached;
    final clip = serverClips[id];
    if (clip == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaExpired,
        message: 'the voice message has expired',
      );
    }
    cachedClips[id] = clip;
    return clip;
  }

  @override
  Future<String?> cachedAudio(int id) async => cachedClips[id];

  @override
  Future<int> resendAudio(int id) async {
    _call('resendAudio', id);
    if (cachedClips[id] == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaNotOnDevice,
        message: 'not on this device',
      );
    }
    return sendAudio(Uint8List(0));
  }

  @override
  Future<int> sendVideo(
    Uint8List mp4, {
    int chatId = 0,
    required int durationMs,
    required int width,
    required int height,
    Uint8List? firstFrameRgba,
    int frameWidth = 0,
    int frameHeight = 0,
    String? caption,
    List<MentionSpan> mentions = const [],
  }) async {
    _call('sendVideo', (
      chatId: chatId,
      durationMs: durationMs,
      caption: caption,
      mentions: mentions,
    ));
    sentVideos.add(mp4);
    final id = _newId();
    cachedVideoClips[id] = '/media/clip-$id.mp4';
    messages.add(
      ChatMessage(
        id: id,
        chatId: chatId,
        sender: storedUser ?? newUser,
        senderDevice: 'ab12',
        outgoing: true,
        ownUser: true,
        body: ChatBody.video(
          video: VideoView(
            width: width,
            height: height,
            durationMs: durationMs,
            thumbhash: Uint8List.fromList([1, 2, 3]),
            size: BigInt.from(mp4.length),
            caption: caption,
            state: MediaStatus.available,
          ),
        ),
        mentions: mentions,
        mentionsMe: false,
        sentAtMs: 1,
        status: const SendState.sending(),
      ),
    );
    return id;
  }

  @override
  Future<String> downloadVideo(int id) async {
    _call('downloadVideo', id);
    final cached = cachedVideoClips[id];
    if (cached != null) return cached;
    final clip = serverVideoClips[id];
    if (clip == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaExpired,
        message: 'the video has expired',
      );
    }
    cachedVideoClips[id] = clip;
    return clip;
  }

  @override
  Future<String?> cachedVideo(int id) async => cachedVideoClips[id];

  @override
  Future<int> forwardMedia(int id, int chatId) async {
    _call('forwardMedia', (id: id, chatId: chatId));
    final message = messages.firstWhere((m) => m.id == id);
    message.body is ChatBody_Video
        ? await downloadVideo(id)
        : await downloadImage(id);
    return _newId();
  }

  @override
  Future<GalleryImageView> galleryImage(int id) async {
    _call('galleryImage', id);
    return GalleryImageView(bytes: await downloadImage(id), png: false);
  }

  @override
  Future<int> resendVideo(int id) async {
    _call('resendVideo', id);
    if (cachedVideoClips[id] == null) {
      throw const CoreError(
        kind: CoreErrorKind.mediaNotOnDevice,
        message: 'not on this device',
      );
    }
    return sendVideo(Uint8List(0), durationMs: 12000, width: 854, height: 480);
  }

  @override
  Uint8List? thumbhashPreview(Uint8List thumbhash) => blurPng;

  /// The pet the fake core reports: a living raccoon by default, so the many
  /// tests that are not about the pet never meet the pick-a-pet screen.
  PetView pet = const PetView(
    status: PetStatus.alive,
    species: PetSpecies.raccoon,
    name: 'Pip',
    animation: PetAnimation.idle,
    fullness: 0.5,
  );

  /// Whether the fake core reports pet nudges as on.
  bool petNudgesOn = false;

  /// When the fake core says the pet turns hungry (null: never connected).
  DateTime? petHungry;

  /// Every [pickPet] call, in order.
  final List<(PetSpecies, String)> pickedPets = [];

  /// The `appActive` flag of every [petState] call, in order.
  final List<bool> petStateCalls = [];

  @override
  Future<PetView> petState(bool appActive) async {
    petStateCalls.add(appActive);
    return pet;
  }

  @override
  Future<void> pickPet(PetSpecies species, String name) async {
    pickedPets.add((species, name));
    pet = PetView(
      status: PetStatus.alive,
      species: species,
      name: name,
      animation: PetAnimation.idle,
      fullness: 0.5,
    );
  }

  @override
  Future<bool> petNotifications() async => petNudgesOn;

  @override
  Future<void> setPetNotifications(bool on) async => petNudgesOn = on;

  bool petSharingOn = false;

  @override
  Future<bool> petSharing() async => petSharingOn;

  @override
  Future<void> setPetSharing(bool on) async => petSharingOn = on;

  /// no-games: whether this user has every game off, the users who do, the
  /// unfinished games turning Pipopipette off resigns, and the game groups this
  /// user administers.
  bool gamesOffOn = false;
  final Set<String> gamesOffUsers = {};
  List<UnfinishedGameView> unfinished = [];
  List<String> administeredGameGroups = [];
  int gamesResigned = 0;

  /// no-games: Each game has its own switch. Whether this user has
  /// Pipopipette off and Vyrds on, the users who do, the games the server's
  /// referee plays, and how often a switch was set.
  bool pipopipetteOffOn = false;
  bool vyrdsOn = false;
  final Set<String> pipopipetteOffUsers = {};
  final Set<String> vyrdsUsers = {};
  Set<GameName> offeredGames = {GameName.pipopipette};
  int gameSwitchesSet = 0;

  @override
  Future<bool> gameOffered(GameName game) async =>
      gamesOfferedOn && offeredGames.contains(game);

  @override
  Future<bool> plays(GameName game) async =>
      !gamesOffOn &&
      switch (game) {
        GameName.pipopipette => !pipopipetteOffOn,
        GameName.vyrds => vyrdsOn,
      };

  @override
  Future<bool> userPlays(UserRef user, GameName game) async =>
      !gamesOffUsers.contains(user.username) &&
      switch (game) {
        GameName.pipopipette => !pipopipetteOffUsers.contains(user.username),
        GameName.vyrds => vyrdsUsers.contains(user.username),
      };

  @override
  Future<void> setGameOn(GameName game, bool on) async {
    gameSwitchesSet += 1;
    final pipopipette = game == GameName.pipopipette
        ? on
        : await plays(GameName.pipopipette);
    final vyrds = game == GameName.vyrds ? on : await plays(GameName.vyrds);
    final allOff = !pipopipette && !vyrds;
    if (allOff && !gamesOffOn && administeredGameGroups.isNotEmpty) {
      throw StateError('a game group admin');
    }
    if (!pipopipette && await plays(GameName.pipopipette)) {
      gamesResigned += unfinished.length;
      unfinished = [];
    }
    if (!vyrds && await plays(GameName.vyrds)) {
      vyrdsResigned += unfinishedVyrds.length;
      unfinishedVyrds = [];
    }
    gamesOffOn = allOff;
    pipopipetteOffOn = !pipopipette;
    vyrdsOn = vyrds;
  }

  /// Whether the server offers games (names a referee).
  bool gamesOfferedOn = true;

  @override
  Future<bool> gamesOffered() async => gamesOfferedOn;

  /// Whether the server takes games in channels.
  bool channelGamesOfferedOn = true;

  @override
  Future<bool> channelGamesOffered() async =>
      gamesOfferedOn && channelGamesOfferedOn;

  @override
  Future<List<UnfinishedGameView>> unfinishedGames() async => unfinished;

  /// vyrds-games: the unfinished Vyrds games turning Vyrds off resigns, and
  /// how many it resigned.
  List<UnfinishedGameView> unfinishedVyrds = [];
  int vyrdsResigned = 0;

  @override
  Future<List<UnfinishedGameView>> unfinishedVyrdsGames() async =>
      unfinishedVyrds;

  @override
  Future<List<String>> gameGroupsAdministered() async => administeredGameGroups;

  @override
  Future<DateTime?> petHungryAt() async => petHungry;

  /// Every [petSprite] request, in order.
  final List<(PetSpecies, PetAnimation)> petSprites = [];

  /// A 2x2 sprite with the real frame counts: one outline pixel per frame,
  /// in a different corner each, so the frames differ.
  @override
  PetSprite petSprite(PetSpecies species, PetAnimation animation) {
    petSprites.add((species, animation));
    final count = animation == PetAnimation.idle ? 4 : 2;
    return PetSprite(
      size: 2,
      palette: Uint32List.fromList([0, 0xFF17112E]),
      frames: [
        for (var i = 0; i < count; i++)
          Uint8List.fromList([for (var p = 0; p < 4; p++) p == i ? 1 : 0]),
      ],
      frameMs: 250,
    );
  }

  @override
  Future<List<int>> unseenMentions() => unseenMentionsIn(0);

  @override
  Future<List<int>> unseenMentionsIn(int chatId) async => [
    for (final m in messages)
      if (m.chatId == chatId && unseen.contains(m.id)) m.id,
  ];

  /// What [dmsAvailable] returns.
  bool dms = true;

  /// The lobby's `lastMessageAtMs` in [chats] (null: nothing said yet).
  int? lobbyLastMessageAtMs;

  /// Whether the lobby has no history from before this device joined
  /// (app-ui: A joining device makes missing history clear).
  bool lobbyHistoryFloor = false;

  /// The DMs [chats] lists after the group, as the core lists them.
  List<ChatSummary> dmChats = [];

  @override
  Future<bool> dmsAvailable() async => dms;

  /// The conversations muted individually (notification-prefs: Mute a
  /// conversation). Chat id 0 is the lobby.
  final Set<int> mutedChats = {};

  /// Whether whole-app mute is on (notification-prefs: Mute the whole app).
  bool appMutedValue = false;

  /// `summary` with its `muted` flag taken from [mutedChats].
  ChatSummary _withMuteState(ChatSummary summary) => ChatSummary(
    chatId: summary.chatId,
    kind: summary.kind,
    unread: summary.unread,
    countsInTotal: !mutedChats.contains(summary.chatId) && _open(summary.kind),
    unseenMentions: summary.unseenMentions,
    lastMessageAtMs: summary.lastMessageAtMs,
    muted: mutedChats.contains(summary.chatId),
    historyFloor: summary.historyFloor,
  );

  /// Whether a chat is not closed (local-notifications: One unread rule).
  static bool _open(ChatKindInfo kind) => switch (kind) {
    ChatKindInfo_Group(:final closed) ||
    ChatKindInfo_Dm(:final closed) => !closed,
    _ => true,
  };

  @override
  Future<List<ChatSummary>> chats() async => [
    if (epochValue != null)
      ChatSummary(
        chatId: 0,
        kind: const ChatKindInfo.lobby(),
        unread: 0,
        countsInTotal: !mutedChats.contains(0),
        unseenMentions: (await unseenMentionsIn(0)).length,
        lastMessageAtMs: lobbyLastMessageAtMs,
        muted: mutedChats.contains(0),
        historyFloor: lobbyHistoryFloor,
      ),
    for (final c in groupChats) _withMuteState(c),
    // channels: Joined channels in the chat list.
    for (final c in channelList)
      if (c.joined)
        ChatSummary(
          chatId: c.chatId,
          kind: ChatKindInfo.channel(name: c.name, archived: c.archived),
          unread: c.unread,
          countsInTotal: !c.archived,
          unseenMentions: 0,
          lastMessageAtMs: c.lastMessageAtMs,
          muted: false,
          historyFloor: false,
        ),
    // moderation: A blocked user is hidden — a DM with a blocked peer is hidden
    // from the chat list; it reappears on unblock.
    for (final c in dmChats)
      if (!_peerBlocked(c)) _withMuteState(c),
  ];

  /// Whether chat summary [c] is a DM with a blocked peer.
  bool _peerBlocked(ChatSummary c) => switch (c.kind) {
    ChatKindInfo_Dm(:final peer) => blocked.containsKey(_key(peer)),
    _ => false,
  };

  /// What [setConversationMuted] and [setAppMuted] throw, to test a failure.
  Object? setMuteError;

  @override
  Future<void> setConversationMuted(int chatId, bool muted) async {
    _call('setConversationMuted', [chatId, muted]);
    final error = setMuteError;
    if (error != null) throw error;
    if (muted) {
      mutedChats.add(chatId);
    } else {
      mutedChats.remove(chatId);
    }
    emit(const CoreEvent.mutePrefsChanged());
  }

  @override
  Future<void> setAppMuted(bool muted) async {
    _call('setAppMuted', muted);
    final error = setMuteError;
    if (error != null) throw error;
    appMutedValue = muted;
    emit(const CoreEvent.mutePrefsChanged());
  }

  @override
  Future<bool> appMuted() async => appMutedValue;

  // --- Local notifications (change `smarter-notifications`) ---

  /// What [notificationSummary] returns (local-notifications: The device builds
  /// the notification locally).
  NotificationSummaryView summaryValue = const NotificationSummaryView(
    conversations: [],
    adminEvents: [],
    games: [],
    totalUnread: 0,
  );

  @override
  Future<NotificationSummaryView> notificationSummary() async {
    _call('notificationSummary');
    return summaryValue;
  }

  @override
  Future<void> clearAdminEvents(int upTo) async {
    _call('clearAdminEvents', upTo);
    summaryValue = NotificationSummaryView(
      conversations: summaryValue.conversations,
      adminEvents: [
        for (final e in summaryValue.adminEvents)
          if (e.id > upTo) e,
      ],
      games: summaryValue.games,
      totalUnread: summaryValue.totalUnread,
    );
  }

  @override
  Future<void> clearGameNotifications(List<GameNotificationRef> games) async {
    _call('clearGameNotifications', games);
    bool cleared(GameNotification g) => games.any(
      (r) => r.chatId == g.chatId && _bytesEqual(r.gameId, g.gameId),
    );
    summaryValue = NotificationSummaryView(
      conversations: summaryValue.conversations,
      adminEvents: summaryValue.adminEvents,
      games: [
        for (final g in summaryValue.games)
          if (!cleared(g)) g,
      ],
      totalUnread: summaryValue.totalUnread,
    );
  }

  static bool _bytesEqual(List<int> a, List<int> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }

  // --- Moderation (block + report; change `report-and-block`) ---

  /// The users blocked on this device, keyed by `username@serverId`
  /// (moderation: Block a user).
  final Map<String, UserRef> blocked = {};

  /// The last report sent via [reportMessage] / [reportUser], for tests.
  ReportView? lastReport;

  @override
  Future<void> blockUser(UserRef user) async {
    _call('blockUser', user);
    blocked[_key(user)] = user;
  }

  @override
  Future<void> unblockUser(UserRef user) async {
    _call('unblockUser', user);
    blocked.remove(_key(user));
  }

  @override
  Future<bool> isBlocked(UserRef user) async => blocked.containsKey(_key(user));

  @override
  Future<List<UserRef>> blockedUsers() async => blocked.values.toList();

  @override
  Future<void> reportMessage(int id, String reason) async {
    _call('reportMessage', (id: id, reason: reason));
    final message = messages.firstWhere((m) => m.id.toInt() == id);
    final isDm =
        message.chatId.toInt() != 0 &&
        dmChats.any((c) => c.chatId == message.chatId.toInt());
    lastReport = ReportView(
      reported: message.sender,
      reason: reason,
      kind: isDm
          ? ReportKindInfo.dm(
              quote: switch (message.body) {
                ChatBody_Text(:final text) => text,
                _ => '',
              },
            )
          : const ReportKindInfo.group(groupId: '', msgId: ''),
    );
  }

  @override
  Future<void> reportUser(UserRef user, String reason) async {
    _call('reportUser', (user: user, reason: reason));
    lastReport = ReportView(
      reported: user,
      reason: reason,
      kind: const ReportKindInfo.user(),
    );
  }

  @override
  Future<ReportView?> parseReport(String text) async {
    final lines = text.split('\n');
    if (lines.isEmpty || lines.first.trim() != '[vyajena-report v1]') return null;
    String? reportedText;
    var reason = '';
    String? kindTag;
    var groupId = '';
    var msgId = '';
    var quote = '';
    for (final line in lines.skip(1)) {
      final i = line.indexOf(':');
      if (i < 0) continue;
      final key = line.substring(0, i).trim();
      final value = line.substring(i + 1).trim();
      switch (key) {
        case 'reported':
          reportedText = value;
        case 'reason':
          reason = value;
        case 'kind':
          kindTag = value;
        case 'group':
          groupId = value;
        case 'msg':
          msgId = value;
        case 'quote':
          quote = value;
      }
    }
    final at = reportedText?.indexOf('@') ?? -1;
    if (reportedText == null || at <= 0 || at == reportedText.length - 1) {
      return null;
    }
    final reported = UserRef(
      username: reportedText.substring(0, at),
      serverId: reportedText.substring(at + 1),
    );
    final kind = switch (kindTag) {
      'group' => ReportKindInfo.group(groupId: groupId, msgId: msgId),
      'dm' => ReportKindInfo.dm(quote: quote),
      'user' => const ReportKindInfo.user(),
      _ => null,
    };
    if (kind == null) return null;
    return ReportView(reported: reported, reason: reason, kind: kind);
  }

  // --- Presence (manual-presence; change `manual-presence`) ---

  /// This user's own manual flag (manual-presence). Offline by default.
  PresenceStatus selfPresence = PresenceStatus.offline;

  /// The flag this device "knows" for each peer, keyed by `username@serverId`.
  /// A user not present here is [PresenceStatus.unknown] (no dot).
  final Map<String, PresenceStatus> peerPresence = {};

  static String _presenceKey(UserRef user) =>
      '${user.username}@${user.serverId}';

  @override
  Future<void> setPresence(bool online) async {
    _call('setPresence', online);
    selfPresence = online ? PresenceStatus.online : PresenceStatus.offline;
    emit(const CoreEvent.presenceChanged(user: null));
  }

  @override
  Future<PresenceStatus> loadMyPresence() async => selfPresence;

  @override
  Future<PresenceStatus> presenceOf(UserRef user) async =>
      peerPresence[_presenceKey(user)] ?? PresenceStatus.unknown;

  /// Test helper: set a peer's flag and emit the matching event.
  void setPeerPresence(UserRef user, PresenceStatus status) {
    peerPresence[_presenceKey(user)] = status;
    emit(CoreEvent.presenceChanged(user: user));
  }

  /// Test helper: the core learned this user's own status from the server (a
  /// change made on another of the user's devices, or the connect snapshot),
  /// as the real engine does in own-device-presence. Unlike [setPresence] it
  /// records no `setPresence` call — nothing was toggled on this device.
  void receiveOwnPresence(PresenceStatus status) {
    selfPresence = status;
    emit(const CoreEvent.presenceChanged(user: null));
  }

  /// What [namedGroupsAvailable] returns.
  bool namedGroups = true;

  /// What [showsChannels] returns.
  bool channelsOn = true;

  /// Every channel the core knows, as [channels] lists them (archived ones
  /// still joined included).
  List<ChannelInfo> channelList = [];

  @override
  Future<bool> showsChannels() async => channelsOn;

  /// The channels the user has had in view, by chat id.
  final Set<int> seenChannels = {};

  @override
  Future<bool> hasUnseenChannel() async => channelList.any(
    (c) => !c.joined && !c.archived && !seenChannels.contains(c.chatId),
  );

  @override
  Future<void> markChannelsSeen() async =>
      seenChannels.addAll(channelList.map((c) => c.chatId));

  @override
  Future<List<ChannelInfo>> channels() async => [
    for (final c in channelList)
      if (!c.archived || c.joined) c,
  ];

  @override
  Future<List<ChannelInfo>> knownChannels() async => [...channelList];

  void _updateChannel(int chatId, ChannelInfo Function(ChannelInfo) change) {
    channelList = [
      for (final c in channelList) c.chatId == chatId ? change(c) : c,
    ];
    emit(const CoreEvent.chatsChanged());
  }

  ChannelInfo _channelWith(ChannelInfo c, {bool? joined, bool? archived}) =>
      ChannelInfo(
        chatId: c.chatId,
        channelId: c.channelId,
        name: c.name,
        joined: joined ?? c.joined,
        archived: archived ?? c.archived,
        unread: (joined ?? c.joined) ? c.unread : 0,
        lastMessageAtMs: c.lastMessageAtMs,
      );

  @override
  Future<int> createChannel(String name) async {
    _call('createChannel', name);
    final chatId = -1 - channelList.length;
    channelList.add(
      ChannelInfo(
        chatId: chatId,
        channelId: 'channel$chatId',
        name: name,
        joined: true,
        archived: false,
        unread: 0,
      ),
    );
    emit(const CoreEvent.chatsChanged());
    return chatId;
  }

  @override
  Future<void> archiveChannel(int chatId) async {
    _call('archiveChannel', chatId);
    _updateChannel(chatId, (c) => _channelWith(c, archived: true));
  }

  @override
  Future<void> joinChannel(int chatId) async {
    _call('joinChannel', chatId);
    _updateChannel(chatId, (c) => _channelWith(c, joined: true));
  }

  @override
  Future<void> leaveChannel(int chatId) async {
    _call('leaveChannel', chatId);
    _updateChannel(chatId, (c) => _channelWith(c, joined: false));
  }

  /// The named groups [chats] lists after the lobby, as the core lists them.
  List<ChatSummary> groupChats = [];

  /// What [groupMembers] returns, by chat id.
  Map<int, List<MemberDevice>> groupMemberDevices = {};

  @override
  Future<bool> namedGroupsAvailable() async => namedGroups;

  @override
  Future<int> createNamedGroup(String? name, List<UserRef> members) async {
    _call('createNamedGroup', [name, members]);
    final chatId = 100 + groupChats.length;
    groupChats.add(
      ChatSummary(
        chatId: chatId,
        kind: ChatKindInfo.group(name: name, closed: false),
        unread: 0,
        countsInTotal: true,
        unseenMentions: 0,
        muted: false,
        historyFloor: false,
      ),
    );
    emit(const CoreEvent.chatsChanged());
    return chatId;
  }

  /// What [gamePushSetting] returns; [setGamePushSetting] sets it.
  GamePushSetting gamePushSettingValue = GamePushSetting.myTurn;

  @override
  Future<GamePushSetting> gamePushSetting() async => gamePushSettingValue;

  @override
  Future<void> setGamePushSetting(GamePushSetting setting) async {
    gamePushSettingValue = setting;
    _call('setGamePushSetting', [setting]);
  }

  /// Chat ids per wire group id (hex), for [chatForGroupId].
  final Map<String, int> chatsByGroupId = {};

  @override
  Future<int?> chatForGroupId(Uint8List groupId) async =>
      chatsByGroupId[groupId
          .map((b) => b.toRadixString(16).padLeft(2, '0'))
          .join()];

  /// The parent chat per hidden game group chat id, for [gameGroupParent].
  final Map<int, int> gameGroupParents = {};

  @override
  Future<int?> gameGroupParent(int chatId) async => gameGroupParents[chatId];

  /// The referee per chat, for [gameReferee].
  final Map<int, UserRef> gameReferees = {};

  @override
  Future<UserRef?> gameReferee(int chatId) async => gameReferees[chatId];

  /// Chats whose own games wait for their hidden game group.
  final Set<int> gamesSettingUp = {};

  /// Chats whose own games failed to set up.
  final Set<int> gameSetupsFailed = {};

  @override
  Future<GameSetupView> gameSetup(int chatId) async =>
      gamesSettingUp.contains(chatId)
      ? GameSetupView.settingUp
      : gameSetupsFailed.contains(chatId)
      ? GameSetupView.failed
      : GameSetupView.none;

  @override
  Future<void> retryGameSetup(int chatId) async {
    if (gameSetupsFailed.remove(chatId)) gamesSettingUp.add(chatId);
    _call('retryGameSetup', [chatId]);
  }

  @override
  Future<void> dismissGameSetup(int chatId) async {
    gameSetupsFailed.remove(chatId);
    gamesSettingUp.remove(chatId);
    _call('dismissGameSetup', [chatId]);
  }

  /// Every (chatId, user) passed to [addToGroup], in order.
  final List<(int, UserRef)> addedToGroup = [];

  @override
  Future<void> addToGroup(int chatId, UserRef user) async {
    addedToGroup.add((chatId, user));
    _call('addToGroup', [chatId, user]);
  }

  /// What [groupAdmins] returns per chat; when absent, the owner (this user
  /// if [admin]) alone.
  final Map<int, List<UserRef>> groupAdminSets = {};

  /// What [isServerAdmin] returns besides the owner.
  bool serverAdmin = false;

  /// What [listServerAdmins] returns as the promoted server-admins.
  List<UserRef> serverAdmins = [];

  /// Every admin set passed to [setGroupAdmins], in order.
  final List<(int, List<UserRef>)> setAdmins = [];

  @override
  Future<List<UserRef>> groupAdmins(int chatId) async =>
      groupAdminSets[chatId] ?? [if (admin && user.value != null) user.value!];

  @override
  Future<bool> isGroupAdmin(int chatId) async {
    final me = user.value;
    if (me == null) return false;
    return (await groupAdmins(chatId)).any((u) => _key(u) == _key(me));
  }

  @override
  Future<void> setGroupAdmins(int chatId, List<UserRef> admins) async {
    _call('setGroupAdmins', [chatId, admins]);
    setAdmins.add((chatId, admins));
    groupAdminSets[chatId] = admins;
  }

  @override
  Future<bool> isServerAdmin() async => admin || serverAdmin;

  /// What [quietDevices] returns.
  List<QuietUserView> quietUsers = [];

  /// What [newQuietDevices] returns until [quietDevicesAnnounced].
  int unannouncedQuiet = 0;

  /// What [nudgeDevice] answers.
  NudgeResult nudgeAnswer = NudgeResult.sent;

  void _dropQuiet(String device, {required bool evicted}) {
    quietUsers = [
      for (final u in quietUsers)
        if (!u.devices.any((d) => d.device == device))
          u
        else if (u.devices.length > 1)
          QuietUserView(
            user: u.user,
            deviceCount: u.deviceCount - (evicted ? 1 : 0),
            quietCount: u.quietCount - (evicted ? 1 : 0),
            devices: [
              for (final d in u.devices)
                if (d.device != device) d,
            ],
          ),
    ];
    emit(const CoreEvent.quietDevicesChanged());
  }

  @override
  Future<List<QuietUserView>> quietDevices() async => quietUsers;

  @override
  Future<void> dismissQuietDevice(String device) async {
    _call('dismissQuietDevice', device);
    _dropQuiet(device, evicted: false);
  }

  @override
  Future<int> newQuietDevices() async => unannouncedQuiet;

  @override
  Future<void> quietDevicesAnnounced() async {
    _call('quietDevicesAnnounced');
    unannouncedQuiet = 0;
  }

  @override
  Future<NudgeResult> nudgeDevice(UserRef user, String device) async {
    _call('nudgeDevice', [user, device]);
    return nudgeAnswer;
  }

  @override
  Future<void> evictDevice(UserRef user, String device) async {
    _call('evictDevice', [user, device]);
    _dropQuiet(device, evicted: true);
  }

  @override
  Future<void> promoteServerAdmin(UserRef user) async {
    _call('promoteServerAdmin', [user]);
    serverAdmins = [...serverAdmins, user];
  }

  @override
  Future<void> demoteServerAdmin(UserRef user) async {
    _call('demoteServerAdmin', [user]);
    serverAdmins = [
      for (final u in serverAdmins)
        if (_key(u) != _key(user)) u,
    ];
  }

  @override
  Future<ServerAdminsInfo> listServerAdmins() async => ServerAdminsInfo(
    owner: adminUserRef ?? user.value!,
    serverAdmins: serverAdmins,
  );

  @override
  Future<void> removeFromGroup(int chatId, UserRef user) async {
    _call('removeFromGroup', [chatId, user]);
    groupMemberDevices[chatId] = [
      for (final d in groupMemberDevices[chatId] ?? const <MemberDevice>[])
        if (_key(d.user) != _key(user)) d,
    ];
  }

  @override
  Future<int> renameGroup(int chatId, String name) async {
    _call('renameGroup', [chatId, name]);
    groupChats = [
      for (final c in groupChats)
        if (c.chatId == chatId)
          ChatSummary(
            chatId: c.chatId,
            kind: ChatKindInfo.group(
              name: name,
              closed: (c.kind as ChatKindInfo_Group).closed,
            ),
            unread: c.unread,
            countsInTotal: !(c.kind as ChatKindInfo_Group).closed,
            unseenMentions: c.unseenMentions,
            muted: c.muted,
            historyFloor: c.historyFloor,
          )
        else
          c,
    ];
    emit(const CoreEvent.chatsChanged());
    return _nextId++;
  }

  @override
  Future<void> removeClosedGroup(int chatId) async {
    _call('removeClosedGroup', chatId);
    groupChats = [
      for (final c in groupChats)
        if (c.chatId != chatId) c,
    ];
    emit(const CoreEvent.chatsChanged());
  }

  /// What `removeClosedDm` throws, to test a failed removal.
  Object? removeClosedDmError;

  @override
  Future<void> removeClosedDm(int chatId) async {
    _call('removeClosedDm', chatId);
    final error = removeClosedDmError;
    if (error != null) throw error;
    dmChats = [
      for (final c in dmChats)
        if (c.chatId != chatId) c,
    ];
    emit(const CoreEvent.chatsChanged());
  }

  @override
  Future<void> closeGroup(int chatId) async {
    _call('closeGroup', chatId);
    groupChats = [
      for (final c in groupChats)
        if (c.chatId == chatId)
          ChatSummary(
            chatId: c.chatId,
            kind: ChatKindInfo.group(
              name: (c.kind as ChatKindInfo_Group).name,
              closed: true,
            ),
            unread: c.unread,
            countsInTotal: false,
            unseenMentions: c.unseenMentions,
            muted: c.muted,
            historyFloor: c.historyFloor,
          )
        else
          c,
    ];
    emit(const CoreEvent.chatsChanged());
  }

  @override
  Future<List<MemberDevice>> groupMembers(int chatId) async =>
      groupMemberDevices[chatId] ?? const [];

  @override
  Future<int> openDm(UserRef user) async {
    _call('openDm', user);
    for (final c in dmChats) {
      if (c.kind case ChatKindInfo_Dm(
        :final peer,
      ) when peer.username == user.username && peer.serverId == user.serverId) {
        return c.chatId;
      }
    }
    final chatId = dmChats.length + 1;
    dmChats.add(
      ChatSummary(
        chatId: chatId,
        kind: ChatKindInfo.dm(peer: user, waiting: true, closed: false),
        unread: 0,
        countsInTotal: true,
        unseenMentions: 0,
        muted: false,
        historyFloor: false,
      ),
    );
    emit(const CoreEvent.chatsChanged());
    return chatId;
  }

  /// The read mark per chat, as `mark_chat_read` keeps it: the newest
  /// message id read in that chat. Tests preset it to open a chat with
  /// earlier messages already read.
  final Map<int, int> readMarks = {};

  @override
  Future<void> markChatRead(int chatId) async {
    _call('markChatRead', chatId);
    final inChat = [
      for (final m in messages)
        if (m.chatId == chatId) m.id,
    ];
    if (inChat.isNotEmpty) {
      readMarks[chatId] = inChat.reduce((a, b) => a > b ? a : b);
    }
  }

  @override
  Future<int> chatReadMark(int chatId) async => readMarks[chatId] ?? 0;

  @override
  Future<bool> markMentionSeen(int id) async {
    _call('markMentionSeen', id);
    return unseen.remove(id);
  }

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  @override
  Future<String> displayName(UserRef user) async =>
      displayNames[_key(user)] ?? user.username;

  @override
  Future<ProfileInfo> profile(UserRef user) async =>
      profiles[_key(user)] ?? const ProfileInfo();

  @override
  Future<int> setProfile({String? displayName, String? about}) async {
    _call('setProfile', (displayName: displayName, about: about));
    final user = storedUser;
    if (user != null) {
      profiles[_key(user)] = ProfileInfo(
        displayName: displayName,
        about: about,
      );
    }
    return _nextId++;
  }

  @override
  Future<List<MemberDevice>> members() async => memberDevices;

  @override
  Future<BigInt?> epoch() async => epochValue;

  @override
  Future<bool> isAdmin() async => admin;

  /// What [adminUser] returns; when null, this user if [admin], else nobody.
  UserRef? adminUserRef;

  @override
  Future<UserRef?> adminUser() async =>
      adminUserRef ?? (admin ? user.value : null);

  @override
  Future<void> createGroup() async {
    _call('createGroup');
    epochValue = BigInt.zero;
  }

  @override
  Future<InviteInfo> createInvite(String username) async {
    _call('createInvite', username);
    if (inviteElsewhere) {
      throw const CoreError(
        kind: CoreErrorKind.inviteOnAnotherDevice,
        message: 'another device holds the open invite',
      );
    }
    return InviteInfo(
      code: 'code-$username',
      user: UserRef(username: username, serverId: 'chat'),
      // A week out, as the server mints (invite_ttl, 7 days by default), so the
      // screen can show when it expires.
      expiresAtMs: DateTime.now()
          .add(const Duration(days: 7))
          .millisecondsSinceEpoch,
      text: 'vyajena-invite:$username',
    );
  }

  @override
  Future<List<InviteInfo>> listInvites() async => invites;

  @override
  Future<void> revokeInvite(String code) async {
    _call('revokeInvite', code);
    invites = [
      for (final i in invites)
        if (i.code != code) i,
    ];
  }

  // --- invite-verified-identity ---

  /// The badge each user key (`username@serverId`) reads as; absent = Unverified.
  Map<String, VerifiedStatus> verifiedStates = {};

  /// What [verifyChallenge] returns, and what [challengeQuestion] answers with.
  ChallengeResult challengeResult = ChallengeResult.verified;
  String? challengeQuestionText;

  /// The last answer passed to [answerChallenge].
  String? answeredChallenge;

  /// Another phone holds the open invite: [createInvite] fails.
  bool inviteElsewhere = false;

  @override
  Future<InviteInfo> replaceInvite(String username) async {
    _call('replaceInvite', username);
    inviteElsewhere = false;
    return createInvite(username);
  }

  /// What [inviters] returns.
  List<UserRef>? invitersValue;

  /// What [peopleWithOldApps] returns.
  List<UserRef> oldApps = [];

  /// What [waitingPeople] returns.
  List<WaitingPersonView> waiting = [];

  /// What [heldAdmin] returns.
  UserRef? held;

  /// The digits of everybody's safety number.
  static const safetyDigits = [
    '00000', '11111', '22222', '33333', '44444', '55555', //
    '66666', '77777', '88888', '99999', '12345', '67890',
  ];

  /// Wrong entries so far; three leave only the whole number.
  int wrongEntries = 0;
  static const _askedGroups = [1, 4, 7, 10];

  @override
  Future<List<UserRef>?> inviters() async => invitersValue;

  @override
  Future<List<UserRef>> peopleWithOldApps() async => oldApps;

  @override
  Future<void> setInviters(List<UserRef> people) async {
    _call('setInviters', people);
    invitersValue = people;
  }

  @override
  Future<List<WaitingPersonView>> waitingPeople() async => waiting;

  void _notWaiting(UserRef user) {
    waiting = [
      for (final person in waiting)
        if (person.user != user) person,
    ];
    if (held == user) held = null;
    emit(const CoreEvent.waitingPeopleChanged());
  }

  @override
  Future<void> refuseWaiting(UserRef user) async {
    _call('refuseWaiting', user);
    _notWaiting(user);
  }

  @override
  Future<List<String>?> safetyNumber(UserRef user) async => safetyDigits;

  @override
  Future<List<int>?> beginComparison(UserRef user) async =>
      wrongEntries < 3 ? _askedGroups : null;

  @override
  Future<bool> confirmTyped(UserRef user, List<String> groups) async {
    _call('confirmTyped', groups);
    final same =
        groups.join() == [for (final i in _askedGroups) safetyDigits[i]].join();
    same ? _notWaiting(user) : wrongEntries++;
    return same;
  }

  @override
  Future<bool> confirmWhole(UserRef user, String digits) async {
    _call('confirmWhole', digits);
    final same = digits == safetyDigits.join();
    if (same) _notWaiting(user);
    return same;
  }

  @override
  Future<UserRef?> heldAdmin() async => held;

  @override
  Future<void> refuseHeldAdmin(UserRef user) async {
    _call('refuseHeldAdmin', user);
    held = null;
  }

  @override
  Future<InviteInfo> createInviteWithChallenge(
    String username,
    String question,
    String answer,
  ) async {
    _call('createInviteWithChallenge', (
      username: username,
      question: question,
      answer: answer,
    ));
    return InviteInfo(
      code: 'code-$username',
      user: UserRef(username: username, serverId: 'chat'),
      expiresAtMs: DateTime.now()
          .add(const Duration(days: 7))
          .millisecondsSinceEpoch,
      text: 'vyajena-invite:$username',
    );
  }

  @override
  Future<PaperInvite> paperInvite(String code, UserRef user) async {
    _call('paperInvite', code);
    return PaperInvite(
      relayAddress: 'relay.example:443',
      user: user,
      code: code,
      fingerprint: 'ABCD-EFGH-IJKL-MNOP',
    );
  }

  @override
  Future<UserRef> registerPaper(
    String relayAddress,
    UserRef user,
    String code,
    String fingerprint,
  ) async {
    _call('registerPaper', (
      relayAddress: relayAddress,
      user: user,
      code: code,
      fingerprint: fingerprint,
    ));
    storedUser = user;
    return user;
  }

  @override
  Future<String?> challengeQuestion() async => challengeQuestionText;

  @override
  Future<void> answerChallenge(String answer) async {
    _call('answerChallenge', answer);
    answeredChallenge = answer;
  }

  @override
  Future<ChallengeResult> verifyChallenge(UserRef user) async {
    _call('verifyChallenge', user);
    return challengeResult;
  }

  @override
  Future<void> revokeBadge(UserRef user) async {
    _call('revokeBadge', user);
    verifiedStates[_key(user)] = VerifiedStatus.revoked;
  }

  @override
  Future<VerifiedStatus> verifiedState(UserRef user) async =>
      verifiedStates[_key(user)] ?? VerifiedStatus.unverified;

  @override
  Future<void> refreshAttestations(List<UserRef> users) async =>
      _call('refreshAttestations', users.length);

  @override
  Future<void> addUser(UserRef user) async => calls.add('addUser');

  @override
  Future<void> removeUser(UserRef user) async {
    _call('removeUser', user);
    memberDevices = [
      for (final d in memberDevices)
        if (_key(d.user) != _key(user)) d,
    ];
  }

  @override
  Future<bool> acceptIdentityKey(UserRef user) async {
    _call('acceptIdentityKey', user);
    return true;
  }

  /// Users the fake reports as awaiting re-trust (admin-recovery).
  List<UserRef> retrustPending = [];

  @override
  Future<bool> acknowledgeIdentityKey(UserRef user) async {
    _call('acknowledgeIdentityKey', user);
    retrustPending = [
      for (final u in retrustPending)
        if (_key(u) != _key(user)) u,
    ];
    return true;
  }

  @override
  Future<List<UserRef>> identityRetrustPending() async {
    return retrustPending;
  }

  // --- la-pipopipette (change `la-pipopipette`) ---

  /// The games, by chat id then 16-byte game id (hex). Widget tests install a
  /// board with [setGame] or [receiveGame] and read it through [gameState].
  final Map<int, Map<String, GameView>> games = {};

  int _gameSeq = 0;

  static String _gameKey(Uint8List id) =>
      id.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

  Uint8List _newGameId() {
    _gameSeq++;
    final id = Uint8List(16);
    id[0] = _gameSeq & 0xff;
    id[1] = (_gameSeq >> 8) & 0xff;
    return id;
  }

  /// Builds a [GameView] for a test with sensible defaults, so a test sets only
  /// the fields it cares about. [gameId] defaults to a fresh id.
  GameView gameView({
    Uint8List? gameId,
    int boxRows = 2,
    int boxCols = 2,
    List<UserRef> players = const [],
    List<GameEdgeView> drawn = const [],
    List<GameBoxView> boxes = const [],
    List<UserRef> resigned = const [],
    List<GameScoreView>? scores,
    UserRef? playerOnTurn,
    bool youArePlayer = false,
    bool yourTurn = false,
    bool moveSending = false,
    bool waiting = false,
    bool youCanJoin = false,
    bool youCanBegin = false,
    UserRef? starter,
    int? joined,
    int openSeats = 0,
    int? moveTimeoutMs,
    int? turnDeadlineMs,
    bool active = false,
    bool finished = false,
    GameOutcomeView? outcome,
    List<GameEdgeView> legalMoves = const [],
    GameLastMoveView? lastMove,
    GameExitView exit = GameExitView.none,
    bool cleared = false,
    bool youLeft = false,
  }) => GameView(
    gameId: gameId ?? _newGameId(),
    boxRows: boxRows,
    boxCols: boxCols,
    players: players,
    drawn: drawn,
    boxes: boxes,
    resigned: resigned,
    scores:
        scores ?? [for (final p in players) GameScoreView(user: p, boxes: 0)],
    playerOnTurn: playerOnTurn,
    youArePlayer: youArePlayer,
    yourTurn: yourTurn,
    moveSending: moveSending,
    waiting: waiting,
    youCanJoin: youCanJoin,
    youCanBegin: youCanBegin,
    starter: starter ?? (players.isEmpty ? null : players.first),
    joined: joined ?? players.length,
    openSeats: openSeats,
    moveTimeoutMs: moveTimeoutMs,
    turnDeadlineMs: turnDeadlineMs,
    active: active,
    finished: finished,
    outcome: outcome,
    legalMoves: legalMoves,
    lastMove: lastMove,
    exit: exit,
    cleared: cleared,
    youLeft: youLeft,
  );

  /// Installs [view] as the game `view.gameId` in [chatId] and emits the
  /// change, as the core does when a game event is applied.
  void setGame(int chatId, GameView view) {
    (games[chatId] ??= {})[_gameKey(view.gameId)] = view;
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: view.gameId));
  }

  /// A game-start card received in [chatId] from [sender], with [view] as its
  /// state. Appends the card message so the chat renders it, stores the view,
  /// and emits the message as the core would.
  ChatMessage receiveGame(UserRef sender, GameView view, {int chatId = 0}) {
    final message = ChatMessage(
      id: _newId(),
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: false,
      body: ChatBody.game(
        gameId: view.gameId,
        result: false,
        game: GameName.pipopipette,
      ),
      mentions: const [],
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    (games[chatId] ??= {})[_gameKey(view.gameId)] = view;
    emit(CoreEvent.message(message: message));
    return message;
  }

  /// vyrds-games: the Vyrds games started, as (chat, invitees).
  final List<(int, List<UserRef>)> vyrdsStarted = [];

  @override
  Future<Uint8List> startVyrdsGame(int chatId, List<UserRef> invitees) async {
    _call('startVyrdsGame', (chatId: chatId, invitees: invitees));
    vyrdsStarted.add((chatId, invitees));
    return _newGameId();
  }

  /// vyrds-games: the seats of the Vyrds games by chat id, oldest first, and
  /// each game's table by game id (hex). Widget tests install them with
  /// [setVyrdsGame] and [setVyrdsTable].
  final Map<int, List<VyrdsSeatsInfo>> vyrdsSeats = {};
  final Map<String, VyrdsTableInfo> vyrdsTables = {};

  /// The moves [sendVyrdsMove] was given, in order.
  final List<Uint8List> vyrdsMoves = [];

  /// What [vyrdsPreview] answers.
  Uint8List? vyrdsPreviewAnswer;

  /// Builds a [VyrdsSeatsInfo] for a test: by default a game of [starter] and
  /// the [joined] players that is being played, seen by one of its players.
  VyrdsSeatsInfo vyrdsSeatsInfo({
    Uint8List? gameId,
    VyrdsSeatPhase phase = VyrdsSeatPhase.active,
    required UserRef starter,
    List<UserRef>? joined,
    List<UserRef> waitingFor = const [],
    List<UserRef> declined = const [],
    bool youCanJoin = false,
    bool youCanBegin = false,
    bool youArePlayer = true,
    GameExitView exit = GameExitView.none,
    bool cleared = false,
    bool youLeft = false,
  }) {
    final seated = joined ?? [starter];
    return VyrdsSeatsInfo(
      gameId: gameId ?? _newGameId(),
      phase: phase,
      starter: starter,
      joined: seated,
      waitingFor: waitingFor,
      declined: declined,
      order: phase == VyrdsSeatPhase.active ? seated : const [],
      youCanJoin: youCanJoin,
      youCanBegin: youCanBegin,
      youArePlayer: youArePlayer,
      exit: exit,
      cleared: cleared,
      youLeft: youLeft,
    );
  }

  /// Installs [seats] as a Vyrds game of [chatId], replacing the game with
  /// its id, with [table] as what the referee last said, and emits the
  /// change as the core does.
  ///
  /// A new game gets its start entry in the chat's history, as the core gives
  /// it one at its `GameStart`; with [resultAtStart] that entry is the
  /// game's result card too, as for a game that ended before the device kept
  /// the place of its result.
  void setVyrdsGame(
    int chatId,
    VyrdsSeatsInfo seats, {
    VyrdsTableInfo? table,
    bool resultAtStart = false,
  }) {
    final games = vyrdsSeats[chatId] ??= [];
    final at = games.indexWhere((g) => _bytesEqual(g.gameId, seats.gameId));
    if (at < 0) {
      games.add(seats);
      final starter = seats.starter ?? user.value!;
      final own = starter == user.value;
      _vyrdsEntry(
        chatId,
        seats.gameId,
        sender: starter,
        own: own,
        result: resultAtStart,
      );
    } else {
      games[at] = seats;
    }
    if (table != null) vyrdsTables[_gameKey(seats.gameId)] = table;
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: seats.gameId));
  }

  /// The referee of the fake server's games.
  static const referee = UserRef(username: 'referee', serverId: 'game');

  /// The result entry of the Vyrds game [gameId] of [chatId], which the core
  /// places where the referee's answer ended the game.
  ChatMessage endVyrdsGame(int chatId, Uint8List gameId) =>
      _vyrdsEntry(chatId, gameId, sender: referee, own: false, result: true);

  ChatMessage _vyrdsEntry(
    int chatId,
    Uint8List gameId, {
    required UserRef sender,
    required bool own,
    required bool result,
  }) {
    final message = ChatMessage(
      id: _newId(),
      chatId: chatId,
      sender: sender,
      senderDevice: 'cd34',
      outgoing: false,
      ownUser: own,
      body: ChatBody.game(
        gameId: gameId,
        result: result,
        game: GameName.vyrds,
      ),
      mentions: const [],
      mentionsMe: false,
      acceptedAtMs: 1,
    );
    messages.add(message);
    emit(CoreEvent.message(message: message));
    return message;
  }

  /// What the referee last said of the Vyrds game [gameId] of [chatId]: by
  /// default its answer to a waiting move, accepted unless [refusal] is given.
  void setVyrdsTable(
    int chatId,
    Uint8List gameId, {
    int moveNumber = 0,
    Uint8List? view,
    bool own = true,
    Uint8List? ruleset,
    Uint8List? refusal,
    bool moveWaiting = false,
  }) {
    vyrdsTables[_gameKey(gameId)] = VyrdsTableInfo(
      moveNumber: moveNumber,
      view: view ?? Uint8List(0),
      own: own,
      ruleset: ruleset ?? Uint8List(0),
      refusal: refusal ?? Uint8List(0),
      moveWaiting: moveWaiting,
    );
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> joinVyrdsGame(int chatId, Uint8List gameId) async {
    _call('joinVyrdsGame', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> beginVyrdsGame(int chatId, Uint8List gameId) async {
    _call('beginVyrdsGame', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<List<VyrdsSeatsInfo>> vyrdsGames(int chatId) async =>
      List.of(vyrdsSeats[chatId] ?? const []);

  @override
  Future<VyrdsSeatsInfo?> vyrdsGame(int chatId, Uint8List gameId) async {
    for (final seats in vyrdsSeats[chatId] ?? const <VyrdsSeatsInfo>[]) {
      if (_bytesEqual(seats.gameId, gameId)) return seats;
    }
    return null;
  }

  @override
  Future<VyrdsTableInfo?> vyrdsTable(int chatId, Uint8List gameId) async {
    if (await vyrdsGame(chatId, gameId) == null) return null;
    return vyrdsTables[_gameKey(gameId)] ??
        VyrdsTableInfo(
          moveNumber: 0,
          view: Uint8List(0),
          own: false,
          ruleset: Uint8List(0),
          refusal: Uint8List(0),
          moveWaiting: false,
        );
  }

  /// Queues the move as the core does: it waits for the referee until a test
  /// answers with [setVyrdsTable].
  @override
  Future<void> sendVyrdsMove(
    int chatId,
    Uint8List gameId,
    Uint8List move,
  ) async {
    _call('sendVyrdsMove', (chatId: chatId, gameId: _gameKey(gameId)));
    vyrdsMoves.add(move);
    final table = (await vyrdsTable(chatId, gameId))!;
    vyrdsTables[_gameKey(gameId)] = VyrdsTableInfo(
      moveNumber: table.moveNumber,
      view: table.view,
      own: table.own,
      ruleset: table.ruleset,
      refusal: Uint8List(0),
      moveWaiting: true,
    );
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<Uint8List?> vyrdsPreview(
    int chatId,
    Uint8List gameId,
    Uint8List move,
  ) async => vyrdsPreviewAnswer;

  @override
  Future<Uint8List> startGame(
    int chatId,
    int boxRows,
    int boxCols,
    List<UserRef> invitees,
    int openSeats,
    int moveTimeoutMs,
  ) async {
    _call('startGame', (
      chatId: chatId,
      boxRows: boxRows,
      boxCols: boxCols,
      invitees: invitees,
      openSeats: openSeats,
      moveTimeoutMs: moveTimeoutMs,
    ));
    final id = _newGameId();
    final me = storedUser ?? newUser;
    final players = [me, ...invitees];
    // A game with only the starter (no invitees, no seats) is active at once;
    // otherwise it waits for the roster.
    final active = invitees.isEmpty && openSeats == 0;
    final view = gameView(
      gameId: id,
      boxRows: boxRows,
      boxCols: boxCols,
      players: players,
      youArePlayer: true,
      waiting: !active,
      youCanBegin: !active && players.length >= 2,
      starter: me,
      joined: players.length,
      openSeats: openSeats,
      moveTimeoutMs: moveTimeoutMs > 0 ? moveTimeoutMs : null,
      active: active,
    );
    final message = ChatMessage(
      id: _newId(),
      chatId: chatId,
      sender: me,
      senderDevice: 'ab12',
      outgoing: true,
      ownUser: true,
      body: ChatBody.game(
        gameId: id,
        result: false,
        game: GameName.pipopipette,
      ),
      mentions: const [],
      mentionsMe: false,
      sentAtMs: 1,
      status: const SendState.sending(),
    );
    messages.add(message);
    (games[chatId] ??= {})[_gameKey(id)] = view;
    emit(CoreEvent.message(message: message));
    return id;
  }

  @override
  Future<void> joinGame(int chatId, Uint8List gameId) async {
    _call('joinGame', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> beginGame(int chatId, Uint8List gameId) async {
    _call('beginGame', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> claimTimeout(int chatId, Uint8List gameId) async {
    _call('claimTimeout', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> exitGame(int chatId, Uint8List gameId) async {
    _call('exitGame', (chatId: chatId, gameId: _gameKey(gameId)));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<void> playMove(
    int chatId,
    Uint8List gameId,
    GameOrientation orientation,
    int row,
    int col,
  ) async {
    _call('playMove', (
      chatId: chatId,
      gameId: _gameKey(gameId),
      orientation: orientation,
      row: row,
      col: col,
    ));
    emit(CoreEvent.gameChanged(chatId: chatId, gameId: gameId));
  }

  @override
  Future<GameView?> gameState(int chatId, Uint8List gameId) async =>
      games[chatId]?[_gameKey(gameId)];

  @override
  Future<List<Uint8List>> gamesInChat(int chatId) async => [
    for (final v in (games[chatId] ?? const <String, GameView>{}).values)
      v.gameId,
  ];

  /// la-pipopipette: the advertised board cap this fake reports. Tests override
  /// it to exercise the new-game picker's bounds.
  int boardMaxRows = 25;
  int boardMaxCols = 25;

  @override
  Future<GameBoardMax> gameBoardMax() async =>
      GameBoardMax(boxRows: boardMaxRows, boxCols: boardMaxCols);
}
