// app-ui: Arcade chain and Arcade motion under Arcade Max (change
// lavender-and-arcade-max).
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/chain.dart';
import 'package:vyajena/app/arcade/fire.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/arcade/steps.dart';
import 'package:vyajena/app/page_bar.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';

import '../chat/message_runs_test.dart' show msg;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/themes.dart';

Iterable<ChainPainter> _chains(WidgetTester tester) => tester
    .widgetList<CustomPaint>(find.byType(CustomPaint))
    .map((p) => p.painter)
    .whereType<ChainPainter>();

Future<void> _page(
  WidgetTester tester,
  AppTheme theme, {
  bool still = false,
  ThemeModeController? controller,
}) => tester.pumpWidget(
  MaterialApp(
    theme: themeFor(theme, Brightness.dark),
    builder: (context, child) {
      final page = MediaQuery(
        data: MediaQuery.of(context).copyWith(disableAnimations: still),
        child: child!,
      );
      return controller == null
          ? page
          : ThemeModeScope(controller: controller, child: page);
    },
    home: Scaffold(appBar: pageBar(title: const Text('Chats'))),
  ),
);

Future<FakeCoreService> _chat(WidgetTester tester, AppTheme theme) async {
  final core = FakeCoreService(storedUser: alice)..messages = [msg(1, 'hello')];
  await tester.pumpWidget(
    VyajenaApp(
      key: UniqueKey(),
      core: core,
      themeStore: MemoryThemeModeStore(ThemeMode.light, theme),
    ),
  );
  await core.open();
  await settle(tester);
  await tap(tester, find.byKey(const ValueKey('chat-main')));
  await settle(tester);
  return core;
}

double _lift(WidgetTester tester, String text) => tester
    .widgetList<FractionalTranslation>(
      find.ancestor(
        of: find.text(text),
        matching: find.byType(FractionalTranslation),
      ),
    )
    .fold(0, (sum, t) => sum + t.translation.dy);

void main() {
  group('Arcade chain', () {
    // spec: app-ui/arcade-chain
    test('it hangs in one sag, and the wind rocks it gently', () {
      for (final blow in [-1.0, 0.0, 1.0]) {
        expect(chainDrop(0, blow), 0);
        expect(chainDrop(1, blow), closeTo(0, 1e-9));
        final drops = [for (var i = 0; i <= 40; i++) chainDrop(i / 40, blow)];
        final lowest = drops.indexOf(drops.reduce(math.max));
        expect(drops[lowest], greaterThan(4));
        expect(lowest, inInclusiveRange(14, 26));
        for (var i = 1; i <= 40; i++) {
          // Down to the one lowest place, then up again.
          expect(
            drops[i],
            i <= lowest
                ? greaterThanOrEqualTo(drops[i - 1])
                : lessThanOrEqualTo(drops[i - 1]),
          );
        }
      }
      // The belly swings to one side and the other.
      expect(chainDrop(0.3, 1), lessThan(chainDrop(0.7, 1)));
      expect(chainDrop(0.3, -1), greaterThan(chainDrop(0.7, -1)));
      var least = 0.0, most = 0.0;
      for (var step = 0; step < 750; step++) {
        final now = windAt(step * 0.08), next = windAt((step + 1) * 0.08);
        least = math.min(least, now);
        most = math.max(most, now);
        expect(now.abs(), lessThanOrEqualTo(1));
        // No jerk: from one step to the next the belly moves under a square.
        expect((chainDrop(0.5, next) - chainDrop(0.5, now)).abs(), lessThan(1));
      }
      expect(least, lessThan(-0.6));
      expect(most, greaterThan(0.6));
    });

    // spec: app-ui/arcade-chain
    testWidgets('only Arcade Max has it, and it moves', (tester) async {
      for (final theme in AppTheme.values) {
        await _page(tester, theme);
        await tester.pump(const Duration(milliseconds: 300));
        final max = theme == Themes.arcadeMax;
        expect(_chains(tester), hasLength(max ? 1 : 0), reason: theme.name);
        expect(wind.moving, max, reason: theme.name);
        if (max) {
          // It hangs from the lower edge of the bar.
          expect(
            tester.getRect(
              find.byWidgetPredicate(
                (w) => w is CustomPaint && w.painter is ChainPainter,
              ),
            ),
            tester.getRect(find.byType(AppBar)),
          );
        }
      }
      await tester.pumpWidget(const SizedBox());
      expect(wind.moving, isFalse);
    });

    // spec: app-ui/arcade-chain
    testWidgets('the title and the user stay clear of it at the largest text', (
      tester,
    ) async {
      tester.platformDispatcher.textScaleFactorTestValue = 3;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      final core = FakeCoreService(storedUser: alice);
      await tester.pumpWidget(
        VyajenaApp(
          core: core,
          themeStore: MemoryThemeModeStore(ThemeMode.dark, Themes.arcadeMax),
        ),
      );
      await core.open();
      await settle(tester);
      final bar = tester.getRect(find.byType(AppBar).first);
      final user = find.descendant(
        of: find.byType(AppBar),
        matching: find.text('alice@chat'),
      );
      expect(
        tester.getRect(user.first).bottom,
        // The empty space under the letters may reach the first square.
        lessThanOrEqualTo(bar.bottom - chainAbove + chainCell),
      );
      await tester.pumpWidget(const SizedBox());
    });

    // spec: app-ui/arcade-chain
    testWidgets('it hangs still under reduce motion', (tester) async {
      await _page(tester, Themes.arcadeMax, still: true);
      expect(_chains(tester).single.moves, isFalse);
      expect(wind.moving, isFalse);
    });
  });

  group('Arcade motion', () {
    // spec: app-ui/arcade-motion
    test('icons go round in whole pixels, a few times a second', () {
      final places = [
        for (var i = 0; i < circleFrames; i++) circleOffset(i, 4),
      ];
      expect(places.toSet(), hasLength(circleFrames));
      for (final p in places) {
        expect(p.dx, p.dx.roundToDouble());
        expect(p.dy, p.dy.roundToDouble());
        expect(p.distance, inInclusiveRange(3, 4.3));
      }
      expect(
        floatDuration.inMilliseconds / circleFrames,
        greaterThanOrEqualTo(250),
      );
    });

    // spec: app-ui/arcade-motion
    testWidgets('a circle under Arcade Max, up and down under Lavender', (
      tester,
    ) async {
      for (final theme in [Themes.arcadeMax, Themes.lavender]) {
        await tester.pumpWidget(
          MaterialApp(
            key: UniqueKey(),
            theme: themeFor(theme, Brightness.dark),
            home: const Center(
              child: ArcadeFloat(
                round: true,
                child: SizedBox(key: Key('icon'), width: 9),
              ),
            ),
          ),
        );
        final seen = <Offset>{};
        for (var i = 0; i < 30; i++) {
          await tester.pump(const Duration(milliseconds: 100));
          seen.add(tester.getTopLeft(find.byKey(const Key('icon'))));
        }
        final max = theme == Themes.arcadeMax;
        expect(
          seen.map((o) => o.dx).toSet().length,
          max ? greaterThan(4) : 1,
          reason: theme.name,
        );
        expect(seen.map((o) => o.dy).toSet().length, greaterThan(2));
      }
      await tester.pumpWidget(const SizedBox());
    });

    // spec: app-ui/arcade-motion
    testWidgets('a message that comes slides in under Arcade Max only', (
      tester,
    ) async {
      for (final theme in AppTheme.values) {
        final core = await _chat(tester, theme);
        core.receive(bob, 'Round two?');
        await tester.pump();
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 100));
        expect(
          _lift(tester, 'Round two?'),
          theme == Themes.arcadeMax ? greaterThan(0) : 0,
          reason: theme.name,
        );
        for (var i = 0; i < 12; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        expect(_lift(tester, 'Round two?'), 0, reason: theme.name);
        await tester.pumpWidget(const SizedBox());
      }
    });
  });

  // spec: app-ui/arcade-chain
  testWidgets('the switch stops chain and fire together', (tester) async {
    final controller = ThemeModeController(
      MemoryThemeModeStore(ThemeMode.light, Themes.arcadeMax),
    );
    addTearDown(controller.dispose);
    await _page(tester, Themes.arcadeMax, controller: controller);
    expect(wind.moving, isTrue);
    await controller.moveBackground(false);
    await tester.pump();
    expect(wind.moving, isFalse);
    expect(fire.moving, isFalse);
  });
}
