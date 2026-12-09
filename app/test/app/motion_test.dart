// app-ui: Arcade motion (change arcade-restyle).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/theme_mode.dart';

import 'package:vyajena/core/core_service.dart';

import '../chat/chat_list_redesign_test.dart' show dm;
import '../chat/dms_test.dart' show aliceInGroup;
import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';

/// How far down the first chat-list row is drawn (0 once it has entered).
double firstRowOffset(WidgetTester tester) {
  final shift = tester.widget<FractionalTranslation>(
    find
        .descendant(
          of: find.byType(ArcadeEntrance).first,
          matching: find.byType(FractionalTranslation),
        )
        .first,
  );
  return shift.translation.dy;
}

void main() {
  setUp(resetArcadeEntrances);

  // spec: app-ui/arcade-motion
  testWidgets('the chat list slides in once, in steps', (tester) async {
    final core = aliceWithEverything();
    await tester.pumpWidget(
      VyajenaApp(core: core, themeStore: MemoryThemeModeStore()),
    );
    await core.open();
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // Mid-entrance: below its place; later, in place.
    final early = firstRowOffset(tester);
    expect(early, greaterThan(0));
    // The offset moves in steps (8 of them), never in between.
    final stepped = (0.4 - early) / 0.4 * 8;
    expect((stepped - stepped.round()).abs(), lessThan(1e-6));
    await tester.pump(const Duration(seconds: 2));
    expect(firstRowOffset(tester), 0);
    // Ending ArcadeFloat's loop lets the app settle for the next test.
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/arcade-motion
  testWidgets('every row on the chat list\'s first screen slides in 120ms after '
      'the one above it, down to the last', (tester) async {
    final now = DateTime.now().millisecondsSinceEpoch;
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = now - 100000
      ..dmChats = [
        for (var i = 1; i <= 9; i++)
          dm(i, UserRef(username: 'u$i', serverId: 'chat'), at: now - i * 1000),
      ];
    await tester.pumpWidget(
      VyajenaApp(core: core, themeStore: MemoryThemeModeStore()),
    );
    await core.open();
    // When each row first moves off its starting offset, in ms of pumping.
    final rowKeys = [for (var i = 1; i <= 9; i++) ValueKey('chat-$i')];
    final started = <ValueKey<String>, int>{};
    for (var ms = 0; ms <= 3000; ms += 10) {
      await tester.pump(const Duration(milliseconds: 10));
      for (final key in rowKeys) {
        if (started.containsKey(key)) continue;
        final row = find.byKey(key);
        if (row.evaluate().isEmpty) continue;
        final shift = tester.widget<FractionalTranslation>(
          find
              .ancestor(of: row, matching: find.byType(FractionalTranslation))
              .first,
        );
        if (shift.translation.dy < 0.4) started[key] = ms;
      }
    }
    final onScreen = [
      for (final key in rowKeys)
        if (started.containsKey(key)) started[key]!,
    ];
    expect(onScreen.length, greaterThanOrEqualTo(8), reason: '$started');
    // Even steps all the way down: no bunching after the sixth row.
    for (var i = 1; i < onScreen.length; i++) {
      expect(
        onScreen[i] - onScreen[i - 1],
        inInclusiveRange(100, 140),
        reason: 'row ${i + 1} vs row $i: $onScreen',
      );
    }
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/arcade-motion
  testWidgets('under reduce-motion nothing slides in', (tester) async {
    reduceMotion(tester);
    final core = aliceWithEverything();
    await tester.pumpWidget(
      VyajenaApp(core: core, themeStore: MemoryThemeModeStore()),
    );
    await core.open();
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.byType(ArcadeEntrance), findsWidgets);
    expect(
      find.descendant(
        of: find.byType(ArcadeEntrance),
        matching: find.byType(AnimatedBuilder),
      ),
      findsNothing,
    );
    expect(find.text('#lobby'), findsOneWidget);
    await tester.pumpAndSettle();
  });

  // spec: app-ui/arcade-motion
  testWidgets('the message list has no entrance motion', (tester) async {
    final core = aliceWithEverything();
    core.receive(bob, 'hello', chatId: 1, emitEvent: false);
    await tester.pumpWidget(
      VyajenaApp(core: core, themeStore: MemoryThemeModeStore()),
    );
    await core.open();
    for (var i = 0; i < 8; i++) {
      await tester.pump(const Duration(milliseconds: 300));
    }
    await tester.tap(find.byKey(const ValueKey('chat-1')));
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(seconds: 1));
    // The chat screen is on top: its messages are not wrapped.
    expect(find.text('hello'), findsOneWidget);
    expect(
      find.ancestor(
        of: find.text('hello'),
        matching: find.byType(ArcadeEntrance),
      ),
      findsNothing,
    );
    await tester.pumpWidget(const SizedBox());
  });
}
