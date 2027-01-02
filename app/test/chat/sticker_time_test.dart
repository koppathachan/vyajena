// app-ui: The time under a sticker (change `media-privacy-fixes`).
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/balls.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'video_test.dart' show groupAsBob;

double contrast(Color a, Color b) {
  final (x, y) = (a.computeLuminance(), b.computeLuminance());
  return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
}

/// The page behind the chat, and under Bouncy Balls the page under each ball.
List<Color> pages(ArcadeTokens t) => [
  t.bg,
  if (t.look.backdrop == BackdropLook.balls)
    for (final ball in ballColors)
      Color.alphaBlend(ball.withValues(alpha: ballOpacity(t.brightness)), t.bg),
];

void main() {
  for (final theme in AppTheme.values) {
    for (final mode in [ThemeMode.light, ThemeMode.dark]) {
      // spec: app-ui/the-time-under-a-sticker
      testWidgets('the time and tick under a sticker are readable: '
          '${theme.label}, ${mode.name}', (tester) async {
        reduceMotion(tester);
        final core = groupAsBob();
        await tester.pumpWidget(
          VyajenaApp(core: core, themeStore: MemoryThemeModeStore(mode, theme)),
        );
        await core.open();
        await settle(tester);
        await enterGroup(tester);
        final theirs = core.receiveImage(
          alice,
          width: 384,
          height: 384,
          thumbhash: FakeCoreService.stickerThumbhash,
        );
        final own = ChatMessage(
          id: theirs.id + 1000,
          chatId: 0,
          sender: bob,
          senderDevice: '03',
          outgoing: true,
          ownUser: true,
          body: theirs.body,
          mentions: const [],
          mentionsMe: false,
          acceptedAtMs: 1,
          status: const SendState.accepted(),
        );
        core.messages.add(own);
        core.emit(CoreEvent.message(message: own));
        final ids = [theirs.id, own.id];
        await settle(tester);

        final page = pages(
          theme.tokens(
            mode == ThemeMode.dark ? Brightness.dark : Brightness.light,
          ),
        );
        for (final id in ids) {
          final time = find.byKey(ValueKey('time-$id'));
          final row = find.ancestor(of: time, matching: find.byType(Row)).first;
          final texts = tester.widgetList<Text>(
            find.descendant(of: row, matching: find.byType(Text)),
          );
          expect(texts, isNotEmpty);
          for (final text in texts) {
            for (final color in page) {
              final ink = Color.alphaBlend(text.style!.color!, color);
              expect(contrast(ink, color), greaterThanOrEqualTo(4.5));
            }
          }
        }
      });
    }
  }
}
