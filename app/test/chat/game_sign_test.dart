// app-ui: Hanging game sign. What a game going on is shown as above the chat.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/chain.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/game_sign.dart';
import 'package:vyajena/core/core_service.dart';

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/themes.dart';

Uint8List _id(int from) =>
    Uint8List.fromList(List<int>.generate(16, (i) => i + from));

Finder _sign(int from) => find.byKey(Key('game-chip-${gameHex(_id(from))}'));

void _game(FakeCoreService core, int from, {required bool mine}) =>
    core.setGame(
      0,
      core.gameView(
        gameId: _id(from),
        players: const [alice, bob],
        active: true,
        youArePlayer: true,
        yourTurn: mine,
        playerOnTurn: mine ? alice : bob,
        boxCols: 4,
        boxRows: 4,
      ),
    );

Future<void> _openLobby(
  WidgetTester tester,
  FakeCoreService core, {
  AppTheme? theme,
  bool still = false,
  double text = 1,
}) async {
  tester.view
    ..physicalSize = const Size(375, 812)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  tester.platformDispatcher
    ..accessibilityFeaturesTestValue = FakeAccessibilityFeatures(
      disableAnimations: still,
    )
    ..textScaleFactorTestValue = text;
  addTearDown(tester.platformDispatcher.clearAllTestValues);
  await tester.pumpWidget(
    VyajenaApp(
      core: core,
      themeStore: MemoryThemeModeStore(
        ThemeMode.dark,
        theme ?? Themes.arcadeMax,
      ),
    ),
  );
  await core.open();
  await settle(tester);
  await tester.tap(find.byKey(const ValueKey('chat-main')));
  await settle(tester);
}

void main() {
  // spec: app-ui/hanging-game-sign
  testWidgets('a game hangs as a sign in the middle and opens its board', (
    tester,
  ) async {
    final core = aliceWithEverything();
    _game(core, 1, mine: true);
    await _openLobby(tester, core, still: true);
    expect(tester.widget(_sign(1)), isA<HangingSign>());
    expect(tester.widget<HangingSign>(_sign(1)).lit, isTrue);
    expect(
      find.descendant(of: _sign(1), matching: find.text('Your turn')),
      findsOneWidget,
    );
    expect(tester.getCenter(_sign(1)).dx, closeTo(375 / 2, 4));
    expect(tester.getSize(_sign(1)).height, greaterThanOrEqualTo(48));
    await tester.tap(_sign(1));
    await settle(tester);
    expect(find.byType(GameBoardScreen), findsOneWidget);
  });

  // spec: app-ui/hanging-game-sign
  testWidgets('each game has its own sign, lit only on the own turn', (
    tester,
  ) async {
    final core = aliceWithEverything();
    _game(core, 1, mine: true);
    _game(core, 2, mine: false);
    await _openLobby(tester, core, still: true, text: 1.3);
    expect(tester.takeException(), isNull);
    expect(tester.widget<HangingSign>(_sign(1)).lit, isTrue);
    expect(tester.widget<HangingSign>(_sign(2)).lit, isFalse);
    expect(
      tester.getRect(_sign(1)).overlaps(tester.getRect(_sign(2))),
      isFalse,
    );
  });

  // spec: app-ui/hanging-game-sign
  testWidgets('a game that failed to set up can be tried again or taken away', (
    tester,
  ) async {
    final core = aliceWithEverything()..gameSetupsFailed.add(0);
    await _openLobby(tester, core, still: true);
    final sign = find.byKey(const Key('game-setup-failed'));
    expect(tester.widget(sign), isA<HangingSign>());
    await tester.tap(
      find.descendant(of: sign, matching: find.byIcon(Icons.close)),
    );
    await settle(tester);
    expect(sign, findsNothing);
  });

  // spec: app-ui/hanging-game-sign
  testWidgets('it sways with the chain, and hangs still under reduce motion', (
    tester,
  ) async {
    for (final still in [false, true]) {
      final core = aliceWithEverything();
      _game(core, 1, mine: true);
      await _openLobby(tester, core, still: still);
      final places = <double>{};
      for (var i = 0; i < 60; i++) {
        await tester.pump(const Duration(milliseconds: 100));
        places.add(
          tester
              .getTopLeft(
                find.descendant(of: _sign(1), matching: find.byType(Icon)),
              )
              .dx,
        );
      }
      expect(places, still ? hasLength(1) : hasLength(greaterThan(2)));
      await tester.pumpWidget(const SizedBox());
    }
    expect(wind.moving, isFalse);
  });

  // spec: app-ui/hanging-game-sign
  testWidgets('the other themes keep the chip', (tester) async {
    final core = aliceWithEverything();
    _game(core, 1, mine: true);
    await _openLobby(tester, core, theme: AppTheme.standard, still: true);
    expect(tester.widget(_sign(1)), isA<ActionChip>());
  });
}
