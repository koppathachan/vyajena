// app-ui: Theme choice (change arcade-restyle, design D15). A theme is the
// look and its colours together; A Lavender dream is the default.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/arcade/sketch.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';

void main() {
  Future<void> openProfile(WidgetTester tester, ThemeModeStore store) async {
    reduceMotion(tester);
    final core = aliceWithEverything();
    await tester.pumpWidget(VyajenaApp(core: core, themeStore: store));
    await core.open();
    await settle(tester);
    await tap(tester, find.byKey(const Key('tab-profile')));
  }

  MaterialApp app(WidgetTester tester) =>
      tester.widget<MaterialApp>(find.byType(MaterialApp));

  // spec: app-ui/theme-choice
  testWidgets('A Lavender dream by default; picking Calm restyles the app at once and '
      'is kept', (tester) async {
    final store = MemoryThemeModeStore();
    await openProfile(tester, store);
    expect(app(tester).theme, themeFor(AppTheme.lavender, Brightness.light));

    await openAppearance(tester);
    await tester.tap(find.byKey(const Key('app-theme-calm')));
    await settle(tester);
    expect(
      app(tester).theme!.extension<ArcadeTokens>(),
      ArcadeTokens.calmLight,
    );
    expect(
      app(tester).darkTheme!.extension<ArcadeTokens>(),
      ArcadeTokens.calmDark,
    );
    expect(store.theme, AppTheme.calm);
    expect(find.text('If you have ADHD'), findsOneWidget);
    expect(find.text('Calm'), findsNothing);

    await tester.tap(find.byKey(const Key('app-theme-arcadeMax')));
    await settle(tester);
    expect(
      app(tester).theme!.extension<ArcadeTokens>(),
      ArcadeTokens.arcadeMaxLight,
    );
    expect(store.theme, AppTheme.arcadeMax);
  });

  // spec: app-ui/theme-choice
  testWidgets('the first frame is already in the kept theme', (tester) async {
    final store = MemoryThemeModeStore(ThemeMode.dark, AppTheme.bouncy);
    await tester.pumpWidget(
      VyajenaApp(
        core: aliceWithEverything(),
        themeStore: store,
        keptLook: await store.kept(),
      ),
      phase: EnginePhase.build,
    );
    expect(app(tester).theme, themeFor(AppTheme.bouncy, Brightness.light));
    expect(app(tester).themeMode, ThemeMode.dark);
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/theme-choice
  testWidgets('the themes are a list that fits a small phone, with the chosen '
      'one ticked', (tester) async {
    tester.view
      ..physicalSize = const Size(320, 700)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final store = MemoryThemeModeStore();
    await openProfile(tester, store);
    await openAppearance(tester);
    Finder tick(String row) => find.descendant(
      of: find.byKey(Key(row)),
      matching: find.byIcon(Icons.check),
    );
    for (final theme in AppTheme.values) {
      final row = find.byKey(Key('app-theme-${theme.name}'));
      await tester.ensureVisible(row);
      await tester.tap(row);
      await settle(tester);
      expect(store.theme, theme);
      expect(find.text(theme.label), findsOneWidget);
      for (final other in AppTheme.values) {
        expect(
          tick('app-theme-${other.name}'),
          other == theme ? findsOneWidget : findsNothing,
        );
      }
      expect(tester.takeException(), isNull);
    }
    final dark = find.byKey(const Key('theme-mode-dark'));
    await tester.pump(const Duration(seconds: 1));
    await tester.ensureVisible(dark);
    await tester.pump();
    await tester.tap(dark);
    await settle(tester);
    expect(store.mode, ThemeMode.dark);
    expect(tick('theme-mode-dark'), findsOneWidget);
  });

  // spec: app-ui/theme-choice
  // spec: app-ui/appearance-choice
  testWidgets('the Profile tab shows one row naming the theme and mode, and '
      'both are chosen on its screen', (tester) async {
    await openProfile(
      tester,
      MemoryThemeModeStore(ThemeMode.dark, AppTheme.calm),
    );
    expect(find.byKey(const Key('app-theme')), findsNothing);
    expect(find.byKey(const Key('theme-mode')), findsNothing);

    await openAppearance(tester);
    expect(find.byKey(const Key('appearance-screen')), findsOneWidget);
    await tester.tap(find.byKey(const Key('app-theme-arcadeMax')));
    await settle(tester);
    await tester.pageBack();
    await settle(tester);
    expect(
      find.descendant(
        of: find.byKey(const Key('settings-appearance')),
        matching: find.text('Arcade Max · Dark'),
      ),
      findsOneWidget,
    );
  });

  // spec: app-ui/theme-choice
  testWidgets('a kept theme and Dark together give the theme\'s dark palette', (
    tester,
  ) async {
    await openProfile(
      tester,
      MemoryThemeModeStore(ThemeMode.dark, AppTheme.calm),
    );
    expect(app(tester).themeMode, ThemeMode.dark);
    final context = tester.element(find.byKey(const Key('tab-profile')));
    expect(Theme.of(context).extension<ArcadeTokens>(), ArcadeTokens.calmDark);
  });

  // spec: app-ui/theme-choice
  test('Calm is without lines, shadowless, still and plain; Lavender is not', () {
    for (final b in Brightness.values) {
      final calm = themeFor(AppTheme.calm, b);
      final card = calm.cardTheme.shape! as ArcadeBorder;
      expect(card.radius, calmRadius);
      expect(card.shadow, 0);
      expect(
        (calm.inputDecorationTheme.border! as SketchInputBorder).radius,
        calmRadius,
      );
      expect((calm.appBarTheme.shape! as SketchEdgeBorder).color.a, 0);
      expect(calm.dividerColor.a, 0);
      expect(calm.textTheme.titleLarge!.fontFamily, isNot(bodyFont));
      expect(calm.textTheme.titleLarge!.shadows ?? const [], isEmpty);
      final t = AppTheme.calm.tokens(b);
      expect(t.askew, isFalse);
      expect(t.bobs, isFalse);

      final lavender = themeFor(AppTheme.lavender, b);
      final box = lavender.cardTheme.shape! as ArcadeBorder;
      expect(box.rough, sketchCorner);
      expect(box.shadow, cardShadow);
      expect(lavender.textTheme.titleLarge!.fontFamily, handFont);
      expect(AppTheme.lavender.tokens(b).askew, isTrue);
      expect(AppTheme.lavender.tokens(b).bobs, isTrue);
    }
    // A straight outline is the rectangle itself.
    const rect = Rect.fromLTWH(0, 0, 120, 40);
    expect(sketchOutline(rect, 5, corner: 0).getBounds(), rect);
  });

  // spec: app-ui/theme-choice
  testWidgets('under Calm nothing is turned or bobs', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: themeFor(AppTheme.calm, Brightness.light),
        home: const Column(
          children: [
            Askew(seed: 3, child: SizedBox(key: Key('askew'), width: 10)),
            ArcadeFloat(child: SizedBox(key: Key('float'), width: 10)),
          ],
        ),
      ),
    );
    await tester.pump(const Duration(seconds: 1));
    expect(
      find.ancestor(
        of: find.byKey(const Key('askew')),
        matching: find.byType(Transform),
      ),
      findsNothing,
    );
    final float = tester.widget<Transform>(
      find.ancestor(
        of: find.byKey(const Key('float')),
        matching: find.byType(Transform),
      ),
    );
    expect(float.transform.getTranslation().y, 0);
    expect(tester.hasRunningAnimations, isFalse);
  });
}
