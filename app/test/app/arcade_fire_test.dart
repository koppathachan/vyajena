// app-ui: Arcade fire, Arcade power ball and One box for texts in a row
// (change lavender-and-arcade-max).
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/fire.dart';
import 'package:vyajena/app/arcade/power_ball.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/message_tile.dart';

import '../chat/message_runs_test.dart' show msg;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'look_test.dart' show contrast;

Future<void> _openChat(
  WidgetTester tester,
  FakeCoreService core,
  AppTheme theme,
) async {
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
}

Iterable<FirePainter> _fires(WidgetTester tester) => tester
    .widgetList<CustomPaint>(find.byType(CustomPaint))
    .map((p) => p.painter)
    .whereType<FirePainter>();

Finder _balls() => find.byWidgetPredicate(
  (w) => w is CustomPaint && w.painter is PowerBallPainter,
);

double _opacity(WidgetTester tester, String text) => tester
    .widgetList<Opacity>(
      find.ancestor(of: find.text(text), matching: find.byType(Opacity)),
    )
    .fold(1, (all, o) => all * o.opacity);

/// Writes [text] in the open chat and sends it.
Future<void> _send(WidgetTester tester, String text) async {
  await tester.enterText(find.byKey(const Key('composer')), text);
  await tester.pump();
  await tester.tap(find.byKey(const Key('composer-send')));
  await tester.pump();
  await tester.pump();
}

Finder _card(String text) =>
    find.ancestor(of: find.text(text), matching: find.byType(Card));

void main() {
  const max = ArcadeTokens.arcadeMax;

  group('Arcade fire', () {
    // spec: app-ui/arcade-fire
    test('it burns from the bottom edge and never fills the page', () {
      final fire = Fire(random: math.Random(1))..fit(390);
      expect(fire.columns, 130);
      for (var x = 0; x < fire.columns; x++) {
        expect(fire.colorAt(x, fireRows - 1), fireColors.length - 1);
        expect(fire.colorAt(x, 0), isNull);
      }
    });

    // spec: app-ui/arcade-fire
    test('it never flashes: no patch of it swings in brightness', () {
      final fire = Fire(random: math.Random(2))..fit(390);
      final light = [
        max.bg.computeLuminance(),
        for (final c in fireColors)
          Color.alphaBlend(
            c.withValues(alpha: chatFire),
            max.bg,
          ).computeLuminance(),
      ];
      const side = 14;
      List<double> patches() => [
        for (var y = 0; y + side <= fireRows; y += side)
          for (var x = 0; x + side <= fire.columns; x += side)
            [
                  for (var r = y; r < y + side; r++)
                    for (var c = x; c < x + side; c++)
                      light[(fire.colorAt(c, r) ?? -1) + 1],
                ].reduce((a, b) => a + b) /
                (side * side),
      ];
      var before = patches();
      var largest = 0.0;
      for (var step = 0; step < 300; step++) {
        fire.advance();
        final now = patches();
        for (final (i, l) in now.indexed) {
          largest = math.max(largest, (l - before[i]).abs());
        }
        before = now;
      }
      // WCAG counts a swing of a tenth of full brightness as a flash.
      expect(largest, lessThan(0.1));
    });

    // spec: app-ui/arcade-fire
    test('text on a page is readable over the faint fire', () {
      for (final color in fireColors) {
        final lit = Color.alphaBlend(color.withValues(alpha: pageFire), max.bg);
        for (final ink in [
          max.text,
          max.muted,
          max.heading,
          max.error,
          max.mention,
          ...max.people!,
        ]) {
          expect(contrast(ink, lit), greaterThanOrEqualTo(4.5));
        }
      }
    });

    // spec: app-ui/arcade-fire
    testWidgets('it burns in a chat, rests in the background and is out when '
        'the chat is closed', (tester) async {
      final core = FakeCoreService(storedUser: alice)
        ..messages = [msg(1, 'hello')];
      await _openChat(tester, core, AppTheme.arcadeMax);
      expect(_fires(tester).map((p) => p.strength), contains(chatFire));
      expect(_fires(tester).any((p) => p.moves), isTrue);
      expect(fire.moving, isTrue);

      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      expect(fire.moving, isFalse);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      expect(fire.moving, isTrue);

      await tester.pumpWidget(const SizedBox());
      expect(fire.moving, isFalse);
    });

    // spec: app-ui/arcade-fire
    testWidgets('it stands still under reduce motion', (tester) async {
      reduceMotion(tester);
      final core = FakeCoreService(storedUser: alice)
        ..messages = [msg(1, 'hello')];
      await _openChat(tester, core, AppTheme.arcadeMax);
      expect(_fires(tester), isNotEmpty);
      expect(_fires(tester).any((p) => p.moves), isFalse);
      expect(fire.moving, isFalse);
    });

    // spec: app-ui/arcade-fire
    testWidgets('no other theme has it', (tester) async {
      reduceMotion(tester);
      for (final theme in AppTheme.values) {
        if (theme == AppTheme.arcadeMax) continue;
        final core = FakeCoreService(storedUser: alice)
          ..messages = [msg(1, 'hello')];
        await _openChat(tester, core, theme);
        expect(_fires(tester), isEmpty, reason: theme.name);
        expect(find.byType(FirePlate), findsNothing);
      }
    });

    // spec: app-ui/arcade-fire
    testWidgets('Appearance turns it off, only under Arcade Max, and it stays '
        'off', (tester) async {
      final core = FakeCoreService(storedUser: alice);
      final store = MemoryThemeModeStore(ThemeMode.light, AppTheme.arcadeMax);
      await tester.pumpWidget(VyajenaApp(core: core, themeStore: store));
      await core.open();
      await settle(tester);
      await tap(tester, find.byKey(const Key('tab-profile')));
      await openAppearance(tester);
      expect(fire.moving, isTrue);
      await tester.scrollUntilVisible(
        find.byKey(const Key('moving-background')),
        100,
        scrollable: find.byType(Scrollable).last,
      );
      await tester.tap(find.byKey(const Key('moving-background')));
      await settle(tester);
      expect(store.movingBackground, isFalse);
      expect(_fires(tester), isNotEmpty);
      expect(fire.moving, isFalse);
      await tester.pumpWidget(const SizedBox());
    });

    // spec: app-ui/arcade-fire
    test('the choice is kept on the phone, on at first', () async {
      SharedPreferences.setMockInitialValues({});
      const store = DeviceThemeModeStore();
      expect((await store.kept()).movingBackground, isTrue);
      await store.saveMovingBackground(false);
      expect((await store.kept()).movingBackground, isFalse);
    });
  });

  group('Arcade power ball', () {
    // spec: app-ui/arcade-power-ball
    testWidgets('a sent message shows when the ball lands, then the ball is '
        'gone', (tester) async {
      final core = FakeCoreService(storedUser: alice)
        ..messages = [msg(1, 'hello')];
      await _openChat(tester, core, AppTheme.arcadeMax);
      await _send(tester, 'Ready?');
      await tester.pump(const Duration(milliseconds: 20));
      expect(_balls(), findsOneWidget);
      expect(_opacity(tester, 'Ready?'), 0);
      await tester.pump(const Duration(milliseconds: 500));
      final ball =
          tester.widget<CustomPaint>(_balls()).painter! as PowerBallPainter;
      expect(ball.to, tester.getCenter(_card('Ready?').first));
      expect(_opacity(tester, 'Ready?'), 0);
      await tester.pump(const Duration(milliseconds: 200));
      expect(_opacity(tester, 'Ready?'), 1);
      await tester.pump(const Duration(milliseconds: 300));
      await tester.pump();
      expect(_balls(), findsNothing);
      await tester.pumpWidget(const SizedBox());
    });

    // spec: app-ui/arcade-power-ball
    testWidgets('a received message, another theme and reduce motion have '
        'none', (tester) async {
      Future<void> none(AppTheme theme, {required bool own}) async {
        final core = FakeCoreService(storedUser: alice)
          ..messages = [msg(1, 'hello')];
        await _openChat(tester, core, theme);
        if (own) {
          await _send(tester, 'Ready?');
        } else {
          core.receive(bob, 'Ready?');
        }
        for (var i = 0; i < 4; i++) {
          await tester.pump(const Duration(milliseconds: 10));
          expect(_balls(), findsNothing);
          expect(find.text('Ready?'), findsOneWidget);
          // One that comes slides in instead (app-ui: Arcade motion).
          if (own) expect(_opacity(tester, 'Ready?'), 1);
        }
        await tester.pumpWidget(const SizedBox());
      }

      await none(AppTheme.arcadeMax, own: false);
      await none(AppTheme.calm, own: true);
      await none(AppTheme.lavender, own: true);
      reduceMotion(tester);
      await none(AppTheme.arcadeMax, own: true);
    });

    // spec: app-ui/arcade-power-ball
    testWidgets('leaving the chat mid-shot takes the ball away', (
      tester,
    ) async {
      final core = FakeCoreService(storedUser: alice)
        ..messages = [msg(1, 'hello')];
      await _openChat(tester, core, AppTheme.arcadeMax);
      await _send(tester, 'Ready?');
      await tester.pump(const Duration(milliseconds: 50));
      expect(_balls(), findsOneWidget);
      await tester.pageBack();
      await settle(tester);
      await settle(tester);
      expect(_balls(), findsNothing);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
    });
  });

  // spec: app-ui/arcade-look
  testWidgets('own messages have the orange line too', (tester) async {
    reduceMotion(tester);
    final core = FakeCoreService(storedUser: alice)
      ..messages = [msg(1, 'mine', own: true)];
    await _openChat(tester, core, AppTheme.arcadeMax);
    final card = tester.widget<Card>(_card('mine').first);
    final line = card.shape! as ArcadeBorder;
    expect(line.color, max.border);
    expect(line.width, 2);
    expect(contrast(line.color, card.color!), greaterThanOrEqualTo(2.5));
  });

  group('One box for texts in a row', () {
    FakeCoreService three() => FakeCoreService(storedUser: alice)
      ..messages = [
        msg(1, 'one', at: 1000),
        msg(2, 'a longer second text', at: 2000),
        msg(3, 'three', at: 3000),
        msg(4, 'mine', own: true, at: 4000),
      ];

    // spec: app-ui/one-box-for-texts-in-a-row
    testWidgets('three texts share one hand-drawn box, the next sender has '
        'another', (tester) async {
      reduceMotion(tester);
      await _openChat(tester, three(), AppTheme.lavender);
      final box = find.byKey(const ValueKey('joined-1'));
      for (final text in ['one', 'a longer second text', 'three']) {
        expect(find.descendant(of: box, matching: find.text(text)), findsOne);
        expect(_card(text), findsOneWidget);
        expect(tester.getTopLeft(find.text(text)).dx,
            tester.getTopLeft(find.text('one')).dx);
      }
      expect(find.descendant(of: box, matching: find.text('mine')), findsNothing);
      final line = tester.widget<Card>(box).shape! as ArcadeBorder;
      expect(line.rough, greaterThan(0));
      expect(find.byKey(const ValueKey('time-3')), findsOneWidget);
      expect(find.byKey(const ValueKey('time-1')), findsNothing);
    });

    // spec: app-ui/one-box-for-texts-in-a-row
    testWidgets('a long pause and a mention of me start a box of their own', (
      tester,
    ) async {
      reduceMotion(tester);
      final core = FakeCoreService(storedUser: alice)
        ..messages = [
          msg(1, 'one', at: 1000),
          msg(2, 'two', at: 1000 + runGapMs + 1),
          msg(3, 'hey you', at: 1000 + runGapMs + 2, mentionsMe: true),
          msg(4, 'four', at: 1000 + runGapMs + 3),
        ];
      await _openChat(tester, core, AppTheme.lavender);
      expect(find.byType(JoinedTexts), findsNothing);
      final line =
          tester.widget<Card>(_card('hey you').first).shape! as ArcadeBorder;
      expect(line.color, ArcadeTokens.lavenderLight.mention);
    });

    // spec: app-ui/one-box-for-texts-in-a-row
    testWidgets('each text is still held and swiped on its own', (
      tester,
    ) async {
      reduceMotion(tester);
      await _openChat(tester, three(), AppTheme.lavender);
      // Too short a swipe does nothing, as on any message.
      await tester.timedDrag(
        find.text('one'),
        const Offset(50, 0),
        const Duration(seconds: 1),
      );
      await settle(tester);
      expect(find.byKey(const Key('reply-bar')), findsNothing);
      await tester.timedDrag(
        find.text('a longer second text'),
        const Offset(150, 0),
        const Duration(seconds: 1),
      );
      await settle(tester);
      expect(find.byKey(const Key('reply-bar')), findsOneWidget);
      await tester.longPress(find.text('three'));
      await settle(tester);
      expect(find.text('Reply'), findsWidgets);
    });

    // spec: app-ui/one-box-for-texts-in-a-row
    testWidgets('the other themes keep a box for each text', (tester) async {
      reduceMotion(tester);
      for (final theme in AppTheme.values) {
        if (theme == AppTheme.lavender) continue;
        await _openChat(tester, three(), theme);
        expect(find.byType(JoinedTexts), findsNothing, reason: theme.name);
        expect(_card('one').evaluate().single,
            isNot(_card('three').evaluate().single));
      }
    });
  });
}
