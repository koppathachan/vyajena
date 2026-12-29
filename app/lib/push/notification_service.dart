// app-ui: Notification detail level; Type-aware notification wording; A
// notification opens its conversation (change `smarter-notifications`).
//
// The server's push is a content-free wake (message-delivery: Wake push payload
// is content-free and metadata-minimal). Everything a person reads is made here,
// on the device, from the core's summary of types and unread counts
// (local-notifications: The device builds the notification locally):
//
// - Android: the data wake reaches [handleWake]: the core catches up, the summary
//   is rendered at the chosen detail level and posted as local notifications.
// - iOS: the system shows the server's "New message" alert and the Notification
//   Service Extension rewrites it from the push's own `queued` count ("3 new
//   messages") and the saved theme sound; it reads nothing the app saved about
//   unread chats, decrypts nothing and sees no sender. A referee's game push is
//   the one exception it opens, in Rust (`push-open`), with this device's game
//   push key (game-push: The iOS extension opens a game push without the core).
//
// Nothing here reads message text or a sender: the summary has none.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../app/arcade/app_theme.dart';
import '../app/theme_mode.dart';
import '../chat/open_chats.dart';
import '../core/core_service.dart';
import 'device_notice.dart';
import 'notification_text.dart';
import 'push_platform.dart';

/// How long the connection stays quiet before a wake counts as caught up.
const kWakeQuiet = Duration(milliseconds: 1200);

/// The most a wake may take when the phone gives no limit: a catch-up inside
/// the push callback has only a few seconds (Android 7-11, or when no job could
/// be scheduled). The phone's expedited job passes a longer one (change
/// `android-wake-fallback`).
const kWakeLimit = Duration(seconds: 8);

/// How long after the last message received in the background the app posts
/// its notification, so a burst posts once (change `notify-after-background`).
const kBackgroundNotifyDelay = Duration(milliseconds: 400);

/// Messages received this long before the app left the foreground count as
/// received in the background if still unread then: the user may have left
/// before seeing them (change `notify-after-background`).
const kRecentArrivals = Duration(seconds: 2);

/// At most one cue sound in this time (change `inapp-message-cue`).
const kCueSoundGap = Duration(seconds: 2);

/// How long after the last change of unread state the badge is brought up to
/// date, so a burst updates it once (local-notifications: One unread rule).
const kBadgeDelay = Duration(milliseconds: 300);

/// What the in-app banner shows for a message that arrived in a chat not on
/// screen (change `inapp-message-cue`).
class InAppCue {
  const InAppCue({
    required this.chatId,
    required this.sender,
    required this.text,
  });

  final int chatId;

  /// The sender's name, shown on screen only.
  final String sender;

  /// The notification's own words for the chat ("2 new in Work").
  final String text;
}

/// Builds and posts the app's local notifications, and opens the conversation
/// a tapped one is for.
class NotificationService {
  NotificationService({
    required this.core,
    required this.api,
    this.onOpen,
    this.isForeground = _lifecycleResumed,
    this.quiet = kWakeQuiet,
    this.catchUpQuiet = kWakeQuiet,
    this.badgeDelay = kBadgeDelay,
    this.limit = kWakeLimit,
    this.backgroundDelay = kBackgroundNotifyDelay,
    this.storeReadable,
    this.sounds = notificationSounds,
    this.onCue,
    this.senderName,
    this.isChatOpen = OpenChats.isOpen,
  });

  final CoreService core;
  final PushPlatformApi api;

  /// Opens the conversation a tap names (null: the chat list).
  final void Function(NotificationTap tap)? onOpen;

  /// Whether the app is in front (then the core is connected and a notification
  /// would only repeat what is on screen).
  final bool Function() isForeground;

  /// How quiet the connection stays before a wake counts as caught up.
  final Duration quiet;

  /// How quiet the stream stays after a start, resume or reconnect before
  /// messages count as live and may raise the in-app cue (app-ui: In-app cue
  /// only for live messages).
  final Duration catchUpQuiet;

  /// How long after a change of unread state the badge is refreshed.
  final Duration badgeDelay;

  /// The most a wake may take.
  final Duration limit;

  /// How long after a message in the background the app posts.
  final Duration backgroundDelay;

  /// Whether the core's database may be read now (iOS: protected data is
  /// available, the phone is unlocked). Null: only while the core runs.
  final Future<bool> Function()? storeReadable;

  /// arcade-sounds: the theme's sounds. Read from the phone's store by default so the
  /// headless wake can reach it; a fake in tests.
  final Future<ThemeSounds> Function() sounds;

  /// Shows the in-app banner (and plays the sound when [sound]) for a message
  /// that arrived in a chat not on screen; null: no in-app cue.
  final void Function(InAppCue cue, {required bool sound})? onCue;

  /// The display name of a sender; null: the username.
  final Future<String> Function(UserRef sender)? senderName;

  /// Whether a chat is on screen now.
  final bool Function(int chatId) isChatOpen;

  DateTime? _lastCueSound;

  /// Whether a catch-up is delivering backlog now: no cue until it is quiet.
  bool _catchingUp = true;
  Timer? _catchUpTimer;
  Timer? _badgeTimer;

  StreamSubscription<NotificationTap>? _taps;
  AppLifecycleListener? _lifecycle;
  Future<void> _queue = Future.value();

  /// Wakes run one after another: one's end never stops the core under the
  /// next one.
  Future<void> _wakes = Future.value();

  /// Ends the running wake's wait for the catch-up, if one waits.
  void Function()? _abortWait;

  /// Set by [abortWake] until the running wake ends.
  bool _aborted = false;

  /// The background watch (change `notify-after-background`): the chats of the
  /// messages received in the background (or just before leaving) not yet
  /// announced, recent arrivals while in front, the event subscription, its
  /// debounce, and a counter that makes a stale debounce do nothing.
  final Set<int> _arrivedChats = {};
  final List<(DateTime, int)> _recent = [];
  StreamSubscription<CoreEvent>? _arrivals;
  Timer? _arrivalTimer;
  bool _inBackground = false;
  int _watch = 0;

  /// Device notices are posted one after another, so two changes at once never
  /// announce the same devices twice.
  Future<void> _notices = Future.value();

  static bool _lifecycleResumed() =>
      WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed;

  /// Starts following taps and wakes.
  void start() {
    api.wakeHandler = handleWake;
    api.wakeAbortHandler = abortWake;
    _taps = api.taps.listen(_tapped);
    _arrivals = core.events.listen(_onEvent);
    core.connection.addListener(_noteConnection);
    core.state.addListener(_forgetConnection);
    _catchUp();
    core.addBeforeStop(_flushArrivals);
    // The saved words (and the badge) are brought up to date as the app goes
    // to the background, which is also when a changed detail level matters.
    _lifecycle = AppLifecycleListener(
      // The app is leaving the screen: Android reports `paused` only seconds
      // later, and a message arriving in between must still be announced
      // (change `notify-after-background`).
      onInactive: () => unawaited(watchBackground()),
      onPause: () {
        unawaited(watchBackground());
        unawaited(_seen().then((_) => refreshSnapshot()));
      },
      onResume: () {
        stopWatching();
        _catchUp();
        unawaited(_seen());
      },
    );
    unawaited(_launchTap());
  }

  Future<void> dispose() async {
    core.removeBeforeStop(_flushArrivals);
    core.connection.removeListener(_noteConnection);
    core.state.removeListener(_forgetConnection);
    stopWatching();
    _catchUpTimer?.cancel();
    _badgeTimer?.cancel();
    await _arrivals?.cancel();
    api.wakeHandler = null;
    api.wakeAbortHandler = null;
    _lifecycle?.dispose();
    await _taps?.cancel();
  }

  /// Done when every queued step has run (tests).
  @visibleForTesting
  Future<void> get idle => _queue.then((_) => _notices);

  Future<void> _launchTap() async {
    try {
      final tap = await api.takeLaunchTap();
      if (tap != null) _tapped(tap);
    } on Object {
      // No launch tap to read: the app opened normally.
    }
  }

  bool _wasConnected = false;

  /// The time is saved as a connection comes up and as it ends, and while it
  /// lasts whenever the app leaves the screen (device-pause: Nudge a quiet
  /// device).
  void _noteConnection() {
    final connected = core.connection.value == ConnectionStatus.connected;
    if (connected || _wasConnected) unawaited(_saveConnected(DateTime.now()));
    _wasConnected = connected;
  }

  /// Logged out: there is no device to remind of.
  void _forgetConnection() {
    if (core.state.value == CoreState.unregistered) {
      _wasConnected = false;
      unawaited(_saveConnected(null));
    }
  }

  Future<void> _saveConnected(DateTime? at) async {
    try {
      await api.saveLastConnected(at);
    } on Object {
      // The phone adds no reminder then.
    }
  }

  /// A device asks to be back, or devices went quiet: one notification each,
  /// never something over the screen in use.
  void _onDeviceEvent(CoreEvent event) {
    final step = switch (event) {
      CoreEvent_ReaddPrompt() => _announceQuestions,
      CoreEvent_ReaddQuestionsChanged() => _clearAnswered,
      CoreEvent_QuietDevicesChanged() => _announceQuiet,
      _ => null,
    };
    if (step == null) return;
    _notices = _notices.then((_) => step()).catchError((Object _) {});
  }

  Future<void> _announceQuestions() async {
    final open = [
      for (final q in await core.readdQuestions())
        if (!q.agreed) q,
    ];
    if (open.isEmpty || await core.appMuted()) return;
    final chat = (await core.chats())
        .where((c) => c.chatId == open.first.chatId)
        .firstOrNull;
    await api.showDeviceNotice(
      DeviceNotice.readd,
      readdNoticeText(open.length, chat?.kind),
    );
  }

  Future<void> _clearAnswered() async {
    if ((await core.readdQuestions()).any((q) => !q.agreed)) return;
    await api.clearDeviceNotice(DeviceNotice.readd);
  }

  Future<void> _announceQuiet() async {
    final count = await core.newQuietDevices();
    if (count == 0) {
      if ((await core.quietDevices()).isEmpty) {
        await api.clearDeviceNotice(DeviceNotice.quiet);
      }
      return;
    }
    if (!await core.appMuted()) {
      await api.showDeviceNotice(DeviceNotice.quiet, quietNoticeText(count));
    }
    await core.quietDevicesAnnounced();
  }

  void _tapped(NotificationTap tap) {
    final chat = tap.chatId;
    if (chat != null) {
      unawaited(api.clearConversation(chat).catchError((Object _) {}));
    }
    onOpen?.call(tap);
  }

  /// The user has been in the app, so its admin-events and game-overs need no
  /// notification.
  Future<void> _seen() async {
    try {
      final summary = await core.notificationSummary();
      if (summary.adminEvents.isNotEmpty) {
        await core.clearAdminEvents(
          summary.adminEvents.map((e) => e.id).reduce(_max),
        );
      }
      await _clearGames(summary.games);
    } on Object {
      // Not open yet: nothing pending to clear.
    }
  }

  /// Marks the shown game-overs seen so they fire once (local-notifications:
  /// Game over raises a first-person notification). Best effort: a failure only
  /// means they may be offered again.
  Future<void> _clearGames(List<GameNotification> games) async {
    if (games.isEmpty) return;
    try {
      await core.clearGameNotifications([
        for (final g in games)
          GameNotificationRef(chatId: g.chatId, gameId: g.gameId),
      ]);
    } on Object {
      // Left pending; the next catch-up offers them again.
    }
  }

  static int _max(int a, int b) => a > b ? a : b;

  /// The words to show now, from the core's summary.
  Future<RenderedNotifications> render() async {
    final summary = await core.notificationSummary();
    return renderNotifications(summary);
  }

  /// Sets the app-icon badge from the core's unread state (and, on iOS, clears
  /// what older versions saved for the extension). Runs on every change of
  /// unread state and when the app goes to the background
  /// (local-notifications: One unread rule).
  Future<void> refreshSnapshot() {
    final step = _queue.then((_) async {
      try {
        await api.saveSnapshot(await render());
      } on Object {
        // The extension keeps the generic alert.
      }
    });
    _queue = step;
    return step;
  }

  /// The app left the foreground (inactive or paused; once until resumed): until
  /// it comes back, announce messages it
  /// receives, and those that arrived just before it left and are still unread.
  /// The server sends no push for a message the still-connected app receives
  /// (change `notify-after-background`).
  Future<void> watchBackground() async {
    if (_inBackground) return;
    if (_wasConnected) unawaited(_saveConnected(DateTime.now()));
    stopWatching();
    _inBackground = true;
    final since = DateTime.now().subtract(kRecentArrivals);
    for (final (at, chat) in _recent) {
      if (at.isAfter(since)) _arrivedChats.add(chat);
    }
    _recent.clear();
    if (_arrivedChats.isNotEmpty) _schedule();
  }

  /// Back in front (or disposed): nothing more to announce.
  void stopWatching() {
    _watch++;
    _inBackground = false;
    _arrivalTimer?.cancel();
    _arrivalTimer = null;
    _arrivedChats.clear();
  }

  /// A start, resume or reconnect delivers backlog: no cue until the stream has
  /// been quiet for [catchUpQuiet] (app-ui: In-app cue only for live messages).
  void _catchUp() {
    _catchingUp = true;
    _quietAfterCatchUp();
  }

  void _quietAfterCatchUp() {
    _catchUpTimer?.cancel();
    _catchUpTimer = Timer(catchUpQuiet, () => _catchingUp = false);
  }

  /// The badge follows every change of unread state, once per burst.
  void _scheduleBadge() {
    _badgeTimer?.cancel();
    _badgeTimer = Timer(badgeDelay, () => unawaited(refreshSnapshot()));
  }

  void _onEvent(CoreEvent event) {
    _onDeviceEvent(event);
    if (event case CoreEvent_Connection(status: ConnectionStatus.connected)) {
      _catchUp();
      return;
    }
    if (event is CoreEvent_ChatsChanged ||
        event is CoreEvent_MutePrefsChanged ||
        event is CoreEvent_GameChanged ||
        (event is CoreEvent_Message && !event.message.ownUser)) {
      _scheduleBadge();
    }
    // Reading a conversation dismisses its posted notifications, the same way a
    // tap does, and brings the badge up to date (local-notifications: Reading a
    // conversation clears its notifications).
    if (event is CoreEvent_ChatRead) {
      final chat = event.chatId;
      unawaited(api.clearConversation(chat).catchError((Object _) {}));
      unawaited(refreshSnapshot());
      return;
    }
    // A game move arrives as a GameChanged, not a Message, and the terminal
    // move is the only one that wakes an offline device; a connected device in
    // the background learns of the game-over this way instead. Announce it like
    // an arrival so a finished game is not silent (local-notifications: Game
    // over raises a first-person notification).
    if (event is CoreEvent_GameChanged) {
      if (_inBackground) {
        _arrivedChats.add(event.chatId);
        _schedule();
      }
      return;
    }
    if (event is! CoreEvent_Message || event.message.ownUser) return;
    final chat = event.message.chatId;
    final live = !_catchingUp;
    if (_catchingUp) _quietAfterCatchUp();
    if (_inBackground) {
      _arrivedChats.add(chat);
      _schedule();
    } else {
      final now = DateTime.now();
      _recent
        ..removeWhere((r) => now.difference(r.$1) > kRecentArrivals)
        ..add((now, chat));
      final entry = _recent.last;
      if (onCue != null &&
          live &&
          !isChatOpen(chat) &&
          event.message.body is! ChatBody_Deleted &&
          !_fromReferee(event.message)) {
        unawaited(
          _cue(event.message).then((cued) {
            if (cued) _recent.remove(entry);
          }),
        );
      }
    }
  }

  /// Whether [message] is the result of a Vyrds game, which the referee
  /// sends: a cue would name the referee as its sender (service-accounts:
  /// Service accounts are never listed), so it has none.
  static bool _fromReferee(ChatMessage message) => switch (message.body) {
    ChatBody_Game(:final result, :final game) =>
      result && game == GameName.vyrds && !message.ownUser,
    _ => false,
  };

  /// The in-app cue for [message]: true when one was shown, so the background
  /// announcement skips it. Muted and closed chats are not in the summary.
  Future<bool> _cue(ChatMessage message) async {
    try {
      final chat = message.chatId;
      final summary = await core.notificationSummary();
      if (_inBackground || isChatOpen(chat)) return false;
      final line = renderNotifications(summary).lines
          .where((l) => l.chatId == chat && l.key == 'chat-$chat')
          .firstOrNull;
      if (line == null) return false;
      final sender =
          await senderName?.call(message.sender) ?? message.sender.username;
      if (_inBackground || isChatOpen(chat)) return false;
      final now = DateTime.now();
      final last = _lastCueSound;
      final quietEnough = last == null || now.difference(last) >= kCueSoundGap;
      final sound = quietEnough && await sounds() != ThemeSounds.none;
      if (sound) _lastCueSound = now;
      onCue!(
        InAppCue(chatId: chat, sender: sender, text: line.text),
        sound: sound,
      );
      return true;
    } on Object {
      return false;
    }
  }

  /// The core is about to stop: announce what is waiting now, while it still
  /// runs, rather than after the phone may have suspended the app.
  Future<void> _flushArrivals() async {
    if (_arrivalTimer?.isActive != true) return;
    _arrivalTimer?.cancel();
    await _arrived(_watch);
  }

  void _schedule() {
    final watch = _watch;
    _arrivalTimer?.cancel();
    _arrivalTimer = Timer(backgroundDelay, () => unawaited(_arrived(watch)));
  }

  /// Whether the summary may be read: on iOS while the core runs or protected
  /// data is available, as a locked iPhone's database must not be read
  /// (`ios-stop-core-when-locked`); always on Android.
  Future<bool> _readable() async {
    if (api.platform != PushPlatform.apns || core.running) return true;
    final check = storeReadable;
    if (check == null) return false;
    try {
      return await check();
    } on Object {
      return false;
    }
  }

  /// Posts the notifications if a chat a message arrived in may notify (in the
  /// summary: unread, not muted, not closed).
  Future<void> _arrived(int watch) async {
    if (watch != _watch || isForeground()) return;
    if (!await _readable()) return;
    if (watch != _watch) return;
    final chats = Set.of(_arrivedChats);
    _arrivedChats.clear();
    final sound = await sounds();
    final NotificationSummaryView summary;
    try {
      summary = await core.notificationSummary();
    } on Object {
      return;
    }
    if (watch != _watch || isForeground()) return;
    final arrivalToShow =
        summary.conversations.any((c) => chats.contains(c.chatId)) ||
        summary.games.any((g) => chats.contains(g.chatId));
    if (!arrivalToShow) return;
    final rendered = renderNotifications(summary);
    if (rendered.isEmpty) return;
    try {
      await api.showNotifications(rendered, sound: sound);
      await _clearGames(summary.games);
    } on Object {
      // Nothing to post with: the next open shows the unread chats.
    }
    unawaited(refreshSnapshot());
  }

  /// A data wake arrived (Android): catch up within [wakeLimit] (or [limit]),
  /// then post the notifications. The core is started for the wake if it was
  /// stopped, and stopped again after unless the app came to the front. Does
  /// nothing while the app is in front. Wakes run one at a time. The outcome
  /// tells the phone whether to keep its fixed "New message" notification
  /// (change `android-wake-fallback`).
  Future<WakeOutcome> handleWake([Duration? wakeLimit]) {
    final run = _wakes.then((_) => _wake(wakeLimit));
    _wakes = run.then<void>((_) {}, onError: (Object _) {});
    return run;
  }

  /// The phone asks the running wake to stop now: it stops waiting, posts
  /// nothing and stops the core it started (the fixed notification stays).
  void abortWake() {
    _aborted = true;
    _abortWait?.call();
  }

  Future<WakeOutcome> _wake(Duration? wakeLimit) async {
    _aborted = false;
    if (isForeground()) {
      return const WakeOutcome(caughtUp: true, shown: false);
    }
    // A headless wake has no [start]: it still learns here of a device that
    // asks to be back and of quiet devices.
    final own = _arrivals == null ? core.events.listen(_onDeviceEvent) : null;
    try {
      return await _catchUpAndPost(wakeLimit);
    } finally {
      await own?.cancel();
    }
  }

  Future<WakeOutcome> _catchUpAndPost(Duration? wakeLimit) async {
    final wasRunning = core.running;
    if (core.state.value == CoreState.opening) await core.open();
    // A core that cannot open (a locked database, a key store error) has not
    // caught up: the fixed notification stays.
    if (core.state.value == CoreState.failed) return WakeOutcome.failed;
    if (core.user.value == null) {
      return const WakeOutcome(caughtUp: true, shown: false);
    }
    if (_aborted) return WakeOutcome.failed;
    if (!core.running) await core.start();
    try {
      // Not caught up (no connection, or still busy at the limit): the summary
      // would be stale and hide the new message, so the fixed notification
      // stays instead.
      if (!await _caughtUp(wakeLimit ?? limit) || _aborted) {
        return WakeOutcome.failed;
      }
      await _saveConnected(DateTime.now());
      final summary = await core.notificationSummary();
      final rendered = renderNotifications(summary);
      if (rendered.isEmpty) {
        return const WakeOutcome(caughtUp: true, shown: false);
      }
      await api.showNotifications(rendered, sound: await sounds());
      if (summary.adminEvents.isNotEmpty) {
        await core.clearAdminEvents(
          summary.adminEvents.map((e) => e.id).reduce(_max),
        );
      }
      await _clearGames(summary.games);
      return const WakeOutcome(caughtUp: true, shown: true);
    } finally {
      await _notices;
      // Back to what it was: a core the wake started is stopped again, unless
      // the user brought the app to the front meanwhile and is using it.
      if (!wasRunning && !isForeground()) await core.stop();
    }
  }

  /// Waits until the core is connected and its events have been quiet for
  /// [quiet] (true), or [within] has passed (false).
  Future<bool> _caughtUp(Duration within) {
    final done = Completer<bool>();
    Timer? calm;
    StreamSubscription<CoreEvent>? events;
    Timer? timeout;
    late final VoidCallback listener;
    void finish(bool quietly) {
      if (done.isCompleted) return;
      calm?.cancel();
      timeout?.cancel();
      events?.cancel();
      core.connection.removeListener(listener);
      done.complete(quietly);
    }

    listener = () {
      calm?.cancel();
      if (core.connection.value == ConnectionStatus.connected) {
        calm = Timer(quiet, () => finish(true));
      }
    };
    _abortWait = () => finish(false);
    done.future.whenComplete(() => _abortWait = null);
    events = core.events.listen((_) => listener());
    core.connection.addListener(listener);
    timeout = Timer(within, () => finish(false));
    listener();
    return done.future;
  }
}
