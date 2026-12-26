// app-shell: Attachment grid. The tiles in every theme, at a narrow phone's
// width with the largest text, on a wide window, and for a screen reader.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/chat/attach_grid.dart';

const labels = ['Photo', 'Video', 'Stickers', 'Card', 'Game'];

Future<List<String?>> pumpGrid(
  WidgetTester tester, {
  required Size size,
  ThemeData? theme,
  double scale = 1,
  String? gameOff,
}) async {
  tester.view
    ..physicalSize = size
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final chosen = <String?>[];
  await tester.pumpWidget(
    MaterialApp(
      key: UniqueKey(),
      theme: theme,
      builder: (context, child) => MediaQuery(
        data: MediaQuery.of(
          context,
        ).copyWith(textScaler: TextScaler.linear(scale)),
        child: child!,
      ),
      home: Builder(
        builder: (context) => Scaffold(
          body: TextButton(
            onPressed: () async => chosen.add(
              await showModalBottomSheet<String>(
                context: context,
                isScrollControlled: true,
                builder: (_) => AttachGrid(
                  tiles: [
                    for (final label in labels)
                      AttachTile(
                        key: Key(label),
                        choice: label,
                        icon: Icons.add,
                        label: label,
                        disabledReason: label == 'Game' ? gameOff : null,
                      ),
                  ],
                ),
              ),
            ),
            child: const Text('open'),
          ),
        ),
      ),
    ),
  );
  await tester.tap(find.text('open'));
  await tester.pumpAndSettle();
  return chosen;
}

void main() {
  setUpAll(() async {
    final caps = FontLoader('BallCaps')
      ..addFont(rootBundle.load('assets/fonts/BallCaps-Regular.ttf'))
      ..addFont(rootBundle.load('assets/fonts/BallCaps-Medium.ttf'));
    await caps.load();
    // Calm writes in the phone's own font.
    final sdk = Platform.environment['FLUTTER_ROOT'];
    final roboto = File(
      '$sdk/bin/cache/artifacts/material_fonts/Roboto-Regular.ttf',
    );
    await (FontLoader('Roboto')
          ..addFont(roboto.readAsBytes().then(ByteData.sublistView)))
        .load();
  });

  // spec: app-shell/attachment-grid
  for (final theme in AppTheme.values) {
    for (final brightness in Brightness.values) {
      testWidgets('whole labels on a narrow phone with large text: '
          '${theme.name}, ${brightness.name}', (tester) async {
        await pumpGrid(
          tester,
          size: const Size(320, 568),
          theme: themeFor(theme, brightness),
          scale: maxTextScale,
          gameOff: 'Bob has games off',
        );
        expect(tester.takeException(), isNull);
        final oneLine = tester.getSize(find.text('Card')).height;
        for (final label in labels) {
          expect(tester.getSize(find.text(label)).height, oneLine);
        }
        expect(find.byType(ListTile), findsNothing);
      });
    }
  }

  // spec: app-shell/attachment-grid
  testWidgets('one row on a wide window, more on a phone', (tester) async {
    Set<double> rows() => {
      for (final label in labels) tester.getTopLeft(find.byKey(Key(label))).dy,
    };
    await pumpGrid(tester, size: const Size(1100, 800));
    expect(rows(), hasLength(1));
    await pumpGrid(tester, size: const Size(375, 812));
    expect(rows(), hasLength(2));
  });

  // spec: app-shell/attachment-grid
  testWidgets('it scrolls when the screen is too low', (tester) async {
    final chosen = await pumpGrid(
      tester,
      size: const Size(320, 200),
      scale: maxTextScale,
    );
    expect(tester.takeException(), isNull);
    await tester.ensureVisible(find.byKey(const Key('Game')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('Game')));
    await tester.pumpAndSettle();
    expect(chosen, ['Game']);
  });

  // spec: app-shell/attachment-grid
  testWidgets('a screen reader hears one button for each tile', (tester) async {
    final semantics = tester.ensureSemantics();
    final chosen = await pumpGrid(
      tester,
      size: const Size(375, 812),
      gameOff: 'Bob has games off',
    );
    expect(
      tester.getSemantics(find.byKey(const Key('Photo'))),
      isSemantics(
        label: 'Photo',
        isButton: true,
        isEnabled: true,
        hasTapAction: true,
      ),
    );
    expect(
      tester.getSemantics(find.byKey(const Key('Game'))),
      isSemantics(
        label: 'Game',
        isButton: true,
        hasEnabledState: true,
        isEnabled: false,
        hasTapAction: false,
      ),
    );
    expect(find.text('Game: Bob has games off'), findsOneWidget);
    await tester.tap(find.byKey(const Key('Game')));
    await tester.pumpAndSettle();
    expect(chosen, isEmpty);
    semantics.dispose();
  });

  // spec: app-shell/attachment-grid
  testWidgets('the keyboard reaches and opens a tile', (tester) async {
    final chosen = await pumpGrid(tester, size: const Size(1100, 800));
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(chosen, hasLength(1));
    expect(labels, contains(chosen.single));
  });
}
