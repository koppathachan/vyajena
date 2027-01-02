// app-ui: Bouncy Balls look (change bouncy-balls-theme, design D1). The app's
// own words are drawn in capitals, what people wrote as typed.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/chat_model.dart';
import 'package:vyajena/chat/notice_tile.dart';
import 'package:vyajena/chat/polaroid.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/cue_banner.dart';
import 'package:vyajena/push/notification_service.dart';

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/themes.dart';

Future<void> _open(
  WidgetTester tester,
  FakeCoreService core, [
  AppTheme? theme,
]) async {
  reduceMotion(tester);
  tester.view
    ..physicalSize = const Size(390, 1600)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    VyajenaApp(
      core: core,
      themeStore: MemoryThemeModeStore(ThemeMode.system, theme ?? Themes.bouncy),
    ),
  );
  await core.open();
  await settle(tester);
}

/// The fonts [text] is drawn in, wherever it stands on the screen.
Set<String?> _fonts(WidgetTester tester, String text) {
  final fonts = <String?>{};
  for (final drawn in tester.widgetList<RichText>(find.byType(RichText))) {
    if (!drawn.text.toPlainText().contains(text)) continue;
    drawn.text.visitChildren((span) {
      if (span is TextSpan && span.text != null) {
        fonts.add((drawn.text.style?.merge(span.style) ?? span.style)?.fontFamily);
      }
      return true;
    });
  }
  return fonts;
}

String? _fieldFont(WidgetTester tester, Finder field) => tester
    .widget<EditableText>(
      find.descendant(of: field, matching: find.byType(EditableText)),
    )
    .style
    .fontFamily;

void _expectTyped(WidgetTester tester, List<String> texts) {
  for (final text in texts) {
    expect(_fonts(tester, text), {ballTextFont}, reason: text);
  }
}

void _expectCapitals(WidgetTester tester, List<String> texts) {
  for (final text in texts) {
    expect(_fonts(tester, text), {ballFont}, reason: text);
  }
}

FakeCoreService _chatWithBob() {
  final core = aliceWithEverything()
    ..profiles['bob@chat'] = const ProfileInfo(
      displayName: 'Bobby',
      about: 'Gone fishing',
    );
  core
    ..receive(bob, 'Hello Alice', chatId: 1, emitEvent: false)
    ..receiveImage(bob, caption: 'Sunset at the Beach', chatId: 1)
    ..receive(
      bob,
      'Look at https://example.com/Page now',
      chatId: 1,
      emitEvent: false,
      reply: ReplyQuote(
        to: alice,
        quote: 'Where are You',
        kind: ReplyKind.text,
        durationMs: 0,
        thumbhash: Uint8List(0),
        originalDeleted: false,
      ),
    );
  return core;
}

void main() {
  // spec: app-ui/bouncy-balls-look
  testWidgets('the chat list: names and previews as typed, titles and tabs in '
      'capitals', (tester) async {
    await _open(tester, _chatWithBob());
    _expectTyped(tester, ['Weekend', 'Bobby', '#lobby', 'https://example']);
    _expectCapitals(tester, ['Chats']);

    await tap(tester, find.byKey(const Key('tab-contacts')));
    _expectTyped(tester, ['Bobby', 'Gone fishing', 'akira']);
    _expectCapitals(tester, ['Contacts', 'YOU']);
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('a conversation: messages, captions, quotes and the field as '
      'typed, hints, buttons and menus in capitals', (tester) async {
    await _open(tester, _chatWithBob());
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    _expectTyped(tester, [
      'Bobby',
      'Hello Alice',
      'Sunset at the Beach',
      'Where are You',
      'https://example.com/Page',
    ]);
    final composer = find.byKey(const Key('composer'));
    _expectCapitals(tester, ['Message']);
    await tester.enterText(composer, 'Hello Bob');
    await settle(tester);
    expect(_fieldFont(tester, composer), ballTextFont);

    await tap(tester, find.byKey(const Key('attach-image')));
    _expectCapitals(tester, ['Photo']);
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);

    await tester.longPress(find.text('Hello Alice'));
    await settle(tester);
    _expectCapitals(tester, ['Reply', 'Copy', 'Forward']);
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('text fields write as typed under a label in capitals', (
    tester,
  ) async {
    await _open(tester, _chatWithBob());
    await openProfileTab(tester);
    final name = find.byKey(const Key('displayName'));
    await tester.enterText(name, 'Ali Baba');
    await settle(tester);
    expect(_fieldFont(tester, name), ballTextFont);
    _expectCapitals(tester, ['Display name', 'Save', 'Appearance']);
    _expectTyped(tester, ['alice@chat']);
  });

  Future<void> pump(WidgetTester tester, Widget child) => tester.pumpWidget(
    MaterialApp(
      theme: themeFor(Themes.bouncy, Brightness.light),
      home: Scaffold(body: child),
    ),
  );

  // spec: app-ui/bouncy-balls-look
  testWidgets('a notice is as typed only when it names someone', (
    tester,
  ) async {
    await pump(
      tester,
      const Column(
        children: [
          NoticeTile(
            notice: MemberNotice(MemberChange.joined, bob, akira),
            text: 'Bobby joined',
          ),
          NoticeTile(
            notice: RejoinedNotice(),
            text: 'This phone is back in the group.',
          ),
        ],
      ),
    );
    _expectTyped(tester, ['Bobby joined']);
    _expectCapitals(tester, ['This phone is back']);
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('snack bars and the message banner that name someone are as '
      'typed', (tester) async {
    final banners = CueBanners();
    await pump(
      tester,
      CueBannerOverlay(
        banners: banners,
        onOpen: (_) {},
        child: Builder(
          builder: (context) => TextButton(
            onPressed: () => ScaffoldMessenger.of(
              context,
            ).showSnackBar(typedSnackBar('Sent to Bobby')),
            child: const Text('Send'),
          ),
        ),
      ),
    );
    banners.show(
      const InAppCue(chatId: 1, sender: 'Bobby', text: '2 new in Work'),
    );
    await tester.tap(find.text('Send'));
    await tester.pump(const Duration(seconds: 1));
    _expectTyped(tester, ['Sent to Bobby', '2 new in Work']);
    expect(_fonts(tester, 'Send'), {ballFont});
    await tester.pumpWidget(const SizedBox());
    banners.dispose();
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('a polaroid keeps its handwriting, with its site as typed', (
    tester,
  ) async {
    await pump(
      tester,
      const PolaroidFront(
        picture: SizedBox(),
        caption: 'Our Trip',
        host: 'example.com',
      ),
    );
    expect(_fonts(tester, 'Our Trip'), {polaroidCaptionStyle.fontFamily});
    _expectTyped(tester, ['example.com']);
  });

  // spec: app-ui/bouncy-balls-look
  // spec: app-ui/theme-choice
  testWidgets('the other themes do not change', (tester) async {
    for (final theme in [Themes.lavender, Themes.arcadeMax, Themes.calm]) {
      for (final brightness in Brightness.values) {
        await tester.pumpWidget(
          MaterialApp(
            key: UniqueKey(),
            theme: themeFor(theme, brightness),
            home: Builder(
              builder: (context) {
                const style = TextStyle(fontSize: 12);
                expect(asTyped(context), isNull);
                expect(asTyped(context, style), same(style));
                return const SizedBox();
              },
            ),
          ),
        );
        final built = themeFor(theme, brightness);
        expect(
          built.textTheme.bodyLarge!.fontFamily,
          theme == Themes.arcadeMax ? bodyFont : isNot(startsWith('Ball')),
        );
      }
      await _open(tester, _chatWithBob(), theme);
      for (final text in tester.widgetList<RichText>(find.byType(RichText))) {
        expect(text.text.style?.fontFamily, isNot(startsWith('Ball')));
      }
      await tester.pumpWidget(const SizedBox());
    }
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('the two fonts differ in the small letters only', (tester) async {
    await tester.runAsync(() async {
      for (final weight in ['Regular', 'Medium']) {
        for (final family in [ballFont, ballTextFont]) {
          final bytes = File(
            'assets/fonts/$family-$weight.ttf',
          ).readAsBytes().then(ByteData.sublistView);
          await (FontLoader('$family-$weight')..addFont(bytes)).load();
        }
        Size size(String family, String text) {
          final painter = TextPainter(
            text: TextSpan(
              text: text,
              style: TextStyle(fontFamily: '$family-$weight', fontSize: 40),
            ),
            textDirection: TextDirection.ltr,
          )..layout();
          return painter.size;
        }

        expect(size(ballTextFont, 'HELLO 12'), size(ballFont, 'HELLO 12'));
        final typed = size(ballTextFont, 'hello bob');
        final capitals = size(ballFont, 'hello bob');
        expect(typed.height, capitals.height);
        expect(typed.width, isNot(capitals.width));
      }
    });
  });
}
