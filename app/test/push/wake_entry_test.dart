// android-wake-fallback: the headless wake's entry point must be in the main
// library, or a release (AOT) build leaves it out and every wake with the app
// closed fails silently ("library 'package:vyajena/push/wake_entry.dart' not
// found"). A source check: no device is needed to catch the regression.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

void main() {
  // spec: app-ui/android-catches-up-outside-the-push-callback
  test('the headless wake entry point is a vm:entry-point in main.dart and '
      'the phone starts it by name from the main library', () {
    final main = File('lib/main.dart').readAsStringSync();
    expect(
      main,
      matches(
        RegExp(
          r"@pragma\('vm:entry-point'\)\s*Future<void> notificationWake\(\)",
        ),
      ),
    );
    final runner = File(
      'android/app/src/main/kotlin/com/purplechaamba/vyajena/WakeRunner.kt',
    ).readAsStringSync();
    expect(
      runner,
      contains(
        'DartEntrypoint(loader.findAppBundlePath(), "notificationWake")',
      ),
    );
    expect(runner, isNot(contains('package:vyajena/push/wake_entry.dart')));
  });
}
