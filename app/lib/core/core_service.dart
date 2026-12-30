// The one Dart door to the Rust core (flutter-app design D1, D3; app-ui: UI
// goes through the core). Screens take a CoreService and never import the
// bridge's `Core` or `frb_generated.dart`; they may use the bridge's plain
// types (`src/rust/api/types.dart`, `error.dart`). RustCoreService is the
// real one; widget tests use a fake (test/support/fake_core_service.dart).
//
// Decrypted text passes through here only to be shown: nothing in this
// class writes it to a file or a log. The app's one debug log line is
// here, in [CoreService.handleEvent], and names the event's kind only
// (app-ui: UI goes through the core, "Nothing logged").
import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/api/types.dart';
import '../update/version_check.dart';
import 'event_label.dart';

export '../src/rust/api/error.dart' show CoreError, CoreErrorKind;
export '../src/rust/api/types.dart';
export '../update/version_check.dart' show UpdateStatus;

/// Where the core stands, for the app shell.
enum CoreState {
  /// Not opened yet, or opening.
  opening,

  /// Open; no user on this device yet (join or link next).
  unregistered,

  /// Open with a registered or linked user; the engine runs while the app
  /// is in the foreground.
  ready,

  /// Opening failed (see [CoreService.openError]).
  failed,
}

/// The app's view of the core: state as [ValueListenable]s, events as one
/// broadcast stream in the core's order, and one method per core call.
abstract class CoreService {
  final ValueNotifier<CoreState> _state = ValueNotifier(CoreState.opening);
  final ValueNotifier<ConnectionStatus> _connection = ValueNotifier(
    ConnectionStatus.disconnected,
  );
  final ValueNotifier<UserRef?> _user = ValueNotifier(null);
  final ValueNotifier<bool> _removed = ValueNotifier(false);

  /// The update nudge (app-ui: Update nudge, change `update-nudge`): whether
  /// this running app version is below the server's advertised latest (banner)
  /// or minimum (blocking screen), evaluated on the `GetServerInfo` advisory
  /// before connect. Fail-open: a network error or unparseable advisory leaves
  /// it [UpdateStatus.none].
  final ValueNotifier<UpdateStatus> _updateStatus = ValueNotifier(
    UpdateStatus.none,
  );

  /// The server's human-readable name from `GetServerInfo`, or empty when the
  /// operator set none or it could not be read (app-shell: Profile tab).
  final ValueNotifier<String> _serverDisplayName = ValueNotifier('');

  /// This user's own manual presence flag (manual-presence, change
  /// `manual-presence`). Offline is the first-launch default; kept in step with
  /// the core via [setMyPresence] and `PresenceChanged` events.
  final ValueNotifier<PresenceStatus> _myPresence = ValueNotifier(
    PresenceStatus.offline,
  );
  final StreamController<CoreEvent> _events =
      StreamController<CoreEvent>.broadcast();
  final List<Future<void> Function()> _beforeStart = [];
  final List<Future<void> Function()> _beforeStop = [];
  Object? _openError;
  bool _running = false;

  /// Opening, unregistered, ready or failed.
  ValueListenable<CoreState> get state => _state;

  /// Connected, connecting or disconnected (app-ui: Foreground and
  /// background).
  ValueListenable<ConnectionStatus> get connection => _connection;

  /// This device's user, once registered or linked.
  ValueListenable<UserRef?> get user => _user;

  /// Whether this device was removed from the group (revoked): the core
  /// stopped connecting; the chat stays readable (app-ui: Notices in the
  /// chat, "Bob is removed").
  ValueListenable<bool> get removed => _removed;

  /// This user's own manual presence flag, for the Profile toggle and the
  /// profile-tab avatar dot (manual-presence: Toggle your status on the Profile
  /// screen).
  ValueListenable<PresenceStatus> get myPresence => _myPresence;

  /// Every core event, in the core's order.
  Stream<CoreEvent> get events => _events.stream;

  /// Why opening failed, when [state] is [CoreState.failed].
  Object? get openError => _openError;

  /// Whether the engine is running (started and not stopped).
  bool get running => _running;

  /// The update nudge state (app-ui: Update nudge). The shell shows a blocking
  /// screen on [UpdateStatus.mustUpdate] and a dismissible banner on
  /// [UpdateStatus.updateAvailable].
  ValueListenable<UpdateStatus> get updateStatus => _updateStatus;

  /// The server's display name, empty when unset (app-shell: Profile tab). A
  /// label the server asserts: always shown next to the server id.
  ValueListenable<String> get serverDisplayName => _serverDisplayName;

  /// Opens the core and, when this device has a user, starts it (app-ui:
  /// Foreground and background: the core starts when the app opens).
  Future<void> open() async {
    try {
      await openCore();
      _user.value = await userId();
      _state.value = _user.value == null
          ? CoreState.unregistered
          : CoreState.ready;
      if (_user.value != null) {
        await _refreshMyPresence();
        // app-ui: Update nudge. Evaluate the server's app-version advisory
        // before connecting; a blocking state short-circuits `start` so the
        // user sees "please update", not an opaque connection failure.
        final blocked = await _evaluateUpdate();
        if (!blocked) await start();
      }
    } catch (error) {
      _openError = error;
      _state.value = CoreState.failed;
    }
  }

  /// Reads the server's app-version advisory and the running app version and
  /// sets [updateStatus] (app-ui: Update nudge). Returns whether this app is
  /// blocked (below the minimum), in which case the caller must not connect.
  /// Fail-open throughout: any failure (offline, unreadable advisory or
  /// version) leaves [UpdateStatus.none] and returns false, so a bad advisory
  /// never locks the user out or keeps the chat offline.
  Future<bool> _evaluateUpdate() async {
    UpdateAdvisory advisory;
    try {
      advisory = await serverAdvisory();
    } on Object {
      _updateStatus.value = UpdateStatus.none;
      return false;
    }
    _serverDisplayName.value = advisory.displayName;
    String running;
    try {
      running = await runningVersion();
    } on Object {
      _updateStatus.value = UpdateStatus.none;
      return false;
    }
    final status = classifyUpdate(
      running: running,
      latest: advisory.latestAppVersion,
      min: advisory.minAppVersion,
    );
    _updateStatus.value = status;
    return status == UpdateStatus.mustUpdate;
  }

  /// Dismisses the "update available" banner for this session (app-ui: Update
  /// nudge); the next [open] / [recheckUpdate] re-evaluates. Does nothing to a
  /// blocking state.
  void dismissUpdateBanner() {
    if (_updateStatus.value == UpdateStatus.updateAvailable) {
      _updateStatus.value = UpdateStatus.none;
    }
  }

  /// Re-reads the advisory (the blocking screen's Retry): if this app is no
  /// longer below the minimum and the engine is not running, it starts
  /// (app-ui: Update nudge).
  Future<void> recheckUpdate() async {
    if (_user.value == null) return;
    final blocked = await _evaluateUpdate();
    if (!blocked && !_running) await start();
  }

  /// Re-reads this user's own presence flag from the core into [myPresence].
  Future<void> _refreshMyPresence() async {
    try {
      _myPresence.value = await loadMyPresence();
    } on Object {
      // Leave the last known value; the dot is not critical.
    }
  }

  /// Sets this user's own manual presence flag (manual-presence: Setting your
  /// status): updates [myPresence] at once and tells the core, which sends it to
  /// the server now if connected, or on the next connect.
  Future<void> setMyPresence(bool online) async {
    _myPresence.value = online ? PresenceStatus.online : PresenceStatus.offline;
    await setPresence(online);
  }

  /// Starts (or restarts) the engine: connect, catch up, stay connected.
  /// Does nothing until this device has a user.
  Future<void> start() async {
    if (_user.value == null) return;
    for (final hook in List.of(_beforeStart)) {
      await hook();
    }
    _connection.value = ConnectionStatus.connecting;
    _running = true;
    await startCore();
  }

  /// Runs [hook] before the engine starts, each time it starts: while the
  /// engine is stopped no message or notice can arrive, so the app-level
  /// chat model reads the history there before the first event.
  void addBeforeStart(Future<void> Function() hook) => _beforeStart.add(hook);

  /// Runs [hook] each time the engine is about to stop, while it still runs
  /// (change `notify-after-background`: announce what just arrived first).
  void addBeforeStop(Future<void> Function() hook) => _beforeStop.add(hook);

  /// Undoes [addBeforeStop].
  void removeBeforeStop(Future<void> Function() hook) =>
      _beforeStop.remove(hook);

  /// Undoes [addBeforeStart].
  void removeBeforeStart(Future<void> Function() hook) =>
      _beforeStart.remove(hook);

  /// Stops the engine and closes the connection.
  Future<void> stop() async {
    if (!_running) return;
    for (final hook in List.of(_beforeStop)) {
      try {
        await hook();
      } on Object {
        // A hook never keeps the engine from stopping.
      }
    }
    _running = false;
    await stopCore();
    _connection.value = ConnectionStatus.disconnected;
  }

  /// account-deletion: User deletes their own account. Calls the core, which
  /// deletes the account on the server and, on success, wipes this device — the
  /// local store and the keystore keys (account-deletion: The initiating device
  /// wipes itself on success). On success this returns to [CoreState.unregistered]
  /// so the app shows onboarding; on failure the account is kept and the error
  /// is rethrown for the caller to show.
  Future<void> deleteAccount() async {
    await deleteAccountCore();
    _running = false;
    _removed.value = false;
    _user.value = null;
    _connection.value = ConnectionStatus.disconnected;
    _state.value = CoreState.unregistered;
  }

  /// client-runtime: Logout clears local state and returns to first-run. Calls
  /// the core, which best-effort self-revokes if connected and then wipes this
  /// device's keys and sealed store (reusing the account-deletion wipe) — it is
  /// not an account deletion, so the account and the user's other devices stay.
  /// On return this moves to [CoreState.unregistered] so the app shows
  /// onboarding; an error wipes nothing and is rethrown for the caller to show.
  Future<void> logout() async {
    await logoutCore();
    _running = false;
    _removed.value = false;
    _user.value = null;
    _connection.value = ConnectionStatus.disconnected;
    _state.value = CoreState.unregistered;
  }

  /// Records the user after [register] or [completeLink] and starts.
  @protected
  Future<void> becameUser(UserRef user) async {
    _user.value = user;
    _state.value = CoreState.ready;
    await start();
  }

  /// Passes one core event on, keeping [connection] up to date. The debug
  /// log names the event only, never its text (app-ui: UI goes through the
  /// core).
  @protected
  void handleEvent(CoreEvent event) {
    if (kDebugMode) debugPrint('core event: ${eventLabel(event)}');
    if (event case CoreEvent_Connection(:final status)) {
      _connection.value = status;
    }
    if (event is CoreEvent_Removed) _removed.value = true;
    // app-ui: Update nudge. The server refused this app as older than its
    // minimum (wire-transport: Minimum app version is enforced): block on the
    // update screen, whatever the app's own comparison said, and stop the core.
    if (event is CoreEvent_UpdateRequired) {
      _updateStatus.value = UpdateStatus.mustUpdate;
      unawaited(stop());
    }
    // manual-presence: keep the own-presence flag in step with a change from
    // this or another of the user's devices.
    if (event case CoreEvent_PresenceChanged(:final user) when user == null) {
      unawaited(_refreshMyPresence());
    }
    _events.add(event);
  }

  /// Releases the notifiers and the stream.
  @mustCallSuper
  Future<void> dispose() async {
    await _events.close();
    _state.dispose();
    _connection.dispose();
    _user.dispose();
    _removed.dispose();
    _myPresence.dispose();
    _updateStatus.dispose();
    _serverDisplayName.dispose();
  }

  // --- Implemented by the real core and the fake ---

  /// Opens the core and subscribes to its events (via [handleEvent]).
  @protected
  Future<void> openCore();

  /// The core's start.
  @protected
  Future<void> startCore();

  /// The server's app-version advisory from an unauthenticated `GetServerInfo`
  /// against the stored relay (app-ui: Update nudge), read before connect.
  /// Throws on a network error, which the base treats as "no advisory".
  @protected
  Future<UpdateAdvisory> serverAdvisory();

  /// This build's running version as `major.minor.patch` (app-ui: Update
  /// nudge), from the platform package info. Build metadata is ignored by the
  /// comparison (version_check.dart).
  @protected
  Future<String> runningVersion();

  /// The core's stop.
  @protected
  Future<void> stopCore();

  /// The core's account deletion (account-deletion: User deletes their own
  /// account): calls `Devices.DeleteAccount` and, on an OK response, wipes this
  /// device. Throws on failure, wiping nothing.
  @protected
  Future<void> deleteAccountCore();

  /// The core's logout (client-runtime: Logout clears local state and returns
  /// to first-run): best-effort self-revoke if connected, then wipes this
  /// device locally. Sends no `Devices.DeleteAccount`.
  @protected
  Future<void> logoutCore();

  /// Whether this device holds the user identity key (the user's first device),
  /// so the Profile logout action can guard it (app-ui: Log out this device).
  Future<bool> holdsIdentityKey();

  /// The phone's network changed: the core skips its reconnect backoff
  /// wait if it is disconnected, and does nothing otherwise (app-ui:
  /// Foreground and background, "Network back"; qa-fixes design D6).
  Future<void> reconnectNow();

  /// Re-sync a chat the core signalled is out of sync: ask the server to
  /// re-add this wedged device (app-ui: Out-of-sync re-sync affordance). The
  /// held message keeps its place and is sent once the device re-syncs.
  Future<void> requestResync();

  /// Confirm an advisory re-add prompt (`CoreEvent_ReaddPrompt`): verify the
  /// device's certificate and commit its re-add to the chat (group-membership:
  /// Approved devices return without a person). A no-op if no matching prompt is
  /// pending.
  Future<void> confirmReadd(int chatId, String device);

  /// group-membership: Approved devices return without a person. The devices
  /// waiting for this user's agreement to be back in a chat, oldest first.
  /// Works offline, like [dismissReadd].
  Future<List<ReaddQuestionView>> readdQuestions();

  /// The user does not want [device] back in [chatId].
  Future<void> dismissReadd(int chatId, String device);

  /// self-rejoin: A waiting return never blocks the user. Whether this device
  /// waits to be back in [chatId]; null once it is back or the user dismissed
  /// the banner. Read again on outOfSync, readdRequested, rejoined and
  /// chatsChanged. Works offline, like [dismissWaitingReturn].
  Future<WaitingReturnView?> waitingReturn(int chatId);

  /// Puts the banner of [chatId] away. A held message goes with
  /// [deleteMessage], offline too.
  Future<void> dismissWaitingReturn(int chatId);

  /// self-rejoin: Return setting. Null for a DM; a channel answers for the
  /// channels group. Works offline.
  Future<ReturnSettingView?> returnSetting(int chatId);

  /// A group admin turns the return setting on or off. Throws
  /// [CoreErrorKind.offline] without a connection; nothing is left waiting.
  Future<void> setAutoReturn(int chatId, bool on);

  /// device-pause: A paused device stays a member. The members of [chatId]
  /// whose every device is paused.
  Future<List<UserRef>> awayMembers(int chatId);

  /// la-pipopipette: start a Dots and Boxes game in [chatId] on a
  /// `boxRows`×`boxCols` grid. [invitees] are named players; [openSeats] leaves
  /// that many seats any member may claim; [moveTimeoutMs] sets an optional
  /// per-move clock (0 = none). Returns the new 16-byte game id.
  Future<Uint8List> startGame(
    int chatId,
    int boxRows,
    int boxCols,
    List<UserRef> invitees,
    int openSeats,
    int moveTimeoutMs,
  );

  /// vyrds-games: Seats are filled with the game events. Starts a Vyrds game
  /// in [chatId] with one to three [invitees]; returns its 16-byte id.
  Future<Uint8List> startVyrdsGame(int chatId, List<UserRef> invitees);

  /// vyrds-games: Seats are filled with the game events. Takes this user's
  /// seat in the Vyrds game [gameId] of [chatId].
  Future<void> joinVyrdsGame(int chatId, Uint8List gameId);

  /// vyrds-games: Seats are filled with the game events. The starter begins
  /// the Vyrds game early, once at least two players have joined.
  Future<void> beginVyrdsGame(int chatId, Uint8List gameId);

  /// vyrds-games: the seats of the Vyrds games of [chatId], oldest first.
  Future<List<VyrdsSeatsInfo>> vyrdsGames(int chatId);

  /// vyrds-games: the seats of one Vyrds game, or null if unknown.
  Future<VyrdsSeatsInfo?> vyrdsGame(int chatId, Uint8List gameId);

  /// vyrds-games: Racks stay in the core and on their owner's screen. The
  /// Vyrds game as the referee last described it to this device, or null if
  /// unknown. Its view, ruleset and refusal are `vyrds.v1` bytes for the game
  /// widget alone: Dart draws them and never stores, logs or sends them.
  Future<VyrdsTableInfo?> vyrdsTable(int chatId, Uint8List gameId);

  /// vyrds-games: The game waits for the referee. Sends [move], the bytes of
  /// a `vyrds.v1` move, sealed to the referee. It returns once the move is
  /// queued and counts only when the referee answers: [vyrdsTable] then says
  /// no move waits. Fails when the move cannot be sent.
  Future<void> sendVyrdsMove(int chatId, Uint8List gameId, Uint8List move);

  /// vyrds-games: what [move], a `vyrds.v1` placement, would score on the
  /// game as this device last saw it, as the bytes of a `vyrds.v1` move
  /// preview; null while the device holds no view or no ruleset.
  Future<Uint8List?> vyrdsPreview(int chatId, Uint8List gameId, Uint8List move);

  /// la-pipopipette: take a named invite or an open seat in a game.
  Future<void> joinGame(int chatId, Uint8List gameId);

  /// la-pipopipette: the starter begins the game early, closing the open seats.
  Future<void> beginGame(int chatId, Uint8List gameId);

  /// la-pipopipette: report the on-turn player's move-clock expiry.
  Future<void> claimTimeout(int chatId, Uint8List gameId);

  /// game-exit: Every game has a way out on this device. Takes a game of
  /// either kind by its one way out (its view's `exit`): it is cleared on this
  /// device at once, with no connection.
  Future<void> exitGame(int chatId, Uint8List gameId);

  /// la-pipopipette: play one edge. Validated locally before it is sent.
  Future<void> playMove(
    int chatId,
    Uint8List gameId,
    GameOrientation orientation,
    int row,
    int col,
  );

  /// la-pipopipette: the current board for a game, or null if unknown.
  Future<GameView?> gameState(int chatId, Uint8List gameId);

  /// la-pipopipette: the game ids in a chat, oldest first.
  Future<List<Uint8List>> gamesInChat(int chatId);

  /// la-pipopipette: the largest board a game may use, advertised by the server
  /// (or the protocol hard ceiling before the first connect). The new-game
  /// picker bounds its width and height by this.
  Future<GameBoardMax> gameBoardMax();

  /// This device's user, once registered or linked.
  Future<UserRef?> userId();

  /// This device's id (hex), once registered or linked.
  Future<String?> deviceId();

  /// The user and relay address an invite names, to show before joining.
  /// Throws [CoreError] for text that is not an invite.
  InvitePreview parseInvite(String text);

  /// Whether [text] fits in one message (app-ui: Composer limit).
  bool textFits(String text);

  /// Signs up this device from an invite text, then starts.
  Future<UserRef> register(String inviteText);

  /// New device, step 1: the link request text to show.
  Future<String> linkRequest();

  /// New device, step 2: completes linking with the approval text, then
  /// starts.
  Future<UserRef> completeLink(String approvalText);

  /// Identity device: approves a link request and returns the approval
  /// text.
  Future<String> approveLink(String requestText);

  /// app-ui: Your devices. This user's devices as last listed, the one in use
  /// first. Works offline.
  Future<List<OwnDeviceView>> ownDevices();

  /// Asks the server for this user's devices. Throws
  /// [CoreErrorKind.offline] without a connection.
  Future<List<OwnDeviceView>> refreshOwnDevices();

  /// The names of this user's devices that this device knows.
  Future<List<DeviceNameView>> deviceNames();

  /// Names one of this user's devices, offline as well. Throws
  /// [CoreErrorKind.invalidDeviceName] for a name it cannot have.
  Future<void> renameDevice(String device, String name);

  /// Revokes another device of this user (hex id).
  Future<void> revokeDevice(String device);

  /// Registers or replaces this device's push token on the server (app-ui: Push
  /// notifications). Throws when offline; the app retries on the next
  /// connect.
  Future<void> setPushToken(PushPlatform platform, String token);

  /// Clears this device's push token on the server.
  Future<void> clearPushToken();

  /// Whether any own message is still sending (client-runtime: Unsent
  /// messages query); the app asks it when it goes to the background.
  Future<bool> hasUnsent();

  /// The newest [limit] messages, oldest first.
  Future<List<ChatMessage>> history(int limit);

  /// One message by local id.
  Future<ChatMessage?> message(int id);

  /// Sends a text message; returns its local id.
  Future<int> sendText(String text);

  /// Sends a text message with [mentions] (ranges of [text] in UTF-16 code
  /// units, as Dart indexes strings), answering message [replyTo] if set;
  /// returns its local id (message-content: Mentions; Replies).
  Future<int> sendMessage(
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  });

  /// The local ids of messages whose mention of this user is not seen yet,
  /// oldest first (client-runtime: Unseen mentions).
  Future<List<int>> unseenMentions();

  /// Marks the mention in message [id] seen.
  Future<bool> markMentionSeen(int id);

  // --- Images (message-content: Image messages; app-ui: Send an image,
  // Image bubble and viewer). The core makes the WebP, encrypts it, uploads
  // it and decrypts what comes back: the app only passes the picked file in
  // and draws the WebP it gets out. ---

  /// Sends the picked image file [picked] to chat [chatId] with an optional
  /// [caption] and [mentions] (UTF-16 ranges of the caption); returns its
  /// local id. Like a text it is queued at once, connected or not, and goes out
  /// when the core can send it.
  Future<int> sendImage(
    Uint8List picked, {
    int chatId = 0,
    String? caption,
    List<MentionSpan> mentions = const [],
  });

  /// What the page behind [link] offers for a new card, fetched once by the
  /// core on this device; the site sees the device's address (polaroid-cards:
  /// The link fills in the card). Throws [CoreError] with
  /// [CoreErrorKind.invalidCardLink] for a link a card may not carry.
  Future<CardDefaultsView> cardFromLink(String link);

  /// Posts a polaroid card in the lobby (0) or the chat [chatId]
  /// (polaroid-cards: Post a card in a channel); returns its local id. Every
  /// part is optional; with no [picture] the core draws a plain one.
  Future<int> sendCard({
    int chatId = 0,
    Uint8List? picture,
    String? caption,
    String? link,
    String? note,
  });

  /// The picture of image message [id] as WebP bytes: from the core's cache
  /// on this device, else downloaded first. Throws [CoreError] with
  /// [CoreErrorKind.mediaExpired] when the server no longer has it.
  Future<Uint8List> downloadImage(int id);

  /// The picture of image message [id] if this device has it cached; never
  /// uses the network.
  Future<Uint8List?> cachedImage(int id);

  /// Resends the picture of own image message [id] as a new message; returns
  /// the new message's local id.
  Future<int> resendImage(int id);

  /// Sends the picture or clip of message [id] into chat [chatId] as a new
  /// message, whoever sent it, with its caption and no mention; returns the new
  /// message's local id (client-runtime: Forward media). Downloaded first when
  /// it is not on this device. Throws [CoreError] with
  /// [CoreErrorKind.mediaExpired] when it is gone.
  Future<int> forwardMedia(int id, int chatId);

  /// The picture of image message [id] as a file for the phone's gallery
  /// (client-runtime: Gallery copy of a picture). Downloads and throws like
  /// [downloadImage].
  Future<GalleryImageView> galleryImage(int id);

  // --- Stickers (photo-sticker: Sticker is an image; app-ui: Create a
  // sticker). A sticker is a transparent-background image. The native plugin
  // cuts the subject out on the device and hands the app the RGBA; the core
  // trims it, encodes WebP-with-alpha and sends it down the image path. The app
  // never encodes, encrypts or uploads. ---

  /// Sends a subject cutout as a sticker to chat [chatId]; returns its local
  /// id. [rgba] is the straight-alpha RGBA the platform segmentation produced
  /// ([width]×[height]×4, R,G,B,A); [source] names which engine made it. Like
  /// an image it is queued at once, connected or not. A sticker has no caption;
  /// [text] is drawn into the picture (photo-sticker: Text drawn into a sticker).
  Future<int> sendSticker(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
    int chatId = 0,
  });

  /// Sends a video sticker to chat [chatId]; returns its local id. [rgba] is its
  /// square pictures of [edge] pixels, back to back; the core encodes them into
  /// one animated image (video-sticker: Video sticker is an animated image). [sound]
  /// is the WAV of the same part of the clip, when the user keeps it.
  Future<int> sendVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
    int chatId = 0,
  });

  /// Whether the video sticker [webp] carries a sound (video-sticker: Sound in a
  /// video sticker).
  bool stickerHasSound(Uint8List webp);

  /// The path of a file with the sound of video sticker message [id], in the core's
  /// media cache, or null when it has none on this device.
  Future<String?> stickerSound(int id);

  /// The text drawn into the sticker [webp], for reading aloud, or null.
  String? stickerText(Uint8List webp);

  /// Whether a ThumbHash encodes a transparent image: the app renders such an
  /// image — a sticker — without an opaque bubble fill so its transparency
  /// reads (photo-sticker: Sticker is an image). Decoded by the core; false
  /// for bytes that are not a ThumbHash.
  bool thumbhashIsTransparent(Uint8List thumbhash);

  // --- Sticker library (sticker-library). A device-local store of saved
  // stickers; a saved sticker is an ordinary transparent Image, so re-sending
  // one reuses the image path with no re-encode. The library never leaves the
  // device — only a send (down the usual image path) or an export does. ---

  /// Saves a subject cutout to the device-local sticker library and returns its
  /// library id ([rgba]/[source]/[width]/[height] as in [sendSticker]); the
  /// existing id if the same bytes are already saved. Throws [CoreError] with
  /// [CoreErrorKind.stickerLibraryFull] when the library is at its cap.
  Future<int> saveStickerCutout(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
  });

  /// Saves a video sticker to the library, from pictures as in
  /// [sendVideoSticker]. Same cap and dedup as [saveStickerCutout].
  Future<int> saveVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
  });

  /// Saves an imported image file ([image] = its encoded JPEG/PNG/GIF/WebP
  /// bytes) to the library and returns its library id; not run through the
  /// cutout, so one without transparency gets round corners. Same cap and dedup as [saveStickerCutout].
  Future<int> saveStickerImported(Uint8List image);

  /// Saves an independent copy of received image message [id] to the library
  /// and returns its library id; the copy outlives the source message's expiry
  /// or deletion. Same cap and dedup as [saveStickerCutout].
  Future<int> saveStickerFromMessage(int id);

  /// The saved stickers, in library order (most-recent first by default).
  Future<List<SavedStickerView>> savedStickers();

  /// The WebP bytes of saved sticker [id], for display or export. Throws
  /// [CoreError] with [CoreErrorKind.noSuchMessage] if it is gone.
  Future<Uint8List> savedStickerImage(int id);

  /// Removes saved sticker [id] from the library.
  Future<void> deleteSavedSticker(int id);

  /// Reorders the library to [ids] (the full current set, front first).
  Future<void> reorderSavedStickers(List<int> ids);

  /// Sends saved sticker [id] into chat [chatId] as an ordinary image, reusing
  /// its stored bytes with no re-encode; returns the new message's local id.
  Future<int> sendSavedSticker(int id, {int chatId = 0});

  // --- Voice messages (message-content: Audio messages; app-ui: Record a voice
  // message, Play a voice message). The core makes the OGG/Opus, encrypts it,
  // uploads it and decrypts what comes back: the app only passes the
  // recorder's WAV in and plays the file path it gets out. ---

  /// Sends the recording [wav] (the file the recorder wrote) to chat [chatId];
  /// returns its local id. Throws [CoreError] with [CoreErrorKind.audioTooLong]
  /// for a clip over two minutes. Like an image it is queued at once,
  /// connected or not.
  Future<int> sendAudio(Uint8List wav, {int chatId = 0, int? replyTo});

  /// The path of voice message [id]'s clip, an OGG/Opus file in the core's media
  /// cache for a player to open: from the cache on this device, else downloaded
  /// first. The app never copies or keeps the file. Throws [CoreError] with
  /// [CoreErrorKind.mediaExpired] when the server no longer has it.
  Future<String> downloadAudio(int id);

  /// The path of voice message [id]'s clip if this device has it cached; never
  /// uses the network.
  Future<String?> cachedAudio(int id);

  /// Resends the clip of own voice message [id] as a new message; returns the
  /// new message's local id.
  Future<int> resendAudio(int id);

  // --- Video messages (message-content: Video messages; app-ui: Send a video,
  // Video bubble and player). The app's native plugin normalizes the clip to
  // H.264/MP4 and extracts the first frame; the core does only the blob crypto,
  // encrypts it, uploads it and decrypts what comes back. The app passes the
  // normalized [mp4] and the [firstFrameRgba] in and plays the file path it gets
  // out. ---

  /// Sends the already-normalized clip [mp4] (H.264/MP4 at the 480p/~1 Mbps
  /// target, ≤ 30 s) to chat [chatId] with an optional [caption] and [mentions]
  /// (UTF-16 ranges of the caption, like [sendImage]); returns its local id.
  /// [firstFrameRgba] ([frameWidth] x [frameHeight] RGBA) is the first frame the
  /// core turns into the bubble's ThumbHash; pass an empty list for no blur.
  /// Throws [CoreError] with [CoreErrorKind.videoTooLong] over 30 s,
  /// [CoreErrorKind.videoTooLarge] over the server's advertised cap, or
  /// [CoreErrorKind.notAVideo] for non-MP4 bytes. Like an image it is queued at
  /// once, connected or not.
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
  });

  /// The path of video message [id]'s clip, an MP4 file in the core's media
  /// cache for a player to open: from the cache on this device, else downloaded
  /// first. The app never copies or keeps the file. Throws [CoreError] with
  /// [CoreErrorKind.mediaExpired] when the server no longer has it.
  Future<String> downloadVideo(int id);

  /// The path of video message [id]'s clip if this device has it cached; never
  /// uses the network.
  Future<String?> cachedVideo(int id);

  /// Resends the clip of own video message [id] as a new message; returns the
  /// new message's local id.
  Future<int> resendVideo(int id);

  /// The blur a ThumbHash stands for, as a small PNG; null if the bytes are
  /// not a ThumbHash. Decoded by the core.
  Uint8List? thumbhashPreview(Uint8List thumbhash);

  /// The activity pet's sprite for [species] showing [animation]
  /// (activity-pet: Pet card). Drawn by the core; the app only paints it.
  PetSprite petSprite(PetSpecies species, PetAnimation animation);

  /// The still picture of [species] in the reaction [pose] (pet-reactions:
  /// Reaction art comes from the core).
  PetSprite reactionSprite(PetSpecies species, ReactionPose pose);

  /// The user's pet as the core derives it from activity; [appActive] is
  /// whether the app is in front (activity-pet: Activity drives the pet's
  /// state).
  Future<PetView> petState(bool appActive);

  /// Picks the user's pet, once, until it dies (activity-pet: Pick a pet once).
  Future<void> pickPet(PetSpecies species, String name);

  /// Whether pet nudges are on; off until the user turns them on (app-ui: Pet
  /// nudges are opt-in).
  Future<bool> petNotifications();

  /// Turns pet nudges on or off.
  Future<void> setPetNotifications(bool on);

  /// Whether other members see this user's pet's mood; off until the user
  /// turns it on (app-ui: Pet sharing is opt-in).
  Future<bool> petSharing();

  /// Turns pet sharing on or off for every member.
  Future<void> setPetSharing(bool on);

  /// vyrds-games: whether the server's referee plays [game]; the Games screen
  /// lists only these.
  Future<bool> gameOffered(GameName game);

  /// no-games: whether this user plays [game]. Pipopipette is on until they
  /// turn it off; Vyrds is off until they turn it on.
  Future<bool> plays(GameName game);

  /// no-games: whether [user] plays [game], so that game's pickers leave out
  /// those who do not and a DM with them offers no such game.
  Future<bool> userPlays(UserRef user, GameName game);

  /// no-games: turns [game] on or off. Turning a game off resigns its
  /// unfinished games first; turning the last game off fails while this user
  /// administers a game group.
  Future<void> setGameOn(GameName game, bool on);

  /// hidden-game-groups: Games need the server's referee. Whether the server
  /// offers games; with none, the app shows no game surface.
  Future<bool> gamesOffered();

  /// channels: Games in a channel. Whether the server offers games and takes
  /// them in channels too; with false, a channel offers no "Game" item.
  Future<bool> channelGamesOffered();

  /// no-games: the unfinished games turning Pipopipette off resigns.
  Future<List<UnfinishedGameView>> unfinishedGames();

  /// vyrds-games: Turning Vyrds off resigns unfinished games. The unfinished
  /// Vyrds games turning Vyrds off resigns.
  Future<List<UnfinishedGameView>> unfinishedVyrdsGames();

  /// no-games: the game groups this user administers; while there are any,
  /// the last game cannot be turned off.
  Future<List<String>> gameGroupsAdministered();

  /// When the pet will start reading hungry from inactivity, for scheduling a
  /// local nudge; null before the first connect.
  Future<DateTime?> petHungryAt();

  // --- Chats (direct-messages; app-ui: Chat list, change `dms`) ---

  /// Whether the server knows DMs: "Message" is offered only then.
  Future<bool> dmsAvailable();

  /// The chats: the main group (chat 0) first, then DMs, newest first,
  /// closed ones last.
  Future<List<ChatSummary>> chats();

  /// The open DM with [user], opened first if there is none; its chat id.
  Future<int> openDm(UserRef user);

  /// The newest [limit] messages of chat [chatId], oldest first.
  Future<List<ChatMessage>> historyIn(int chatId, int limit);

  /// [sendMessage] in chat [chatId].
  Future<int> sendMessageIn(
    int chatId,
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  });

  /// Deletes the message [id] in chat [chatId] for everyone (message-deletion:
  /// Who may delete): an admin in the lobby or a named group, or the sender in
  /// a DM. Throws if this device may not delete it.
  Future<int> deleteMessage(int chatId, int id);

  /// Reacts to message [id] in chat [chatId] with [pose]; the pose the user
  /// already has there removes it (pet-reactions: One reaction per person).
  Future<void> react(int chatId, int id, ReactionPose pose);

  /// [unseenMentions] in chat [chatId].
  Future<List<int>> unseenMentionsIn(int chatId);

  /// The user has seen chat [chatId] up to its newest message.
  Future<void> markChatRead(int chatId);

  /// The read mark of chat [chatId]: the local id of the newest message read
  /// last, or 0 when it was never read. The chat screen reads it on open to
  /// place the "New messages" divider (app-ui: Unread divider).
  Future<int> chatReadMark(int chatId);

  /// How to show [user]: "Ali (alice)", or the username alone.
  Future<String> displayName(UserRef user);

  /// [user]'s profile.
  Future<ProfileInfo> profile(UserRef user);

  /// Sets this user's display name and about text.
  Future<int> setProfile({String? displayName, String? about});

  /// The group's member devices.
  Future<List<MemberDevice>> members();

  /// The group's epoch on this device.
  Future<BigInt?> epoch();

  /// Whether this device's user is the admin.
  Future<bool> isAdmin();

  /// The admin's user, as the group names it (every member can tell); null
  /// before this device is in the group.
  Future<UserRef?> adminUser();

  /// admin-roles: the admins of the lobby (chat 0) or named group [chatId],
  /// sorted; empty for a DM.
  Future<List<UserRef>> groupAdmins(int chatId);

  /// Whether this user is an admin of the lobby or named group [chatId].
  Future<bool> isGroupAdmin(int chatId);

  /// A group admin sets the admin set of the lobby or named group [chatId].
  Future<void> setGroupAdmins(int chatId, List<UserRef> admins);

  /// Whether this user is a server-admin (the owner always is).
  Future<bool> isServerAdmin();

  /// device-pause: Quiet devices list. The quiet devices a server admin did not
  /// dismiss, by user. Works offline.
  Future<List<QuietUserView>> quietDevices();

  /// Hides a quiet device until it goes quiet anew. Works offline.
  Future<void> dismissQuietDevice(String device);

  /// How many quiet devices the admin was not notified of yet.
  Future<int> newQuietDevices();

  /// The admin was notified of every quiet device, or is looking at the list.
  Future<void> quietDevicesAnnounced();

  /// Sends a quiet device of [user] one wake.
  Future<NudgeResult> nudgeDevice(UserRef user, String device);

  /// Revokes one device of [user] for good.
  Future<void> evictDevice(UserRef user, String device);

  /// The owner makes [user] a server-admin; no group changes.
  Future<void> promoteServerAdmin(UserRef user);

  /// The owner takes [user]'s server-admin role.
  Future<void> demoteServerAdmin(UserRef user);

  /// The owner and the promoted server-admins.
  Future<ServerAdminsInfo> listServerAdmins();

  /// Admin: creates the group.
  Future<void> createGroup();

  /// Admin: a new invite for [username].
  Future<InviteInfo> createInvite(String username);

  /// Admin: the unused invites.
  Future<List<InviteInfo>> listInvites();

  /// Admin: revokes an unused invite.
  Future<void> revokeInvite(String code);

  /// Admin: a new invite for [username] in place of the open one, whichever
  /// phone made that.
  Future<InviteInfo> replaceInvite(String username);

  // --- invite-proof: who may invite, who waits, safety numbers ---

  /// The people whose invites let somebody in without the admin's phone; `null`
  /// until a lobby admin confirmed them with [setInviters].
  Future<List<UserRef>?> inviters();

  /// The members whose app must update before the inviters can be confirmed.
  Future<List<UserRef>> peopleWithOldApps();

  /// Lobby admin: confirms who may invite.
  Future<void> setInviters(List<UserRef> people);

  /// Admin: the people nothing proves an invite for.
  Future<List<WaitingPersonView>> waitingPeople();

  /// Admin: turns a waiting person away.
  Future<void> refuseWaiting(UserRef user);

  /// The safety number of this user or of a person this device knows, as its
  /// groups of digits.
  Future<List<String>?> safetyNumber(UserRef user);

  /// Begins comparing [user]'s safety number: the positions of the groups to
  /// type for [confirmTyped], counted from 0; `null` when only [confirmWhole] is
  /// left.
  Future<List<int>?> beginComparison(UserRef user);

  /// Ends a comparison with the groups it asked for. `true`: they match.
  Future<bool> confirmTyped(UserRef user, List<String> groups);

  /// Ends a comparison with the whole number.
  Future<bool> confirmWhole(UserRef user, String digits);

  /// The admin whose lobby this device stays out of until their safety number
  /// was compared.
  Future<UserRef?> heldAdmin();

  /// Stays out of the held lobby.
  Future<void> refuseHeldAdmin(UserRef user);

  // --- invite-verified-identity: badges and the challenge flow ---

  /// Admin: a new invite for [username] carrying an agreed shared-secret
  /// [question] the joiner answers with [answer] for the stronger badge. The
  /// answer stays on this device and never reaches the server.
  Future<InviteInfo> createInviteWithChallenge(
    String username,
    String question,
    String answer,
  );

  /// Admin: the typeable "paper invite" fields for an invite [code] that
  /// creates [user] — relay address, user id, code and the short TLS pin
  /// fingerprint — to write down or read aloud.
  Future<PaperInvite> paperInvite(String code, UserRef user);

  /// Joiner: signs up from a typed paper invite. The server's TLS key must
  /// match [fingerprint] — there is no trust-on-first-use. Call [start] next.
  Future<UserRef> registerPaper(
    String relayAddress,
    UserRef user,
    String code,
    String fingerprint,
  );

  /// Joiner: the agreed challenge question for this device's user, or null if
  /// its invite carried none.
  Future<String?> challengeQuestion();

  /// Joiner: binds the agreed [answer] to this device's identity key and
  /// uploads the proof. A too-weak answer throws.
  Future<void> answerChallenge(String answer);

  /// Admin: verifies [user]'s uploaded challenge proof against the agreed
  /// answer and, on success, mints the shared-secret badge.
  Future<ChallengeResult> verifyChallenge(UserRef user);

  /// Admin: revokes [user]'s verified badge.
  Future<void> revokeBadge(UserRef user);

  /// The verified-identity badge for [user], re-derived from the cached
  /// attestation and the current pinned keys.
  Future<VerifiedStatus> verifiedState(UserRef user);

  /// Fetches and caches the stored attestations of [users] so their badges
  /// can be shown.
  Future<void> refreshAttestations(List<UserRef> users);

  /// Admin: adds all devices of [user] to the group.
  Future<void> addUser(UserRef user);

  /// Admin: removes [user] from the group and the server.
  Future<void> removeUser(UserRef user);

  /// Whether the server knows named groups (it lists protocol version 3):
  /// "New group", "Rename" and "Close group" are offered only then.
  Future<bool> namedGroupsAvailable();

  /// Admin: creates a named group called [name] (optional) and adds the
  /// devices of [members]; returns its chat id.
  Future<int> createNamedGroup(String? name, List<UserRef> members);

  /// Admin: adds all devices of [user] to the named group [chatId].
  Future<void> addToGroup(int chatId, UserRef user);

  // --- Game pushes (change `referee-game-push`) ---

  /// The user's game push choice as this device holds it (game-push: Each user
  /// chooses every move or my turn); [GamePushSetting.myTurn] until picked.
  Future<GamePushSetting> gamePushSetting();

  /// Sets the game push choice; the core re-registers with every referee.
  /// Never sent to the chat server.
  Future<void> setGamePushSetting(GamePushSetting setting);

  /// The chat of a wire group id (a game push's), or `null` for an unknown
  /// group (game-push: A game push opens its game group). A hidden game
  /// group's id gives its parent chat.
  Future<int?> chatForGroupId(Uint8List groupId);

  // --- Hidden game groups (change `service-class-referee`) ---

  /// The chat the hidden game group [chatId] belongs to, or `null` for a chat
  /// that is not one or has no valid parent (hidden-game-groups: Hidden game
  /// groups never appear in any list).
  Future<int?> gameGroupParent(int chatId);

  /// The referee of the games in [chatId], shown only as "Referee" with the
  /// referee mark (service-accounts: Service accounts are never listed).
  Future<UserRef?> gameReferee(int chatId);

  /// Where own games in [chatId] stand with its hidden game group: the app
  /// shows "Setting up game…" while they wait, and "Couldn't set up the game"
  /// once they failed (hidden-game-groups: Games in a chat are played in its
  /// hidden game group).
  Future<GameSetupView> gameSetup(int chatId);

  /// Queues the own games in [chatId] that failed to set up again.
  Future<void> retryGameSetup(int chatId);

  /// Drops the own games in [chatId] that failed to set up or still wait to be;
  /// needs no connection.
  Future<void> dismissGameSetup(int chatId);

  /// Admin: removes [user] from the named group [chatId] (not from the lobby).
  Future<void> removeFromGroup(int chatId, UserRef user);

  /// Admin: sets the name of the named group [chatId].
  Future<int> renameGroup(int chatId, String name);

  /// Admin: closes the named group [chatId]; it becomes read-only.
  Future<void> closeGroup(int chatId);

  // --- Channels (change `channels`) ---

  /// Whether the app shows Channels: this device has the channels group, or is
  /// an admin's that can create the first channel (app-shell: Bottom
  /// navigation).
  Future<bool> showsChannels();

  /// Whether there is a channel the user neither joined nor has had in view
  /// (app-shell: A new channel shows a dot).
  Future<bool> hasUnseenChannel();

  /// The user has the Channels list in view. Kept on this device only.
  Future<void> markChannelsSeen();

  /// The Channels list: every live channel by name, joined or not, plus
  /// archived ones still joined (channels: Browse and read without joining).
  Future<List<ChannelInfo>> channels();

  /// Every channel the directory has named, archived ones included: what a
  /// channel mention can open (app-ui: Names in messages open what they name).
  Future<List<ChannelInfo>> knownChannels();

  /// Admin: creates the channel [name] (without `#`) and joins it; returns its
  /// chat id.
  Future<int> createChannel(String name);

  /// Admin: archives the channel [chatId] for everyone: read-only, history
  /// kept.
  Future<void> archiveChannel(int chatId);

  /// Joins the channel [chatId]: it shows in the chat list and notifies.
  Future<void> joinChannel(int chatId);

  /// Leaves the channel [chatId]: out of the chat list, no notifications;
  /// still readable from the Channels list.
  Future<void> leaveChannel(int chatId);

  /// Removes the closed DM [chatId] from this user's devices: the core tells the
  /// server, then deletes the chat and its messages (message-deletion: Remove a
  /// closed DM). Throws if it is not a closed DM or the server cannot be
  /// reached; nothing is deleted then.
  Future<void> removeClosedDm(int chatId);

  /// Removes the closed named group [chatId] from this user's devices, as
  /// [removeClosedDm] (message-deletion: Remove a closed group). Throws if it is
  /// not a closed named group or the server cannot be reached; nothing is
  /// deleted then.
  Future<void> removeClosedGroup(int chatId);

  // --- Moderation (block + report; change `report-and-block`) ---

  /// Blocks [user] on this device (moderation: Block a user): the core hides
  /// their messages and any DM and raises no notification for them. Local only —
  /// no RPC, no server marker, no sync to this user's other devices.
  Future<void> blockUser(UserRef user);

  /// Unblocks [user] on this device; their messages and DM are shown again.
  Future<void> unblockUser(UserRef user);

  /// Whether this device has blocked [user].
  Future<bool> isBlocked(UserRef user);

  /// The users this device has blocked.
  Future<List<UserRef>> blockedUsers();

  /// Reports message [id] to the admin (moderation: Report a message; Report a
  /// DM message): a group/lobby message is referenced, a DM message quoted. The
  /// core sends the report to the admin over a DM, reusing the existing path.
  Future<void> reportMessage(int id, String reason);

  /// Reports [user] to the admin (moderation: Report a user).
  Future<void> reportUser(UserRef user, String reason);

  /// Parses a report [text] the admin received (moderation: The admin sees
  /// reports), or `null` for an ordinary message.
  Future<ReportView?> parseReport(String text);

  // --- Notification prefs (notification-prefs; change `mute-notifications`) ---

  /// Mutes or unmutes the conversation [chatId] (notification-prefs: Mute a
  /// conversation): the core tells the server, then records it on this and the
  /// user's other devices. A muted conversation raises no wake push and no
  /// in-app notification while its messages still arrive. Throws (leaving it
  /// unmuted) if the server does not support it or cannot be reached.
  Future<void> setConversationMuted(int chatId, bool muted);

  /// Turns whole-app mute on or off (notification-prefs: Mute the whole app):
  /// while on, every conversation is silenced, overriding the per-conversation
  /// mutes.
  Future<void> setAppMuted(bool muted);

  /// Whether whole-app mute is on (notification-prefs: Mute the whole app).
  Future<bool> appMuted();

  // --- Local notifications (change `smarter-notifications`) ---

  /// What to show as notifications right now (local-notifications: The device
  /// builds the notification locally): per conversation with unread messages its
  /// type and unread count, plus pending admin-events. Metadata only: no sender,
  /// body or caption exists in it. Read it once the core has caught up.
  Future<NotificationSummaryView> notificationSummary();

  /// Forgets the pending admin-events up to [upTo] (the app notified for them, or
  /// the user is looking at the app).
  Future<void> clearAdminEvents(int upTo);

  /// Marks each given game-over as seen (local-notifications: Game over raises a
  /// first-person notification), so the summary leaves it out from then on. Call
  /// it after showing game-over notifications, or when the user is in the app.
  Future<void> clearGameNotifications(List<GameNotificationRef> games);

  // --- Presence (manual-presence; change `manual-presence`) ---

  /// Sets this user's own manual presence flag (manual-presence: Setting your
  /// status). Prefer [setMyPresence], which also updates [myPresence] at once.
  Future<void> setPresence(bool online);

  /// This user's own manual presence flag from the core (manual-presence: Manual
  /// status, never inferred).
  Future<PresenceStatus> loadMyPresence();

  /// The manual presence flag this device last learned for [user], or
  /// [PresenceStatus.unknown] when none is known — the app then shows no dot
  /// (manual-presence: Presence indicator on avatars).
  Future<PresenceStatus> presenceOf(UserRef user);

  /// The member devices of the named group [chatId].
  Future<List<MemberDevice>> groupMembers(int chatId);

  /// Admin: accepts [user]'s changed identity key.
  Future<bool> acceptIdentityKey(UserRef user);

  /// The owner re-trusts [user]'s changed safety number (admin-recovery): the
  /// re-trust prompt clears and the identity is verified again. On admin
  /// devices a key kept waiting is also accepted and the user re-added.
  Future<bool> acknowledgeIdentityKey(UserRef user);

  /// The users whose safety number changed and still await the owner's
  /// re-trust (admin-recovery: Admin re-key forces peer re-trust).
  Future<List<UserRef>> identityRetrustPending();
}
