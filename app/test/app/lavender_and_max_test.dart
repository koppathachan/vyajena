// app-ui: A Lavender dream look, Arcade look, Hand-drawn lines, Themed Vyrds
// board and Theme choice (change lavender-and-arcade-max).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/cabinet.dart';
import 'package:vyajena/app/arcade/sketch.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/shell/avatars.dart';
import 'package:vyajena/vyrds/vyrds_look.dart';
import 'package:vyrds_ui/vyrds_ui.dart' show VyrdsTheme;

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'look_test.dart' show contrast;

const _newThemes = [AppTheme.lavender, AppTheme.arcadeMax];

Future<FakeCoreService> _open(
  WidgetTester tester,
  AppTheme theme, [
  ThemeMode mode = ThemeMode.light,
]) async {
  reduceMotion(tester);
  final core = aliceWithEverything();
  await tester.pumpWidget(
    VyajenaApp(
      key: UniqueKey(),
      core: core,
      themeStore: MemoryThemeModeStore(mode, theme),
    ),
  );
  await core.open();
  await settle(tester);
  return core;
}

Set<String?> _fonts(WidgetTester tester) => {
  for (final text in tester.widgetList<RichText>(find.byType(RichText)))
    text.text.style?.fontFamily,
};

/// The bounds of every path and the ends of every straight line drawn on it.
class _Strokes implements Canvas {
  final paths = <Rect>[];
  final lines = <(Offset, Offset)>[];
  final rects = <Rect>[];

  @override
  void drawPath(Path path, Paint paint) => paths.add(path.getBounds());

  @override
  void drawLine(Offset a, Offset b, Paint paint) => lines.add((a, b));

  @override
  void drawRect(Rect rect, Paint paint) => rects.add(rect);

  @override
  dynamic noSuchMethod(Invocation invocation) => null;
}

Future<(_Strokes, _Strokes)> _drawBoard(
  WidgetTester tester,
  AppTheme theme,
) async {
  final id = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));
  const last = GameEdgeView(
    orientation: GameOrientation.vertical,
    row: 1,
    col: 2,
  );
  final core = FakeCoreService(storedUser: alice);
  core.setGame(
    0,
    core.gameView(
      gameId: id,
      players: const [alice, bob],
      active: true,
      youArePlayer: true,
      yourTurn: true,
      playerOnTurn: alice,
      boxCols: 4,
      boxRows: 4,
      drawn: const [last],
      lastMove: const GameLastMoveView(edge: last, mover: bob, yours: false),
    ),
  );
  reduceMotion(tester);
  await tester.pumpWidget(
    MaterialApp(
      key: UniqueKey(),
      theme: themeFor(theme, Brightness.light),
      home: GameBoardScreen(core: core, chatId: 0, gameId: id),
    ),
  );
  await settle(tester);
  final paint = tester
      .widgetList<CustomPaint>(find.byType(CustomPaint))
      .firstWhere((p) => p.foregroundPainter is LastMovePainter);
  final size = tester.getSize(find.byWidget(paint));
  final board = _Strokes();
  final move = _Strokes();
  paint.painter!.paint(board, size);
  paint.foregroundPainter!.paint(move, size);
  return (board, move);
}

void main() {
  group('the kept theme', () {
    // spec: app-ui/theme-choice
    test('the former Arcade, nothing and an unknown word are A Lavender dream', () async {
      for (final kept in <String?>['arcade', null, 'no-such-theme', '']) {
        SharedPreferences.setMockInitialValues({
          'app-theme': ?kept,
          'theme-mode': 'dark',
        });
        final look = await const DeviceThemeModeStore().kept();
        expect(look.theme, AppTheme.lavender, reason: '$kept');
        expect(look.mode, ThemeMode.dark, reason: 'the mode stays');
        // arcade-sounds: the wake without the app reads the same.
        expect(await notificationSounds(), ThemeSounds.arcade);
      }
    });

    // spec: app-ui/theme-choice
    test('Calm, Bouncy Balls and the new themes come back as picked', () async {
      SharedPreferences.setMockInitialValues({'app-theme': 'calm'});
      expect(
        await const DeviceThemeModeStore().loadTheme(),
        AppTheme.calm,
      );
      for (final theme in AppTheme.values) {
        await const DeviceThemeModeStore().saveTheme(theme);
        expect(await const DeviceThemeModeStore().loadTheme(), theme);
      }
    });

    // spec: app-ui/theme-choice
    test('no theme takes the former name back', () {
      expect(
        AppTheme.values.map((t) => t.name),
        isNot(contains('arcade')),
      );
    });
  });

  group('A Lavender dream', () {
    // spec: app-ui/a-lavender-dream-look
    testWidgets('no screen shows the pixel font; titles are handwritten', (
      tester,
    ) async {
      await _open(tester, AppTheme.lavender);
      expect(_fonts(tester), contains(handFont));
      expect(_fonts(tester), isNot(contains(pixelFont)));
      await tap(tester, find.byKey(const ValueKey('chat-main')));
      expect(_fonts(tester), contains(handFont));
      expect(_fonts(tester), isNot(contains(pixelFont)));
    });

    // spec: app-ui/a-lavender-dream-look
    testWidgets('avatars stay between blue and rose, readable', (tester) async {
      for (final name in ['alice', 'bob', 'akira', 'zoe', 'Weekend', 'x']) {
        await tester.pumpWidget(
          MaterialApp(
            theme: lightTheme,
            home: Center(child: NameAvatar(name: name)),
          ),
        );
        final box = tester.widget<Container>(find.byType(Container)).decoration;
        final fill = (box! as ShapeDecoration).color!;
        expect(
          HSLColor.fromColor(fill).hue,
          inInclusiveRange(214, 336),
          reason: name,
        );
        expect(contrast(Colors.white, fill), greaterThanOrEqualTo(4.5));
      }
    });

    // spec: app-ui/hand-drawn-lines
    test('chips and tick boxes are drawn by hand too', () {
      for (final theme in [lightTheme, darkTheme]) {
        for (final shape in [
          theme.chipTheme.shape!,
          theme.checkboxTheme.shape!,
          theme.navigationBarTheme.indicatorShape!,
        ]) {
          expect((shape as ArcadeBorder).rough, greaterThan(0));
        }
      }
    });

    // spec: app-ui/hand-drawn-lines
    testWidgets('the Pipopipette board is drawn by hand, and the last move '
        'lies on its line', (tester) async {
      final (board, move) = await _drawBoard(tester, AppTheme.lavender);
      expect(board.lines, isEmpty);
      expect(move.lines, isEmpty);
      expect(move.paths, isNotEmpty);
      expect(board.paths, containsAll(move.paths));
    });

    // spec: app-ui/hand-drawn-lines
    testWidgets('the other themes rule the Pipopipette board', (tester) async {
      for (final theme in [
        AppTheme.arcadeMax,
        AppTheme.calm,
        AppTheme.bouncy,
      ]) {
        final (board, move) = await _drawBoard(tester, theme);
        expect(board.paths, isEmpty, reason: theme.name);
        expect(move.lines, hasLength(1));
        expect(board.lines, contains(move.lines.single));
      }
    });
  });

  group('Arcade Max', () {
    // spec: app-ui/arcade-look
    test('the top bar ends in a double line and has still scan lines', () {
      const bar = Rect.fromLTWH(0, 0, 200, 56);
      for (final b in Brightness.values) {
        final shape = themeFor(AppTheme.arcadeMax, b).appBarTheme.shape!;
        final drawn = _Strokes();
        shape.paint(drawn, bar);
        final rules = drawn.rects.where((r) => r.height == 2).toList();
        expect(rules, hasLength(2));
        expect(rules.last.bottom, bar.bottom);
        expect(rules.last.top - rules.first.bottom, 2);
        final scan = drawn.rects.where((r) => r.height == 1).toList();
        expect(scan.length, greaterThan(10));
        // Still: a second frame draws the same.
        final again = _Strokes();
        shape.paint(again, bar);
        expect(again.rects, drawn.rects);
      }
    });

    // spec: app-ui/arcade-look
    test('the scan lines leave titles readable', () {
      for (final t in [ArcadeTokens.arcadeMaxLight, ArcadeTokens.arcadeMaxDark]) {
        final line = Color.alphaBlend(cabinetBar(t).scan, t.card);
        for (final ink in [t.heading, t.text, t.muted]) {
          expect(contrast(ink, line), greaterThanOrEqualTo(4.5));
        }
      }
    });

    // spec: app-ui/arcade-look
    test('a person has one strong colour, readable as a name and an avatar', () {
      for (final t in [ArcadeTokens.arcadeMaxLight, ArcadeTokens.arcadeMaxDark]) {
        expect(t.people!.toSet(), hasLength(5));
        for (final color in t.people!) {
          expect(contrast(color, t.card), greaterThanOrEqualTo(4.5));
          expect(contrast(color, t.bg), greaterThanOrEqualTo(4.5));
        }
        expect(personColor(t, 'bob'), personColor(t, 'bob'));
        expect(
          {for (var i = 0; i < 40; i++) personColor(t, 'user$i')},
          hasLength(5),
        );
      }
      for (final theme in AppTheme.values) {
        if (theme == AppTheme.arcadeMax) continue;
        expect(personColor(theme.light, 'bob'), isNull);
      }
    });

    // spec: app-ui/arcade-look
    testWidgets('an unread count has two digits, a screen reader hears 2', (
      tester,
    ) async {
      final semantics = tester.ensureSemantics();
      await _open(tester, AppTheme.arcadeMax);
      expect(find.text('02'), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp('02')), findsNothing);
      await _open(tester, AppTheme.lavender);
      expect(find.text('02'), findsNothing);
      expect(find.text('2'), findsOneWidget);
      semantics.dispose();
    });

    // spec: app-ui/irregular-boxes
    testWidgets('nothing is set askew', (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: themeFor(AppTheme.arcadeMax, Brightness.dark),
          home: const Askew(seed: 3, child: SizedBox(key: Key('tile'))),
        ),
      );
      expect(
        find.ancestor(
          of: find.byKey(const Key('tile')),
          matching: find.byType(Transform),
        ),
        findsNothing,
      );
    });
  });

  // spec: app-ui/a-lavender-dream-look
  // spec: app-ui/arcade-look
  testWidgets('the time in a bubble is readable', (tester) async {
    for (final theme in _newThemes) {
      for (final mode in [ThemeMode.light, ThemeMode.dark]) {
        final core = await _open(tester, theme, mode);
        await tap(tester, find.byKey(const ValueKey('chat-main')));
        core.receive(bob, 'hello');
        await core.sendText('hi');
        await settle(tester);
        final t = theme.tokens(
          mode == ThemeMode.dark ? Brightness.dark : Brightness.light,
        );
        for (final message in core.messages) {
          final time = find.byKey(ValueKey('time-${message.id}'));
          if (time.evaluate().isEmpty) continue;
          final fill = message.ownUser ? t.bubbleMine : t.bubbleTheirs;
          final ink = tester.widget<Text>(time).style!.color!;
          expect(
            contrast(Color.alphaBlend(ink, fill), fill),
            greaterThanOrEqualTo(4.5),
            reason: '${theme.name} ${mode.name} own: ${message.ownUser}',
          );
        }
      }
    }
  });

  // spec: app-ui/a-lavender-dream-look
  // spec: app-ui/arcade-look
  testWidgets('the largest text on a small phone overflows nowhere', (
    tester,
  ) async {
    tester.view
      ..physicalSize = const Size(320, 568)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.platformDispatcher.textScaleFactorTestValue = 3;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    for (final theme in _newThemes) {
      final core = await _open(tester, theme);
      expect(tester.takeException(), isNull, reason: '${theme.name} list');
      await tap(tester, find.byKey(const ValueKey('chat-main')));
      core.receive(bob, 'Are you coming on Saturday, and who brings the tent?');
      await core.sendText('I am, and I do');
      await settle(tester);
      expect(tester.takeException(), isNull, reason: '${theme.name} chat');
      await tester.pageBack();
      await settle(tester);
      await tap(tester, find.byKey(const Key('tab-profile')));
      await openAppearance(tester);
      expect(
        tester.takeException(),
        isNull,
        reason: '${theme.name} appearance',
      );
    }
  });

  group('the Vyrds board', () {
    // spec: app-ui/themed-vyrds-board
    test('has the theme\'s colours, each bonus its own, all readable', () {
      for (final theme in _newThemes) {
        for (final b in Brightness.values) {
          final v = vyrdsTheme(theme.tokens(b));
          expect(v, isNot(VyrdsTheme.standard));
          expect(
            {
              v.cell,
              v.letterMultiplier2,
              v.letterMultiplier3,
              v.wordMultiplier2,
              v.wordMultiplier3,
            },
            hasLength(5),
          );
          for (final (ink, fill) in [
            (v.bonusMarkDark, v.letterMultiplier2),
            (v.bonusMarkDark, v.letterMultiplier3),
            (v.bonusMarkDark, v.wordMultiplier2),
            (v.bonusMarkPale, v.wordMultiplier3),
            (v.tileLetter, v.tileFace),
            (v.tilePoints, v.tileFace),
            (v.text, v.ground),
            (v.text, v.panel),
            (v.textMuted, v.ground),
            (v.textMuted, v.panel),
            (v.accent, v.ground),
            (v.warning, v.ground),
            (v.buttonText, v.buttonFace),
            (v.buttonPrimaryText, v.buttonPrimaryFace),
            (v.buttonDisabledText, v.buttonDisabledFace),
          ]) {
            expect(
              contrast(ink, fill),
              greaterThanOrEqualTo(4.5),
              reason: '${theme.name} ${b.name} $ink on $fill',
            );
          }
        }
      }
    });

    // spec: app-ui/themed-vyrds-board
    test('keeps its standard colours under Calm and Bouncy Balls', () {
      for (final theme in [AppTheme.calm, AppTheme.bouncy]) {
        for (final b in Brightness.values) {
          expect(vyrdsTheme(theme.tokens(b)), VyrdsTheme.standard);
        }
      }
    });
  });
}
