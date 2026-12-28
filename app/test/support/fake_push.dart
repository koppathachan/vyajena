// A fake phone push service for widget tests: records what the app asked of it
// and lets a test deliver a token change, a tap or a wake.
import 'dart:async';

import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/device_notice.dart';
import 'package:vyajena/push/notification_text.dart';
import 'package:vyajena/push/push_platform.dart';

class FakePush implements PushPlatformApi {
  FakePush({
    this.allow = true,
    this.current = 'tok-1',
    this.platform = PushPlatform.fcm,
  });

  bool allow;
  String? current;
  int asked = 0;
  final List<String> calls = [];

  /// What the app posted as local notifications, newest last (Android).
  final List<RenderedNotifications> shown = [];

  /// The `sound` flag of each posted notification, newest last.
  final List<ThemeSounds> shownSound = [];

  /// Each notification sound the app saved for the theme (true: arcade),
  /// newest last.
  final List<ThemeSounds> savedSounds = [];

  /// The pet nudges shown now, the one scheduled (time, text) and how often
  /// the schedule was cancelled.
  final List<String> petNudges = [];
  (DateTime, String)? scheduledPetNudge;
  int petNudgeCancels = 0;

  /// The device notices posted, newest last, and those the app removed.
  final List<(DeviceNotice, String)> deviceNotices = [];
  final List<DeviceNotice> clearedDeviceNotices = [];

  /// What the app saved as its last connection, newest last.
  final List<DateTime?> lastConnected = [];

  @override
  Future<void> showDeviceNotice(DeviceNotice notice, String text) async =>
      deviceNotices.add((notice, text));

  @override
  Future<void> clearDeviceNotice(DeviceNotice notice) async =>
      clearedDeviceNotices.add(notice);

  @override
  Future<void> saveLastConnected(DateTime? at) async => lastConnected.add(at);

  @override
  Future<void> showPetNudge(String text) async => petNudges.add(text);

  @override
  Future<void> schedulePetNudge(DateTime at, String text) async =>
      scheduledPetNudge = (at, text);

  @override
  Future<void> cancelPetNudge() async {
    scheduledPetNudge = null;
    petNudgeCancels++;
  }

  /// What the app saved for the iOS extension, newest last.
  final List<RenderedNotifications> snapshots = [];

  /// The conversations whose notification the app cleared.
  final List<int> clearedConversations = [];

  /// The tap that launched the app, if a test sets one.
  NotificationTap? launchTap;
  bool wakeFinished = false;

  /// What the last wake reported to the phone.
  WakeOutcome? lastOutcome;
  WakeHandler? _wake;
  void Function()? _abort;

  /// The phone asks the running wake to stop.
  void abortWake() => _abort?.call();
  final _changes = StreamController<String>.broadcast();
  final _taps = StreamController<NotificationTap>.broadcast();

  void rotate(String token) {
    current = token;
    _changes.add(token);
  }

  /// The user taps a notification while the app runs.
  void tap(int? chatId) => _taps.add(NotificationTap(chatId: chatId));

  /// The user taps the notification for [notice].
  void tapNotice(DeviceNotice notice) =>
      _taps.add(NotificationTap(notice: notice));

  /// The user taps a game push naming the game group [groupId] (hex).
  void tapGame(String groupId) => _taps.add(NotificationTap(groupId: groupId));

  /// The phone delivers a data wake; completes with the app's outcome once it
  /// has handled it.
  Future<WakeOutcome?> wake([Duration? limit]) async =>
      lastOutcome = await _wake?.call(limit);

  @override
  final PushPlatform platform;

  @override
  Future<bool> ensurePermission() async {
    asked++;
    return allow;
  }

  @override
  Future<String?> token() async => current;

  @override
  Stream<String> get tokenChanges => _changes.stream;

  @override
  Future<void> deleteToken() async => calls.add('deleteToken');

  @override
  Future<void> clearNotifications() async => calls.add('clearNotifications');

  @override
  Future<void> clearConversation(int chatId) async =>
      clearedConversations.add(chatId);

  @override
  Future<void> showNotifications(
    RenderedNotifications notifications, {
    ThemeSounds sound = ThemeSounds.none,
  }) async {
    shown.add(notifications);
    shownSound.add(sound);
  }

  @override
  Future<void> saveSnapshot(RenderedNotifications notifications) async =>
      snapshots.add(notifications);

  @override
  Future<void> saveNotificationSound(ThemeSounds sound) async =>
      savedSounds.add(sound);

  @override
  Stream<NotificationTap> get taps => _taps.stream;

  @override
  Future<NotificationTap?> takeLaunchTap() async {
    final tap = launchTap;
    launchTap = null;
    return tap;
  }

  @override
  set wakeHandler(WakeHandler? handler) => _wake = handler;

  @override
  set wakeAbortHandler(void Function()? handler) => _abort = handler;

  @override
  Future<Duration?> wakeLimit() async => null;

  @override
  Future<void> wakeDone(WakeOutcome outcome) async {
    wakeFinished = true;
    lastOutcome = outcome;
  }
}
