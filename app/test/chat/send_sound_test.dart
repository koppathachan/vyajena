// spec: arcade-sounds/sounds-follow-the-arcade-theme
// spec: arcade-sounds/outgoing-message-send-sound
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/send_sound.dart';

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';
import '../support/themes.dart';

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
  AppTheme? theme,
}) async {
  final fake = FakeCoreService(storedUser: alice);
  final sound = FakeSendSound();
  reduceMotion(tester);
  await tester.pumpWidget(
    VyajenaApp(
      core: fake,
      themeStore: MemoryThemeModeStore(ThemeMode.system, theme),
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
  group('sounds follow the theme', () {
    test('each theme brings its own pair, Calm none', () {
      for (final theme in [Themes.lavender, Themes.arcadeMax, Themes.bouncy]) {
        final folder = 'assets/themes/${theme.name}';
        expect(theme.sounds.send, '$folder/send.wav');
        expect(theme.sounds.receive, '$folder/receive.wav');
      }
      expect(Themes.calm.sounds, ThemeSounds.none);
      expect(ThemeSounds.none.send, isNull);
      expect(ThemeSounds.none.receive, isNull);
    });

    test('the controller follows the kept theme', () async {
      final controller = ThemeModeController(
        MemoryThemeModeStore(ThemeMode.system, Themes.calm),
      );
      await controller.restore();
      expect(controller.sounds, ThemeSounds.none);
      await controller.chooseTheme(Themes.arcadeMax);
      expect(controller.sounds, Themes.arcadeMax.sounds);
      controller.dispose();
    });

    test('the headless wake reads the theme from the store', () async {
      expect(
        await notificationSounds(
          MemoryThemeModeStore(ThemeMode.system, Themes.calm),
        ),
        ThemeSounds.none,
      );
      expect(
        await notificationSounds(MemoryThemeModeStore()),
        Themes.lavender.sounds,
      );
    });

    testWidgets('the profile has a theme choice and no sound switch', (
      tester,
    ) async {
      reduceMotion(tester);
      final core = aliceWithEverything();
      await tester.pumpWidget(
        VyajenaApp(core: core, themeStore: MemoryThemeModeStore()),
      );
      await core.open();
      await settle(tester);
      await tap(tester, find.byKey(const Key('tab-profile')));
      expect(
        find.byKey(const Key('arcade-sounds'), skipOffstage: false),
        findsNothing,
      );
      expect(find.text('Arcade sounds', skipOffstage: false), findsNothing);
      await openAppearance(tester);
      expect(find.byKey(const Key('app-theme')), findsOneWidget);
      expect(find.text('Arcade sounds'), findsNothing);
    });

    testWidgets('Bouncy Balls plays on send and names its own sound', (
      tester,
    ) async {
      reduceMotion(tester);
      final sound = FakeSendSound();
      final push = FakePush();
      final core = FakeCoreService(storedUser: alice);
      await tester.pumpWidget(
        VyajenaApp(
          core: core,
          push: push,
          sendSound: sound,
          themeStore: MemoryThemeModeStore(ThemeMode.system, Themes.bouncy),
        ),
      );
      await core.open();
      await settle(tester);
      expect(push.savedSounds.last, Themes.bouncy.sounds);
      await tap(tester, find.byKey(const ValueKey('chat-main')));
      await _sendText(tester, 'hi');
      expect(sound.plays, 1);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets(
      'the notification sound is saved on start and on a theme change',
      (tester) async {
        reduceMotion(tester);
        final core = FakeCoreService(storedUser: alice);
        final push = FakePush();
        final store = MemoryThemeModeStore();
        await tester.pumpWidget(
          VyajenaApp(core: core, themeStore: store, push: push),
        );
        await core.open();
        await settle(tester);
        expect(push.savedSounds, [Themes.lavender.sounds]);
        final context = tester.element(find.byType(MaterialApp));
        await ThemeModeScope.maybeOf(context)!.chooseTheme(Themes.calm);
        await settle(tester);
        expect(push.savedSounds, [Themes.lavender.sounds, ThemeSounds.none]);
      },
    );
  });

  group('send sound wiring', () {
    testWidgets('sending plays the send sound on the Arcade theme', (
      tester,
    ) async {
      final sound = await _openChat(tester);
      await _sendText(tester, 'hello');
      expect(sound.plays, 1);
    });

    testWidgets('the Calm theme sends silently', (tester) async {
      final sound = await _openChat(tester, theme: Themes.calm);
      await _sendText(tester, 'calm');
      expect(sound.plays, 0);
      expect(find.text('calm'), findsOneWidget);
    });
  });
}
