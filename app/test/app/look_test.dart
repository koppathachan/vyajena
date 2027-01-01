// app-ui: Arcade look and Arcade motion (change arcade-restyle).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/steps.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';

import '../support/fake_core_service.dart';

/// WCAG contrast ratio of two opaque colours.
double contrast(Color a, Color b) {
  final la = a.computeLuminance();
  final lb = b.computeLuminance();
  final hi = la > lb ? la : lb;
  final lo = la > lb ? lb : la;
  return (hi + 0.05) / (lo + 0.05);
}

ThemeData _max(Brightness b) => themeFor(AppTheme.arcadeMax, b);

void main() {
  // spec: app-ui/a-lavender-dream-look
  test('light and dark come from the one token set', () {
    expect(darkTheme.colorScheme.brightness, Brightness.dark);
    expect(lightTheme.colorScheme.brightness, Brightness.light);
    expect(lightTheme.scaffoldBackgroundColor, const Color(0xFFEFE8FB));
    expect(darkTheme.scaffoldBackgroundColor, const Color(0xFF1E1733));
    expect(lightTheme.colorScheme.primary, const Color(0xFF6344AE));
    expect(darkTheme.colorScheme.primary, const Color(0xFFC9B5FA));
  });

  // spec: app-ui/arcade-look
  test('Arcade Max: near-black and yellow, near-white and red, blue lines', () {
    final dark = _max(Brightness.dark);
    expect(dark.scaffoldBackgroundColor, const Color(0xFF050507));
    expect(dark.colorScheme.outline, const Color(0xFF3F74FF));
    expect(dark.colorScheme.primary, const Color(0xFFFFE100));
    expect(dark.textTheme.titleLarge!.color, const Color(0xFFFFE100));
    final light = _max(Brightness.light);
    expect(light.scaffoldBackgroundColor, const Color(0xFFEEF1F8));
    expect(light.colorScheme.outline, const Color(0xFF1C3FE0));
    expect(light.colorScheme.primary, const Color(0xFFC40018));
    expect(light.textTheme.titleLarge!.color, const Color(0xFFC40018));
  });

  // spec: app-ui/a-lavender-dream-look
  test('square corners, thin lines and hard shadows in lavender', () {
    for (final theme in [lightTheme, darkTheme]) {
      final card = theme.cardTheme.shape! as ArcadeBorder;
      expect(card.width, arcadeBorderWidth);
      expect(card.shadow, cardShadow);
      expect(card.shadowColor, theme.extension<ArcadeTokens>()!.shadow);
      expect(card.shadowColor, isNot(Colors.black));
      final button =
          theme.filledButtonTheme.style!.shape!.resolve({})! as ArcadeBorder;
      expect(button.shadow, buttonShadow);
      expect(theme.inputDecorationTheme.border, isA<SketchInputBorder>());
      expect(bubbleShadow, 2);
    }
  });

  // spec: app-ui/arcade-look
  test('Arcade Max: every box is square, ruled at 2px and without shadow', () {
    for (final b in Brightness.values) {
      final theme = _max(b);
      for (final shape in [
        theme.cardTheme.shape!,
        theme.filledButtonTheme.style!.shape!.resolve({})!,
        theme.dialogTheme.shape!,
        theme.bottomSheetTheme.shape!,
        theme.popupMenuTheme.shape!,
        theme.snackBarTheme.shape!,
        theme.chipTheme.shape!,
      ]) {
        final box = shape as ArcadeBorder;
        expect(box.width, 2);
        expect(box.shadow, 0);
        expect(box.rough, 0);
        expect(box.radius, isNull);
      }
      expect(theme.dialogTheme.titleTextStyle!.fontFamily, pixelFont);
      expect(theme.dialogTheme.contentTextStyle!.fontFamily, bodyFont);
      expect(
        theme.popupMenuTheme.labelTextStyle!.resolve({})!.fontFamily,
        bodyFont,
      );
    }
  });

  // spec: app-ui/arcade-look
  test('Arcade Max: titles are pixel, the body never is', () {
    for (final b in Brightness.values) {
      final text = _max(b).textTheme;
      for (final title in [text.titleLarge!, text.headlineSmall!]) {
        expect(title.fontFamily, pixelFont);
        // Light draws it twice, 0.6px apart, to read as thick as in dark.
        expect(
          [for (final s in title.shadows ?? const <Shadow>[]) s.offset],
          b == Brightness.light ? [const Offset(0.6, 0)] : isEmpty,
        );
      }
      for (final body in [text.bodyLarge!, text.bodyMedium!, text.bodySmall!]) {
        expect(body.fontFamily, bodyFont);
      }
    }
  });

  // spec: app-ui/a-lavender-dream-look
  test('titles are handwritten and nothing is in the pixel font', () {
    for (final theme in [lightTheme, darkTheme]) {
      final text = theme.textTheme;
      for (final title in [text.titleLarge!, text.headlineSmall!]) {
        expect(title.fontFamily, handFont);
        expect(title.shadows ?? const <Shadow>[], isEmpty);
      }
      expect(theme.dialogTheme.titleTextStyle!.fontFamily, handFont);
      for (final style in [
        text.titleMedium!,
        text.labelLarge!,
        text.labelMedium!,
        text.labelSmall!,
        text.bodyLarge!,
        text.bodyMedium!,
        text.bodySmall!,
        theme.filledButtonTheme.style!.textStyle!.resolve({})!,
        theme.navigationBarTheme.labelTextStyle!.resolve({})!,
      ]) {
        expect(style.fontFamily, isNot(anyOf(pixelFont, bodyFont)));
      }
    }
  });

  // spec: app-ui/arcade-look
  // spec: app-ui/theme-choice
  test('text and controls meet WCAG AA contrast on their fills', () {
    // Every theme's palettes (app-ui: Theme choice).
    for (final t in [
      ArcadeTokens.lavenderLight,
      ArcadeTokens.lavenderDark,
      ArcadeTokens.arcadeMaxLight,
      ArcadeTokens.arcadeMaxDark,
      ArcadeTokens.calmLight,
      ArcadeTokens.calmDark,
    ]) {
      final pairs = <String, double>{
        'text on bg': contrast(t.text, t.bg),
        'text on card': contrast(t.text, t.card),
        'heading on bg': contrast(t.heading, t.bg),
        'heading on card': contrast(t.heading, t.card),
        'button text': contrast(t.onButton, t.button),
        'mine bubble': contrast(t.onBubbleMine, t.bubbleMine),
        'theirs bubble': contrast(t.onBubbleTheirs, t.bubbleTheirs),
        'muted on bg': contrast(t.muted, t.bg),
        'muted on card': contrast(t.muted, t.card),
        'error on bg': contrast(t.error, t.bg),
        'error on card': contrast(t.error, t.card),
        'on error': contrast(t.onError, t.error),
        'mention border on bg': contrast(t.mention, t.bg),
        'mention border on card': contrast(t.mention, t.card),
        'focus on bg': contrast(t.focus, t.bg),
        'border on bg': contrast(t.border, t.bg),
        'disabled text': contrast(t.bg, t.disabled),
      };
      pairs.forEach((name, ratio) {
        expect(
          ratio,
          greaterThanOrEqualTo(4.5),
          reason: '$name ${t.brightness}',
        );
      });
    }
  });

  // spec: app-ui/a-lavender-dream-look
  testWidgets('Dark mode: the app uses the dark tokens', (tester) async {
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    final core = FakeCoreService();
    await tester.pumpWidget(VyajenaApp(core: core));
    await core.open();
    await tester.pump();

    final app = tester.widget<MaterialApp>(find.byType(MaterialApp));
    expect(app.themeMode, ThemeMode.system);
    final context = tester.element(find.byType(HomeScreen));
    expect(Theme.of(context).colorScheme, darkTheme.colorScheme);
    expect(context.arcade, ArcadeTokens.lavenderDark);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle();
    final light = tester.element(find.byType(HomeScreen));
    expect(Theme.of(light).colorScheme, lightTheme.colorScheme);
    expect(light.arcade, ArcadeTokens.lavenderLight);
  });

  // spec: app-ui/arcade-motion
  test('motion is stepped and the text scale is capped', () {
    expect(const Steps(4).transform(0.30), 0.25);
    expect(const Steps(4).transform(0.99), 0.75);
    expect(const Steps(4).transform(1), 1);
    expect(const Steps(10), hoverCurve);
    expect(hoverDuration, const Duration(milliseconds: 200));
    expect(entranceDuration, const Duration(milliseconds: 800));
    expect(entranceStagger, const Duration(milliseconds: 60));
    expect(floatDuration, const Duration(seconds: 3));
    expect(const Steps(10), entranceCurve);
    expect(maxTextScale, 1.3);
  });

  // spec: app-ui/arcade-motion
  testWidgets('the text scale is capped at 1.3', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 3;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    final core = FakeCoreService();
    await tester.pumpWidget(VyajenaApp(core: core));
    await core.open();
    await tester.pump();
    final context = tester.element(find.byType(HomeScreen));
    expect(MediaQuery.textScalerOf(context).scale(10), closeTo(13, 0.01));
  });

  // spec: app-ui/arcade-look
  test('only the pixel font is bundled and one dependency is added', () {
    final pubspec = File('pubspec.yaml').readAsStringSync();
    final dependencies = RegExp(
      r'^dependencies:\n((?:[ #].*\n|\n)*)',
      multiLine: true,
    ).firstMatch(pubspec)!.group(1)!;
    final names = RegExp(
      r'^  ([a-z_]+):',
      multiLine: true,
    ).allMatches(dependencies).map((m) => m.group(1)).toSet();
    // The bridge and what its generated code needs, the network state
    // (qa-fixes D6), the gallery picker (media-blobs) and the URL launcher (links); nothing for the
    // look.
    // (qa-fixes D6), the gallery picker (media-blobs) and the microphone and
    // speaker (audio-messages); nothing for the look. vyrds_ui is the Vyrds
    // game widget (vyrds-games); it brings its own board and no font.
    expect(names, {
      'flutter',
      'bridge',
      'flutter_rust_bridge',
      'vyrds_ui',
      'freezed_annotation',
      'connectivity_plus',
      'image_picker',
      'url_launcher',
      'record',
      'just_audio',
      'video_player',
      'shared_preferences',
      'package_info_plus',
      'audio_session',
    });
    final flutterSection = pubspec.substring(
      pubspec.lastIndexOf(RegExp(r'^flutter:', multiLine: true)),
    );
    final active = flutterSection
        .split('\n')
        .where((line) => !line.trimLeft().startsWith('#'))
        .join('\n');
    expect(active, contains('family: PressStart2P'));
    expect(
      RegExp(r'family:').allMatches(active).length,
      4,
      reason:
          'the pixel titles, the handwriting and the two of Bouncy Balls',
    );
    expect(active, isNot(contains('assets/images')));
    expect(active, contains('family: Caveat'));
    expect(File('assets/fonts/PressStart2P-OFL.txt').existsSync(), isTrue);
    expect(File('assets/fonts/Caveat-OFL.txt').existsSync(), isTrue);
  });
}
