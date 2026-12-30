// CoreService over the real Rust core (flutter_rust_bridge). The only file
// in lib/ besides main.dart that touches the bridge's Core.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show Int64List;
import 'package:package_info_plus/package_info_plus.dart';

import '../src/rust/api/core.dart' as rust;
import '../src/rust/api/text.dart' as rust_text;
import 'core_service.dart';

/// The platform channel that hands Dart the core's data folder (app-ui:
/// Data on the phone): iOS Application Support/core (no iCloud backup,
/// NSFileProtectionComplete), Android noBackupFilesDir/core.
const platformChannel = MethodChannel('vyajena/platform');

/// The real core.
class RustCoreService extends CoreService {
  rust.Core? _core;
  StreamSubscription<CoreEvent>? _subscription;

  rust.Core get _c {
    final core = _core;
    if (core == null) throw StateError('the core is not open');
    return core;
  }

  @override
  Future<void> openCore() async {
    final dataDir = await platformChannel.invokeMethod<String>('dataDir');
    if (dataDir == null) throw StateError('no data folder from the platform');
    // wire-transport: Minimum app version is enforced. The core states this
    // store version on every request; the server refuses one below its minimum.
    final appVersion = (await PackageInfo.fromPlatform()).version;
    final core = await rust.Core.open(
      dataDir: dataDir,
      appVersion: appVersion,
      deviceModel: await _deviceModel(),
    );
    // lock-safe-db-reads: the Rust core opened its SQLite database in WAL mode,
    // creating the `-shm` wal-index. Relax ONLY that content-free file to
    // NSFileProtectionCompleteUntilFirstUserAuthentication so the core's
    // background tick does not SIGBUS reading it while the device is locked;
    // the database and `-wal` stay NSFileProtectionComplete. Core.open is the
    // only place the core (re)enters WAL mode, so re-running it here applies the
    // class on every `-shm` creation. iOS only (Android has no Data Protection).
    // Best-effort: a native failure must not abort launch — if the relax throws,
    // continue (the `-shm` keeps the folder's class, the pre-existing risk), so
    // the only cost is that the rare SIGBUS window is not yet closed. Nothing is
    // logged: lib/ logs only the core service's one event line.
    if (defaultTargetPlatform == TargetPlatform.iOS) {
      try {
        await platformChannel.invokeMethod<void>('relaxDbShm');
      } on Object {
        // Ignored on purpose: see the best-effort note above.
      }
    }
    // desktop-macos: the macOS client withholds the outbound video path in v1
    // (No outbound video on desktop in v1). Tell the core so it refuses video
    // send even if a UI control slips through; receiving/playing is unaffected.
    if (defaultTargetPlatform == TargetPlatform.macOS) {
      core.setDesktop(desktop: true);
    }
    _core = core;
    _subscription = core.events().listen(handleEvent);
  }

  /// What the platform says this device is (`iPad13,4`, `Pixel 9`), for the name
  /// it has until its user names it; never the system's own device name, which
  /// often holds the owner's. Without it the core names the device by its system.
  Future<String?> _deviceModel() async {
    try {
      return await platformChannel.invokeMethod<String>('deviceModel');
    } on Object {
      return null;
    }
  }

  @override
  Future<void> startCore() => _c.start();

  @override
  Future<UpdateAdvisory> serverAdvisory() => _c.serverAdvisory();

  @override
  Future<String> runningVersion() async {
    // app-ui: Update nudge. The store version the user sees (CFBundleShort-
    // VersionString / Android versionName), set from pubspec `version` at build;
    // the build number after `+` is ignored by the comparison.
    final info = await PackageInfo.fromPlatform();
    return info.version;
  }

  @override
  Future<void> stopCore() => _c.stop();

  @override
  Future<void> deleteAccountCore() => _c.deleteAccount();

  @override
  Future<void> logoutCore() => _c.logout();

  @override
  Future<bool> holdsIdentityKey() => _c.holdsIdentityKey();

  @override
  Future<void> reconnectNow() async {
    await _core?.reconnectNow();
  }

  @override
  Future<void> requestResync() async {
    await _core?.requestResync();
  }

  @override
  Future<void> confirmReadd(int chatId, String device) async {
    await _core?.confirmReadd(chatId: chatId, device: device);
  }

  @override
  Future<List<ReaddQuestionView>> readdQuestions() => _c.readdQuestions();

  @override
  Future<void> dismissReadd(int chatId, String device) =>
      _c.dismissReadd(chatId: chatId, device: device);

  @override
  Future<WaitingReturnView?> waitingReturn(int chatId) =>
      _c.waitingReturn(chatId: chatId);

  @override
  Future<void> dismissWaitingReturn(int chatId) =>
      _c.dismissWaitingReturn(chatId: chatId);

  @override
  Future<ReturnSettingView?> returnSetting(int chatId) =>
      _c.returnSetting(chatId: chatId);

  @override
  Future<void> setAutoReturn(int chatId, bool on) =>
      _c.setAutoReturn(chatId: chatId, enabled: on);

  @override
  Future<List<UserRef>> awayMembers(int chatId) =>
      _c.awayMembers(chatId: chatId);

  @override
  Future<Uint8List> startGame(
    int chatId,
    int boxRows,
    int boxCols,
    List<UserRef> invitees,
    int openSeats,
    int moveTimeoutMs,
  ) => _c.startGame(
    chatId: chatId,
    boxRows: boxRows,
    boxCols: boxCols,
    invitees: invitees,
    openSeats: openSeats,
    moveTimeoutMs: moveTimeoutMs,
  );

  @override
  Future<Uint8List> startVyrdsGame(int chatId, List<UserRef> invitees) =>
      _c.startVyrdsGame(chatId: chatId, invitees: invitees);

  @override
  Future<void> joinVyrdsGame(int chatId, Uint8List gameId) =>
      _c.joinVyrdsGame(chatId: chatId, gameId: gameId);

  @override
  Future<void> beginVyrdsGame(int chatId, Uint8List gameId) =>
      _c.beginVyrdsGame(chatId: chatId, gameId: gameId);

  @override
  Future<List<VyrdsSeatsInfo>> vyrdsGames(int chatId) =>
      _c.vyrdsGames(chatId: chatId);

  @override
  Future<VyrdsSeatsInfo?> vyrdsGame(int chatId, Uint8List gameId) =>
      _c.vyrdsGame(chatId: chatId, gameId: gameId);

  @override
  Future<VyrdsTableInfo?> vyrdsTable(int chatId, Uint8List gameId) =>
      _c.vyrdsTable(chatId: chatId, gameId: gameId);

  @override
  Future<void> sendVyrdsMove(int chatId, Uint8List gameId, Uint8List move) =>
      _c.sendVyrdsMove(chatId: chatId, gameId: gameId, vyrdsMove: move);

  @override
  Future<Uint8List?> vyrdsPreview(
    int chatId,
    Uint8List gameId,
    Uint8List move,
  ) => _c.vyrdsPreview(chatId: chatId, gameId: gameId, vyrdsMove: move);

  @override
  Future<void> joinGame(int chatId, Uint8List gameId) =>
      _c.joinGame(chatId: chatId, gameId: gameId);

  @override
  Future<void> beginGame(int chatId, Uint8List gameId) =>
      _c.beginGame(chatId: chatId, gameId: gameId);

  @override
  Future<void> claimTimeout(int chatId, Uint8List gameId) =>
      _c.claimTimeout(chatId: chatId, gameId: gameId);

  @override
  Future<void> exitGame(int chatId, Uint8List gameId) =>
      _c.exitGame(chatId: chatId, gameId: gameId);

  @override
  Future<void> playMove(
    int chatId,
    Uint8List gameId,
    GameOrientation orientation,
    int row,
    int col,
  ) => _c.playMove(
    chatId: chatId,
    gameId: gameId,
    orientation: orientation,
    row: row,
    col: col,
  );

  @override
  Future<GameView?> gameState(int chatId, Uint8List gameId) =>
      _c.gameState(chatId: chatId, gameId: gameId);

  @override
  Future<List<Uint8List>> gamesInChat(int chatId) =>
      _c.gamesInChat(chatId: chatId);

  @override
  Future<GameBoardMax> gameBoardMax() => _c.gameBoardMax();

  @override
  Future<void> dispose() async {
    await _subscription?.cancel();
    await super.dispose();
  }

  @override
  Future<UserRef?> userId() => _c.userId();

  @override
  Future<String?> deviceId() => _c.deviceId();

  @override
  InvitePreview parseInvite(String text) => rust_text.parseInvite(text: text);

  @override
  bool textFits(String text) => rust.textFits(text: text);

  @override
  Future<UserRef> register(String inviteText) async {
    final user = await _c.register(inviteText: inviteText);
    await becameUser(user);
    return user;
  }

  @override
  Future<String> linkRequest() => _c.linkRequest();

  @override
  Future<UserRef> completeLink(String approvalText) async {
    final user = await _c.completeLink(approvalText: approvalText);
    await becameUser(user);
    return user;
  }

  @override
  Future<String> approveLink(String requestText) =>
      _c.approveLink(requestText: requestText);

  @override
  Future<List<OwnDeviceView>> ownDevices() => _c.ownDevices();

  @override
  Future<List<OwnDeviceView>> refreshOwnDevices() => _c.refreshOwnDevices();

  @override
  Future<List<DeviceNameView>> deviceNames() => _c.deviceNames();

  @override
  Future<void> renameDevice(String device, String name) =>
      _c.renameDevice(device: device, name: name);

  @override
  Future<void> revokeDevice(String device) => _c.revokeDevice(device: device);

  @override
  Future<void> setPushToken(PushPlatform platform, String token) =>
      _c.setPushToken(platform: platform, token: token);

  @override
  Future<void> clearPushToken() => _c.clearPushToken();

  @override
  Future<bool> hasUnsent() => _c.hasUnsent();

  @override
  Future<List<ChatMessage>> history(int limit) => _c.history(limit: limit);

  @override
  Future<ChatMessage?> message(int id) => _c.message(id: id);

  @override
  Future<int> sendText(String text) => _c.sendText(text: text);

  @override
  Future<int> sendMessage(
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  }) => _c.sendMessage(text: text, mentions: mentions, replyTo: replyTo);

  @override
  Future<List<int>> unseenMentions() async => [
    for (final id in await _c.unseenMentions()) id.toInt(),
  ];

  @override
  Future<bool> markMentionSeen(int id) => _c.markMentionSeen(id: id);

  @override
  Future<int> sendImage(
    Uint8List picked, {
    int chatId = 0,
    String? caption,
    List<MentionSpan> mentions = const [],
  }) async => (await _c.sendImageIn(
    chatId: chatId,
    picked: picked,
    caption: caption,
    mentions: mentions,
  )).toInt();

  @override
  Future<CardDefaultsView> cardFromLink(String link) =>
      _c.cardFromLink(link: link);

  @override
  Future<int> sendCard({
    int chatId = 0,
    Uint8List? picture,
    String? caption,
    String? link,
    String? note,
  }) async => (await _c.sendCardIn(
    chatId: chatId,
    picture: picture,
    caption: caption,
    link: link,
    note: note,
  )).toInt();

  @override
  Future<Uint8List> downloadImage(int id) => _c.downloadImage(id: id);

  @override
  Future<Uint8List?> cachedImage(int id) => _c.cachedImage(id: id);

  @override
  Future<int> resendImage(int id) async =>
      (await _c.resendImage(id: id)).toInt();

  @override
  Future<int> sendSticker(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
    int chatId = 0,
  }) async => (await _c.sendStickerIn(
    chatId: chatId,
    source: source,
    rgba: rgba,
    width: width,
    height: height,
    text: text,
  )).toInt();

  @override
  Future<int> sendVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
    int chatId = 0,
  }) async => (await _c.sendVideoStickerIn(
    chatId: chatId,
    rgba: rgba,
    edge: edge,
    text: text,
    sound: sound,
  )).toInt();

  @override
  bool stickerHasSound(Uint8List webp) => rust.stickerHasSound(webp: webp);

  @override
  Future<String?> stickerSound(int id) => _c.stickerSound(id: id);

  @override
  String? stickerText(Uint8List webp) => rust.stickerText(webp: webp);

  @override
  bool thumbhashIsTransparent(Uint8List thumbhash) =>
      rust.thumbhashIsTransparent(thumbhash: thumbhash);

  @override
  Future<int> saveStickerCutout(
    Uint8List rgba, {
    required StickerSource source,
    required int width,
    required int height,
    StickerText? text,
  }) async => (await _c.saveStickerCutout(
    source: source,
    rgba: rgba,
    width: width,
    height: height,
    text: text,
  )).toInt();

  @override
  Future<int> saveVideoSticker(
    Uint8List rgba, {
    required int edge,
    StickerText? text,
    Uint8List? sound,
  }) async => (await _c.saveVideoSticker(
    rgba: rgba,
    edge: edge,
    text: text,
    sound: sound,
  )).toInt();

  @override
  Future<int> saveStickerImported(Uint8List image) async =>
      (await _c.saveStickerImported(image: image)).toInt();

  @override
  Future<int> saveStickerFromMessage(int id) async =>
      (await _c.saveStickerFromMessage(id: id)).toInt();

  @override
  Future<List<SavedStickerView>> savedStickers() => _c.savedStickers();

  @override
  Future<Uint8List> savedStickerImage(int id) => _c.savedStickerImage(id: id);

  @override
  Future<void> deleteSavedSticker(int id) => _c.deleteSavedSticker(id: id);

  @override
  Future<void> reorderSavedStickers(List<int> ids) =>
      _c.reorderSavedStickers(ids: Int64List.fromList(ids));

  @override
  Future<int> sendSavedSticker(int id, {int chatId = 0}) async =>
      (await _c.sendSavedStickerIn(chatId: chatId, id: id)).toInt();

  @override
  Future<int> sendAudio(Uint8List wav, {int chatId = 0, int? replyTo}) async =>
      (await _c.sendAudioIn(
        chatId: chatId,
        wav: wav,
        replyTo: replyTo,
      )).toInt();

  @override
  Future<String> downloadAudio(int id) => _c.downloadAudio(id: id);

  @override
  Future<String?> cachedAudio(int id) => _c.cachedAudio(id: id);

  @override
  Future<int> resendAudio(int id) async =>
      (await _c.resendAudio(id: id)).toInt();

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
  }) async => (await _c.sendVideoIn(
    chatId: chatId,
    mp4: mp4,
    durationMs: durationMs,
    width: width,
    height: height,
    firstFrameRgba: firstFrameRgba ?? Uint8List(0),
    frameWidth: frameWidth,
    frameHeight: frameHeight,
    caption: caption,
    mentions: mentions,
  )).toInt();

  @override
  Future<String> downloadVideo(int id) => _c.downloadVideo(id: id);

  @override
  Future<String?> cachedVideo(int id) => _c.cachedVideo(id: id);

  @override
  Future<int> resendVideo(int id) async =>
      (await _c.resendVideo(id: id)).toInt();

  @override
  Future<int> forwardMedia(int id, int chatId) async =>
      (await _c.forwardMedia(id: id, chatId: chatId)).toInt();

  @override
  Future<GalleryImageView> galleryImage(int id) => _c.galleryImage(id: id);

  @override
  Uint8List? thumbhashPreview(Uint8List thumbhash) =>
      rust.thumbhashPreview(thumbhash: thumbhash);

  @override
  PetSprite petSprite(PetSpecies species, PetAnimation animation) =>
      rust.petSprite(species: species, animation: animation);

  @override
  PetSprite reactionSprite(PetSpecies species, ReactionPose pose) =>
      rust.reactionSprite(species: species, pose: pose);

  @override
  Future<PetView> petState(bool appActive) => _c.petState(appActive: appActive);

  @override
  Future<void> pickPet(PetSpecies species, String name) =>
      _c.pickPet(species: species, name: name);

  @override
  Future<bool> petNotifications() => _c.petNotifications();

  @override
  Future<void> setPetNotifications(bool on) => _c.setPetNotifications(on_: on);

  @override
  Future<bool> petSharing() => _c.petSharing();

  @override
  Future<void> setPetSharing(bool on) => _c.setPetSharing(on_: on);

  @override
  Future<bool> gameOffered(GameName game) => _c.gameOffered(game: game);

  @override
  Future<bool> plays(GameName game) => _c.plays(game: game);

  @override
  Future<bool> userPlays(UserRef user, GameName game) =>
      _c.userPlays(user: user, game: game);

  @override
  Future<void> setGameOn(GameName game, bool on) =>
      _c.setGameOn(game: game, on_: on);

  @override
  Future<bool> gamesOffered() => _c.gamesOffered();

  @override
  Future<bool> channelGamesOffered() => _c.channelGamesOffered();

  @override
  Future<List<UnfinishedGameView>> unfinishedGames() => _c.unfinishedGames();

  @override
  Future<List<UnfinishedGameView>> unfinishedVyrdsGames() =>
      _c.unfinishedVyrdsGames();

  @override
  Future<List<String>> gameGroupsAdministered() => _c.gameGroupsAdministered();

  @override
  Future<DateTime?> petHungryAt() async {
    final ms = await _c.petHungryAtMs();
    return ms == null ? null : DateTime.fromMillisecondsSinceEpoch(ms.toInt());
  }

  @override
  Future<bool> dmsAvailable() => _c.dmsAvailable();

  @override
  Future<List<ChatSummary>> chats() => _c.chats();

  @override
  Future<int> openDm(UserRef user) => _c.openDm(user: user);

  @override
  Future<List<ChatMessage>> historyIn(int chatId, int limit) =>
      _c.historyIn(chatId: chatId, limit: limit);

  @override
  Future<int> sendMessageIn(
    int chatId,
    String text, {
    List<MentionSpan> mentions = const [],
    int? replyTo,
  }) => _c.sendMessageIn(
    chatId: chatId,
    text: text,
    mentions: mentions,
    replyTo: replyTo,
  );

  @override
  Future<int> deleteMessage(int chatId, int id) =>
      _c.deleteMessage(chatId: chatId, id: id);

  @override
  Future<void> react(int chatId, int id, ReactionPose pose) =>
      _c.react(chatId: chatId, id: id, pose: pose);

  @override
  Future<List<int>> unseenMentionsIn(int chatId) async => [
    for (final id in await _c.unseenMentionsIn(chatId: chatId)) id.toInt(),
  ];

  @override
  Future<void> markChatRead(int chatId) => _c.markChatRead(chatId: chatId);

  @override
  Future<int> chatReadMark(int chatId) => _c.chatReadMark(chatId: chatId);

  @override
  Future<String> displayName(UserRef user) => _c.displayName(user: user);

  @override
  Future<ProfileInfo> profile(UserRef user) => _c.profile(user: user);

  @override
  Future<int> setProfile({String? displayName, String? about}) =>
      _c.setProfile(displayName: displayName, about: about);

  @override
  Future<List<MemberDevice>> members() => _c.members();

  @override
  Future<BigInt?> epoch() => _c.epoch();

  @override
  Future<bool> isAdmin() => _c.isAdmin();

  @override
  Future<UserRef?> adminUser() => _c.adminUser();

  @override
  Future<void> createGroup() => _c.createGroup();

  @override
  Future<InviteInfo> createInvite(String username) =>
      _c.createInvite(username: username);

  @override
  Future<List<InviteInfo>> listInvites() => _c.listInvites();

  @override
  Future<void> revokeInvite(String code) => _c.revokeInvite(code: code);

  @override
  Future<InviteInfo> replaceInvite(String username) =>
      _c.replaceInvite(username: username);

  @override
  Future<List<UserRef>?> inviters() => _c.inviters();

  @override
  Future<List<UserRef>> peopleWithOldApps() => _c.peopleWithOldApps();

  @override
  Future<void> setInviters(List<UserRef> people) =>
      _c.setInviters(people: people);

  @override
  Future<List<WaitingPersonView>> waitingPeople() => _c.waitingPeople();

  @override
  Future<void> refuseWaiting(UserRef user) => _c.refuseWaiting(user: user);

  @override
  Future<List<String>?> safetyNumber(UserRef user) =>
      _c.safetyNumber(user: user);

  @override
  Future<List<int>?> beginComparison(UserRef user) =>
      _c.beginComparison(user: user);

  @override
  Future<bool> confirmTyped(UserRef user, List<String> groups) =>
      _c.confirmTyped(user: user, groups: groups);

  @override
  Future<bool> confirmWhole(UserRef user, String digits) =>
      _c.confirmWhole(user: user, digits: digits);

  @override
  Future<UserRef?> heldAdmin() => _c.heldAdmin();

  @override
  Future<void> refuseHeldAdmin(UserRef user) => _c.refuseHeldAdmin(user: user);

  @override
  Future<InviteInfo> createInviteWithChallenge(
    String username,
    String question,
    String answer,
  ) => _c.createInviteWithChallenge(
    username: username,
    question: question,
    answer: answer,
  );

  @override
  Future<PaperInvite> paperInvite(String code, UserRef user) =>
      _c.paperInvite(code: code, user: user);

  @override
  Future<UserRef> registerPaper(
    String relayAddress,
    UserRef user,
    String code,
    String fingerprint,
  ) => _c.registerPaper(
    relayAddress: relayAddress,
    user: user,
    code: code,
    fingerprint: fingerprint,
  );

  @override
  Future<String?> challengeQuestion() => _c.challengeQuestion();

  @override
  Future<void> answerChallenge(String answer) =>
      _c.answerChallenge(answer: answer);

  @override
  Future<ChallengeResult> verifyChallenge(UserRef user) =>
      _c.verifyChallenge(user: user);

  @override
  Future<void> revokeBadge(UserRef user) => _c.revokeBadge(user: user);

  @override
  Future<VerifiedStatus> verifiedState(UserRef user) =>
      _c.verifiedState(user: user);

  @override
  Future<void> refreshAttestations(List<UserRef> users) =>
      _c.refreshAttestations(users: users);

  @override
  Future<void> addUser(UserRef user) => _c.addUser(user: user);

  @override
  Future<void> removeUser(UserRef user) => _c.removeUser(user: user);

  @override
  Future<bool> namedGroupsAvailable() => _c.namedGroupsAvailable();

  @override
  Future<int> createNamedGroup(String? name, List<UserRef> members) =>
      _c.createNamedGroup(name: name, members: members);

  @override
  Future<void> addToGroup(int chatId, UserRef user) =>
      _c.addToGroup(chatId: chatId, user: user);

  @override
  Future<void> removeFromGroup(int chatId, UserRef user) =>
      _c.removeFromGroup(chatId: chatId, user: user);

  @override
  Future<List<UserRef>> groupAdmins(int chatId) =>
      _c.groupAdmins(chatId: chatId);

  @override
  Future<bool> isGroupAdmin(int chatId) => _c.isGroupAdmin(chatId: chatId);

  @override
  Future<void> setGroupAdmins(int chatId, List<UserRef> admins) =>
      _c.setGroupAdmins(chatId: chatId, admins: admins);

  @override
  Future<bool> isServerAdmin() => _c.isServerAdmin();

  @override
  Future<List<QuietUserView>> quietDevices() => _c.quietDevices();

  @override
  Future<void> dismissQuietDevice(String device) =>
      _c.dismissQuietDevice(device: device);

  @override
  Future<int> newQuietDevices() => _c.newQuietDevices();

  @override
  Future<void> quietDevicesAnnounced() => _c.quietDevicesAnnounced();

  @override
  Future<NudgeResult> nudgeDevice(UserRef user, String device) =>
      _c.nudgeDevice(user: user, device: device);

  @override
  Future<void> evictDevice(UserRef user, String device) =>
      _c.evictDevice(user: user, device: device);

  @override
  Future<void> promoteServerAdmin(UserRef user) =>
      _c.promoteServerAdmin(user: user);

  @override
  Future<void> demoteServerAdmin(UserRef user) =>
      _c.demoteServerAdmin(user: user);

  @override
  Future<ServerAdminsInfo> listServerAdmins() => _c.listServerAdmins();

  @override
  Future<int> renameGroup(int chatId, String name) =>
      _c.renameGroup(chatId: chatId, name: name);

  @override
  Future<void> closeGroup(int chatId) => _c.closeGroup(chatId: chatId);

  @override
  Future<void> removeClosedDm(int chatId) => _c.removeClosedDm(chatId: chatId);

  @override
  Future<void> removeClosedGroup(int chatId) =>
      _c.removeClosedGroup(chatId: chatId);

  @override
  Future<bool> showsChannels() => _c.showsChannels();

  @override
  Future<bool> hasUnseenChannel() => _c.hasUnseenChannel();

  @override
  Future<void> markChannelsSeen() => _c.markChannelsSeen();

  @override
  Future<List<ChannelInfo>> channels() => _c.channels();

  @override
  Future<List<ChannelInfo>> knownChannels() => _c.knownChannels();

  @override
  Future<int> createChannel(String name) => _c.createChannel(name: name);

  @override
  Future<void> archiveChannel(int chatId) => _c.archiveChannel(chatId: chatId);

  @override
  Future<void> joinChannel(int chatId) => _c.joinChannel(chatId: chatId);

  @override
  Future<void> leaveChannel(int chatId) => _c.leaveChannel(chatId: chatId);

  @override
  Future<void> blockUser(UserRef user) => _c.blockUser(user: user);

  @override
  Future<void> unblockUser(UserRef user) => _c.unblockUser(user: user);

  @override
  Future<bool> isBlocked(UserRef user) => _c.isBlocked(user: user);

  @override
  Future<List<UserRef>> blockedUsers() => _c.blockedUsers();

  @override
  Future<void> reportMessage(int id, String reason) =>
      _c.reportMessage(id: id, reason: reason);

  @override
  Future<void> reportUser(UserRef user, String reason) =>
      _c.reportUser(user: user, reason: reason);

  @override
  Future<ReportView?> parseReport(String text) => _c.parseReport(text: text);

  @override
  Future<void> setConversationMuted(int chatId, bool muted) =>
      _c.setConversationMuted(chatId: chatId, muted: muted);

  @override
  Future<GamePushSetting> gamePushSetting() => _c.gamePushSetting();

  @override
  Future<void> setGamePushSetting(GamePushSetting setting) =>
      _c.setGamePushSetting(setting: setting);

  @override
  Future<int?> chatForGroupId(Uint8List groupId) async =>
      (await _c.chatForGroupId(groupId: groupId))?.toInt();

  @override
  Future<int?> gameGroupParent(int chatId) async =>
      (await _c.gameGroupParent(chatId: chatId))?.toInt();

  @override
  Future<UserRef?> gameReferee(int chatId) => _c.gameReferee(chatId: chatId);

  @override
  Future<GameSetupView> gameSetup(int chatId) => _c.gameSetup(chatId: chatId);

  @override
  Future<void> retryGameSetup(int chatId) => _c.retryGameSetup(chatId: chatId);

  @override
  Future<void> dismissGameSetup(int chatId) =>
      _c.dismissGameSetup(chatId: chatId);

  @override
  Future<void> setAppMuted(bool muted) => _c.setAppMuted(muted: muted);

  @override
  Future<bool> appMuted() => _c.appMuted();

  @override
  Future<NotificationSummaryView> notificationSummary() =>
      _c.notificationSummary();

  @override
  Future<void> clearAdminEvents(int upTo) => _c.clearAdminEvents(upTo: upTo);

  @override
  Future<void> clearGameNotifications(List<GameNotificationRef> games) =>
      _c.clearGameNotifications(games: games);

  @override
  Future<void> setPresence(bool online) => _c.setPresence(online: online);

  @override
  Future<PresenceStatus> loadMyPresence() => _c.myPresence();

  @override
  Future<PresenceStatus> presenceOf(UserRef user) => _c.presenceOf(user: user);

  @override
  Future<List<MemberDevice>> groupMembers(int chatId) =>
      _c.groupMembers(chatId: chatId);

  @override
  Future<bool> acceptIdentityKey(UserRef user) =>
      _c.acceptIdentityKey(user: user);

  @override
  Future<bool> acknowledgeIdentityKey(UserRef user) =>
      _c.acknowledgeIdentityKey(user: user);

  @override
  Future<List<UserRef>> identityRetrustPending() => _c.identityRetrustPending();
}
