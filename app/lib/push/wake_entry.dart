// The Dart entry point of an Android data wake when the app is not running
// (changes `smarter-notifications`, `android-wake-fallback`). The phone starts a
// headless Flutter engine here, in its expedited job or for the few seconds FCM
// allows, and says how long it may take: the core opens, connects and catches up,
// the notifications are built from its summary and posted, and the phone is told
// it may stop (app-ui: Type-aware notification wording; local-notifications:
// The device builds the notification locally). No screen is shown and nothing
// here reads message text.
import 'package:flutter/widgets.dart';

import '../core/rust_core_service.dart';
import '../src/rust/frb_generated.dart';
import 'notification_service.dart';
import 'push_platform.dart';

/// Run by `main.dart`'s `notificationWake`, the entry point the phone starts.
Future<void> notificationWake() async {
  WidgetsFlutterBinding.ensureInitialized();
  final api = MethodChannelPush();
  var outcome = WakeOutcome.failed;
  try {
    await RustLib.init();
    final core = RustCoreService();
    // Not in front: this engine has no screen. `open` starts the core.
    final service = NotificationService(
      core: core,
      api: api,
      isForeground: () => false,
    );
    outcome = await service.handleWake(await api.wakeLimit());
    await core.dispose();
  } on Object {
    // A wake that cannot finish keeps the phone's fixed "New message"
    // notification; the next app open catches up.
  } finally {
    await api.wakeDone(outcome);
  }
}
