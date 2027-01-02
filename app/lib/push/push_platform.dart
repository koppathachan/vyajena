// The phone's push service behind one small interface (push design D8):
// Firebase Messaging on Android, APNs through UNUserNotificationCenter on
// iOS (no Firebase on iOS), both over the `vyajena/push` method channel.
// Widget tests use a fake (test/push/).
import 'dart:async';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../app/arcade/app_theme.dart';
import '../core/core_service.dart';
import 'device_notice.dart';
import 'game_push.dart';
import 'notification_text.dart';

/// The user tapped a notification (app-ui: A notification opens its
/// conversation).
class NotificationTap {
  const NotificationTap({this.chatId, this.groupId, this.notice});

  /// The conversation the notification was for; null opens the chat list.
  final int? chatId;

  /// A game push's wire group id, as hex (game-push: A game push opens its
  /// game group); the app finds its chat.
  final String? groupId;

  /// The device notice tapped: its own screen opens, no conversation.
  final DeviceNotice? notice;

  @override
  bool operator ==(Object other) =>
      other is NotificationTap &&
      other.chatId == chatId &&
      other.groupId == groupId &&
      other.notice == notice;

  @override
  int get hashCode => Object.hash(chatId, groupId, notice);
}

/// How a data wake ended (Android, change `android-wake-fallback`): whether the
/// core caught up (or had nothing to do) and whether notifications were posted.
/// The phone keeps its fixed "New message" notification unless the wake caught
/// up, and removes it when the wake caught up and posted nothing.
class WakeOutcome {
  const WakeOutcome({required this.caughtUp, required this.shown});

  /// The wake could not finish: the fixed notification stays.
  static const failed = WakeOutcome(caughtUp: false, shown: false);

  final bool caughtUp;
  final bool shown;

  Map<String, bool> toMap() => {'caughtUp': caughtUp, 'shown': shown};

  @override
  bool operator ==(Object other) =>
      other is WakeOutcome &&
      other.caughtUp == caughtUp &&
      other.shown == shown;

  @override
  int get hashCode => Object.hash(caughtUp, shown);

  @override
  String toString() => 'WakeOutcome(caughtUp: $caughtUp, shown: $shown)';
}

/// The app's answer to a data wake: catch up within [limit] (the default when
/// null), post the notifications, and say how it went.
typedef WakeHandler = Future<WakeOutcome> Function(Duration? limit);

/// What the app needs from the phone's push service.
abstract class PushPlatformApi {
  /// FCM on Android, APNs on iOS.
  PushPlatform get platform;

  /// Asks for notification permission the first time (once per install; the
  /// native side remembers), then reports whether notifications are allowed.
  /// False without push support (an Android build without Firebase config).
  Future<bool> ensurePermission();

  /// This device's current token, or null if there is none yet.
  Future<String?> token();

  /// A new token whenever the platform rotates it.
  Stream<String> get tokenChanges;

  /// Forgets this device's token (the device was removed).
  Future<void> deleteToken();

  /// Removes the app's shown notifications.
  Future<void> clearNotifications();

  /// Removes the notification of one conversation (app-ui: A notification
  /// opens its conversation: it is cleared once on screen).
  Future<void> clearConversation(int chatId);

  /// Posts the local notifications built from the core's summary (Android; a
  /// no-op on iOS, where the system shows the server's alert and the
  /// Notification Service Extension rewrites it). The same words on both
  /// platforms (local-notifications: The device builds the notification
  /// locally). [sound] picks the theme's receive sound (arcade-sounds); none
  /// is the channel's/system default.
  Future<void> showNotifications(
    RenderedNotifications notifications, {
    ThemeSounds sound = ThemeSounds.none,
  });

  /// Posts the local notification for [notice], replacing the one shown for it
  /// before. In front of the app it is listed without covering the screen.
  Future<void> showDeviceNotice(DeviceNotice notice, String text);

  /// Removes the notification for [notice]: it was answered in the app.
  Future<void> clearDeviceNotice(DeviceNotice notice);

  /// Saves when this device last had a connection, and nothing else, so the
  /// phone itself can add the reminder to a wake after a week without one
  /// (device-pause: Nudge a quiet device). Null forgets it (logged out).
  Future<void> saveLastConnected(DateTime? at);

  /// Posts one local pet nudge now (change `activity-pet-health`; app-ui: Pet
  /// nudges are opt-in): a few words, no server push.
  Future<void> showPetNudge(String text);

  /// Schedules the one pet nudge for [at], replacing any scheduled before.
  Future<void> schedulePetNudge(DateTime at, String text);

  /// Cancels the scheduled pet nudge, if any.
  Future<void> cancelPetNudge();

  /// Saves what the Notification Service Extension may show when a wake
  /// arrives (iOS: the App Group; ignored on Android), and sets the app-icon
  /// badge. Called with [RenderedNotifications.empty] when nothing is unread.
  Future<void> saveSnapshot(RenderedNotifications notifications);

  /// arcade-sounds: Sounds follow the theme. Saves the sound a
  /// notification shown without the app plays (iOS: the App Group key the
  /// Notification Service Extension reads; Android: the first wake
  /// notification's channel), on start and on every theme change.
  Future<void> saveNotificationSound(ThemeSounds sound);

  /// A notification was tapped while the app runs.
  Stream<NotificationTap> get taps;

  /// The tap that launched the app, if one did (read once).
  Future<NotificationTap?> takeLaunchTap();

  /// The app's answer to a data wake the phone delivered (Android): catch up
  /// and post the notifications. Null while nothing handles it.
  set wakeHandler(WakeHandler? handler);

  /// The phone asks a running wake to stop at once (Android: the app is being
  /// opened, or the wake ran out of time), so its core is stopped cleanly
  /// before another one opens the same database. Null while nothing handles it.
  set wakeAbortHandler(void Function()? handler);

  /// How long a headless wake may take to catch up, as the phone allows it
  /// (Android); null for the default.
  Future<Duration?> wakeLimit();

  /// Tells the phone how the wake ended, so it may stop the work it started
  /// for it and keep or remove its fixed notification (Android).
  Future<void> wakeDone(WakeOutcome outcome);
}

/// The real one, over `vyajena/push`.
class MethodChannelPush implements PushPlatformApi {
  MethodChannelPush({GamePushOpener openGamePush = openGamePushForPhone}) {
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'tokenChanged' && call.arguments is String) {
        _changes.add(call.arguments as String);
      } else if (call.method == 'notificationTapped') {
        final id = call.arguments;
        _taps.add(_tap(id));
      } else if (call.method == 'gamePush') {
        // game-push: the referee's sealed push, opened in Rust with no
        // catch-up; the phone posts what this returns.
        final args = call.arguments;
        if (args is! Map) return {'text': kGameUpdateText};
        final kid = args['k'];
        final sealed = args['g'];
        if (kid is! String || sealed is! String) {
          return {'text': kGameUpdateText};
        }
        return openGamePush(kid, sealed);
      } else if (call.method == 'wake') {
        final ms = call.arguments;
        final handler = _wake;
        if (handler == null) return WakeOutcome.failed.toMap();
        final outcome = await handler(
          ms is int ? Duration(milliseconds: ms) : null,
        );
        return outcome.toMap();
      } else if (call.method == 'abortWake') {
        _abort?.call();
      }
      return null;
    });
  }

  /// A tap the phone reported: a conversation id, or a map with a game
  /// push's `groupId` (and, at launch, a `chatId`).
  static NotificationTap _tap(Object? value) {
    if (value is int) return NotificationTap(chatId: value);
    if (value is Map) {
      final chat = value['chatId'];
      final group = value['groupId'];
      final notice = DeviceNotice.named(value['notice']);
      if (notice != null) return NotificationTap(notice: notice);
      return NotificationTap(
        chatId: chat is int ? chat : null,
        groupId: group is String ? group : null,
      );
    }
    return const NotificationTap();
  }

  WakeHandler? _wake;
  void Function()? _abort;
  final _taps = StreamController<NotificationTap>.broadcast();

  static const _channel = MethodChannel('vyajena/push');
  final _changes = StreamController<String>.broadcast();

  @override
  PushPlatform get platform => defaultTargetPlatform == TargetPlatform.iOS
      ? PushPlatform.apns
      : PushPlatform.fcm;

  @override
  Future<bool> ensurePermission() async =>
      await _channel.invokeMethod<bool>('ensurePermission') ?? false;

  @override
  Future<String?> token() => _channel.invokeMethod<String>('token');

  @override
  Stream<String> get tokenChanges => _changes.stream;

  @override
  Future<void> deleteToken() => _channel.invokeMethod<void>('deleteToken');

  @override
  Future<void> clearNotifications() =>
      _channel.invokeMethod<void>('clearNotifications');

  @override
  Future<void> clearConversation(int chatId) =>
      _channel.invokeMethod<void>('clearConversation', chatId);

  /// What crosses the channel: the words and ids only (and whose sound plays).
  static Map<String, Object?> _encode(
    RenderedNotifications n, {
    ThemeSounds sound = ThemeSounds.none,
  }) => {
    'lines': [
      for (final l in n.lines)
        {'key': l.key, 'text': l.text, 'chatId': l.chatId},
    ],
    'combined': n.combined,
    'badge': n.badge,
    'singleChatId': n.singleChatId,
    'sound': sound.theme,
  };

  @override
  Future<void> showNotifications(
    RenderedNotifications notifications, {
    ThemeSounds sound = ThemeSounds.none,
  }) => _channel.invokeMethod<void>(
    'showNotifications',
    _encode(notifications, sound: sound),
  );

  @override
  Future<void> showDeviceNotice(DeviceNotice notice, String text) =>
      _channel.invokeMethod<void>('showDeviceNotice', {
        'notice': notice.name,
        'text': text,
      });

  @override
  Future<void> clearDeviceNotice(DeviceNotice notice) =>
      _channel.invokeMethod<void>('clearDeviceNotice', notice.name);

  @override
  Future<void> saveLastConnected(DateTime? at) => _channel.invokeMethod<void>(
    'saveLastConnected',
    at?.millisecondsSinceEpoch,
  );

  @override
  Future<void> showPetNudge(String text) =>
      _channel.invokeMethod<void>('showPetNudge', text);

  @override
  Future<void> schedulePetNudge(DateTime at, String text) =>
      _channel.invokeMethod<void>('schedulePetNudge', {
        'atMs': at.millisecondsSinceEpoch,
        'text': text,
      });

  @override
  Future<void> cancelPetNudge() =>
      _channel.invokeMethod<void>('cancelPetNudge');

  @override
  Future<void> saveSnapshot(RenderedNotifications notifications) =>
      _channel.invokeMethod<void>('saveSnapshot', _encode(notifications));

  @override
  Future<void> saveNotificationSound(ThemeSounds sound) =>
      _channel.invokeMethod<void>('saveNotificationSound', sound.theme);

  @override
  Stream<NotificationTap> get taps => _taps.stream;

  @override
  Future<NotificationTap?> takeLaunchTap() async {
    final tap = await _channel.invokeMethod<Map<Object?, Object?>>(
      'takeLaunchTap',
    );
    if (tap == null) return null;
    return _tap(tap);
  }

  @override
  set wakeHandler(WakeHandler? handler) => _wake = handler;

  @override
  set wakeAbortHandler(void Function()? handler) => _abort = handler;

  @override
  Future<Duration?> wakeLimit() async {
    try {
      final ms = await _channel.invokeMethod<int>('wakeLimit');
      return ms == null ? null : Duration(milliseconds: ms);
    } on MissingPluginException {
      return null;
    }
  }

  @override
  Future<void> wakeDone(WakeOutcome outcome) =>
      _channel.invokeMethod<void>('wakeDone', outcome.toMap());
}
