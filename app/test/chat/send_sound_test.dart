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
    test('on with the Arcade theme, off with Calm', () {
      expect(soundsFor(AppTheme.arcade), isTrue);
      expect(soundsFor(AppTheme.calm), isFalse);
    });

    test('the controller follows the kept theme', () async {
      final controller = ThemeModeController(
        MemoryThemeModeStore(ThemeMode.system, AppTheme.calm),
      );
      await controller.restore();
      expect(controller.soundsEffective, isFalse);
      await controller.chooseTheme(AppTheme.arcade);
      expect(controller.soundsEffective, isTrue);
      controller.dispose();
    });

    test('the headless wake reads the theme from the store', () async {
      expect(
        await notificationSoundOn(
          MemoryThemeModeStore(ThemeMode.system, AppTheme.calm),
        ),
        isFalse,
      );
      expect(await notificationSoundOn(MemoryThemeModeStore()), isTrue);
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
      await tester.scrollUntilVisible(
        find.byKey(const Key('app-theme')),
        200,
        scrollable: find
            .descendant(
              of: find.byKey(const Key('profile-list')),
              matching: find.byType(Scrollable),
            )
            .first,
      );
      await settle(tester);
      expect(find.byKey(const Key('app-theme')), findsOneWidget);
      expect(
        find.byKey(const Key('arcade-sounds'), skipOffstage: false),
        findsNothing,
      );
      expect(find.text('Arcade sounds', skipOffstage: false), findsNothing);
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
        expect(push.savedSounds, [true]);
        final context = tester.element(find.byType(MaterialApp));
        await ThemeModeScope.maybeOf(context)!.chooseTheme(AppTheme.calm);
        await settle(tester);
        expect(push.savedSounds, [true, false]);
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
      final sound = await _openChat(tester, theme: AppTheme.calm);
      await _sendText(tester, 'calm');
      expect(sound.plays, 0);
      expect(find.text('calm'), findsOneWidget);
    });
  });
}
