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
//   Service Extension rewrites it from the snapshot [refreshSnapshot] keeps in
//   the App Group. The extension decrypts nothing and sees no sender.
//
// Nothing here reads message text or a sender: the summary has none.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/core_service.dart';
import 'notification_text.dart';
import 'push_platform.dart';

/// How long the connection stays quiet before a wake counts as caught up.
const kWakeQuiet = Duration(milliseconds: 1200);

/// The most a wake may take when the phone gives no limit: a catch-up inside
/// the push callback has only a few seconds (Android 7-11, or when no job could
/// be scheduled). The phone's expedited job passes a longer one (change
/// `android-wake-fallback`).
const kWakeLimit = Duration(seconds: 8);

/// Builds and posts the app's local notifications, and opens the conversation
/// a tapped one is for.
class NotificationService {
  NotificationService({
    required this.core,
    required this.api,
    this.onOpen,
    this.isForeground = _lifecycleResumed,
    this.quiet = kWakeQuiet,
    this.limit = kWakeLimit,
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

  /// The most a wake may take.
  final Duration limit;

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

  static bool _lifecycleResumed() =>
      WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed;

  /// Starts following taps and wakes.
  void start() {
    api.wakeHandler = handleWake;
    api.wakeAbortHandler = abortWake;
    _taps = api.taps.listen(_tapped);
    // The saved words (and the badge) are brought up to date as the app goes
    // to the background, which is also when a changed detail level matters.
    _lifecycle = AppLifecycleListener(
      onPause: () => unawaited(_seen().then((_) => refreshSnapshot())),
      onResume: () => unawaited(_seen()),
    );
    unawaited(_launchTap());
  }

  Future<void> dispose() async {
    api.wakeHandler = null;
    api.wakeAbortHandler = null;
    _lifecycle?.dispose();
    await _taps?.cancel();
  }

  /// Done when every queued step has run (tests).
  @visibleForTesting
  Future<void> get idle => _queue;

  Future<void> _launchTap() async {
    try {
      final tap = await api.takeLaunchTap();
      if (tap != null) _tapped(tap);
    } on Object {
      // No launch tap to read: the app opened normally.
    }
  }

  void _tapped(NotificationTap tap) {
    final chat = tap.chatId;
    if (chat != null) {
      unawaited(api.clearConversation(chat).catchError((Object _) {}));
    }
    onOpen?.call(tap);
  }

  /// The user has been in the app, so its admin-events need no notification.
  Future<void> _seen() async {
    try {
      final events = (await core.notificationSummary()).adminEvents;
      if (events.isNotEmpty) {
        await core.clearAdminEvents(events.map((e) => e.id).reduce(_max));
      }
    } on Object {
      // Not open yet: nothing pending to clear.
    }
  }

  static int _max(int a, int b) => a > b ? a : b;

  /// The words to show now, from the core's summary.
  Future<RenderedNotifications> render() async {
    final summary = await core.notificationSummary();
    return renderNotifications(summary);
  }

  /// Saves what the iOS Notification Service Extension may show, and sets the
  /// app-icon badge. Call it when the app goes to the background, so the saved
  /// words match the core's unread state.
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
      final summary = await core.notificationSummary();
      final rendered = renderNotifications(summary);
      if (rendered.isEmpty) {
        return const WakeOutcome(caughtUp: true, shown: false);
      }
      await api.showNotifications(rendered);
      if (summary.adminEvents.isNotEmpty) {
        await core.clearAdminEvents(
          summary.adminEvents.map((e) => e.id).reduce(_max),
        );
      }
      return const WakeOutcome(caughtUp: true, shown: true);
    } finally {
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
