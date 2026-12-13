// spec: arcade-sounds/sound-toggle-gated-on-the-arcade-theme
// spec: arcade-sounds/outgoing-message-send-sound
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/send_sound.dart';

import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

/// A send sound that counts plays instead of touching the audio stack.
class FakeSendSound implements SendSound {
  int plays = 0;
  bool disposed = false;

  @override
  void playSend() => plays++;

  @override
  Future<void> dispose() async => disposed = true;
}

/// Pumps the app with an injected theme store + fake send sound, opens the core
/// and lands in the group chat where the composer lives.
Future<FakeSendSound> _openChat(
  WidgetTester tester, {
  AppTheme theme = AppTheme.arcade,
  bool soundsOn = true,
}) async {
  final fake = FakeCoreService(storedUser: alice);
  final sound = FakeSendSound();
  reduceMotion(tester);
  await tester.pumpWidget(
    VyajenaApp(
      core: fake,
      themeStore: MemoryThemeModeStore(ThemeMode.system, theme, soundsOn),
      sendSound: sound,
    ),
  );
  await fake.open();
  await settle(tester);
  final group = find.byKey(const ValueKey('chat-main'));
  if (group.evaluate().isNotEmpty) await tap(tester, group);
  return sound;
}

Future<void> _sendText(WidgetTester tester, String text) async {
  await tester.enterText(find.byKey(const Key('composer')), text);
  await tap(tester, find.byTooltip('Send'));
}

void main() {
  group('sounds effectively-on gate', () {
    test('on only with the toggle on and the Arcade theme', () {
      expect(soundsEffectivelyOn(on: true, theme: AppTheme.arcade), isTrue);
      expect(soundsEffectivelyOn(on: false, theme: AppTheme.arcade), isFalse);
      expect(soundsEffectivelyOn(on: true, theme: AppTheme.calm), isFalse);
      expect(soundsEffectivelyOn(on: false, theme: AppTheme.calm), isFalse);
    });

    test('defaults on with Arcade and persists the choice', () async {
      final store = MemoryThemeModeStore();
      final controller = ThemeModeController(store);
      await controller.restore();
      expect(controller.soundsOn.value, isTrue);
      expect(controller.soundsEffective, isTrue);

      await controller.chooseSounds(false);
      expect(store.sounds, isFalse);
      expect(controller.soundsEffective, isFalse);
      controller.dispose();
    });

    test('Calm theme is silent even with the toggle on', () async {
      final controller = ThemeModeController(
        MemoryThemeModeStore(ThemeMode.system, AppTheme.calm, true),
      );
      await controller.restore();
      expect(controller.soundsOn.value, isTrue);
      expect(controller.soundsEffective, isFalse);
      controller.dispose();
    });
  });

  group('send sound wiring', () {
    testWidgets('sending plays the send sound on the Arcade theme', (
      tester,
    ) async {
      final sound = await _openChat(tester);
      await _sendText(tester, 'hello');
      expect(sound.plays, 1);
    });

    testWidgets('the send still completes when sounds are off', (tester) async {
      final sound = await _openChat(tester, soundsOn: false);
      await _sendText(tester, 'quiet');
      expect(sound.plays, 0);
      expect(find.text('quiet'), findsOneWidget);
    });

    testWidgets('the Calm theme sends silently', (tester) async {
      final sound = await _openChat(tester, theme: AppTheme.calm);
      await _sendText(tester, 'calm');
      expect(sound.plays, 0);
      expect(find.text('calm'), findsOneWidget);
    });
  });

  // spec: arcade-sounds/incoming-message-notification-sound
  group('notification sound flag', () {
    test('the gate result rides the posted notification and snapshot', () async {
      final push = FakePush();
      final on = NotificationService(
        core: FakeCoreService(),
        api: push,
        soundEnabled: () async => true,
      );
      await on.refreshSnapshot();
      expect(push.snapshotSound, [true]);

      final off = NotificationService(
        core: FakeCoreService(),
        api: push,
        soundEnabled: () async => false,
      );
      await off.refreshSnapshot();
      expect(push.snapshotSound, [true, false]);
    });
  });
}
