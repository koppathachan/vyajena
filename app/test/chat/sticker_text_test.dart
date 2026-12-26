// app-ui: Add text to a sticker, Sticker size in the chat (change
// `sticker-text-sound`): the editor, what it takes, where the text goes, and how large
// stickers are drawn.
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/sticker_text.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_sticker.dart';

final field = find.byKey(const Key('sticker-text-field'));
final done = find.byKey(const Key('sticker-text-done'));
final place = find.byKey(const Key('sticker-text-place'));
final write = find.byKey(const Key('write-on-sticker'));

final png = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGA'
  'WjR9awAAAABJRU5ErkJggg==',
);

/// Opens the editor alone; what it returned is in the list.
Future<List<StickerWords?>> openEditor(
  WidgetTester tester, [
  StickerWords? words,
]) async {
  final results = <StickerWords?>[];
  await tester.pumpWidget(
    MaterialApp(
      home: Builder(
        builder: (context) => TextButton(
          onPressed: () async => results.add(
            await editStickerText(
              context,
              preview: const ColoredBox(color: Colors.teal),
              words: words,
            ),
          ),
          child: const Text('open'),
        ),
      ),
    ),
  );
  await tester.tap(find.text('open'));
  await tester.pumpAndSettle();
  return results;
}

StickerWords shown(WidgetTester tester) => tester
    .widget<StickerWordsOver>(
      find.descendant(of: place, matching: find.byType(StickerWordsOver)),
    )
    .words!;

/// The rows and columns of [layer] with anything drawn on them.
({int top, int bottom, int left, int right}) box(StickerText layer) {
  var (top, bottom, left, right) = (layer.edge, -1, layer.edge, -1);
  for (var y = 0; y < layer.edge; y++) {
    for (var x = 0; x < layer.edge; x++) {
      if (layer.rgba[(y * layer.edge + x) * 4 + 3] == 0) continue;
      if (y < top) top = y;
      if (y > bottom) bottom = y;
      if (x < left) left = x;
      if (x > right) right = x;
    }
  }
  return (top: top, bottom: bottom, left: left, right: right);
}

Future<StickerText> layerOf(WidgetTester tester, StickerWords words) async =>
    (await tester.runAsync(() => words.layer(stickerEdge)))!;

Future<void> loadFont() async {
  final font = FontLoader('BallText')
    ..addFont(rootBundle.load('assets/fonts/BallText-Medium.ttf'));
  await font.load();
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await loadFont();
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('type, choose a size and a colour, drag it', (tester) async {
    final results = await openEditor(tester);
    await tester.enterText(field, 'Good night');
    await tester.pump();
    expect(shown(tester).size, StickerTextSize.medium);
    expect(shown(tester).color, StickerTextColor.white);

    await tester.tap(find.byKey(const Key('sticker-text-small')));
    await tester.tap(find.byKey(const Key('sticker-text-yellow')));
    await tester.drag(place, const Offset(0, -2000));
    await tester.pump();
    await tester.tap(done);
    await tester.pumpAndSettle();

    final words = results.single!;
    expect(words.words, 'Good night');
    expect(words.size, StickerTextSize.small);
    expect(words.color, StickerTextColor.yellow);
    expect(words.centre.dy, 0, reason: 'it stops at the edge');
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('text that needs a smaller size gets one, and is never cut', (
    tester,
  ) async {
    await openEditor(tester);
    await tester.tap(find.byKey(const Key('sticker-text-large')));
    await tester.enterText(field, 'Nope');
    await tester.pump();
    expect(shown(tester).size, StickerTextSize.large);

    await tester.enterText(field, 'Good night everyone, see you all tomorrow');
    await tester.pump();
    expect(shown(tester).size, isNot(StickerTextSize.large));
    expect(shown(tester).fits, isTrue);
    final large = shown(tester);
    await tester.tap(find.byKey(const Key('sticker-text-large')));
    await tester.pump();
    expect(shown(tester).size, large.size, reason: 'large is not offered');

    await tester.enterText(field, 'Nope');
    await tester.pump();
    expect(shown(tester).size, StickerTextSize.large, reason: 'as they chose');
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('a size that would break a word is not offered', (tester) async {
    await openEditor(tester);
    await tester.tap(find.byKey(const Key('sticker-text-large')));
    await tester.enterText(field, 'ശുഭരാത്രി');
    await tester.pump();
    expect(shown(tester).size, StickerTextSize.medium);
    await tester.enterText(field, 'Extraordinarily');
    await tester.pump();
    expect(shown(tester).size, StickerTextSize.medium);
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('no more than 60 characters or three lines are taken', (
    tester,
  ) async {
    await openEditor(tester);
    String typed() => tester.widget<TextField>(field).controller!.text;
    await tester.enterText(field, 'i' * 60);
    expect(typed().length, 60);
    await tester.enterText(field, 'i' * 61);
    expect(typed().length, 60);

    await tester.enterText(field, '');
    await tester.enterText(field, 'W' * 60);
    expect(typed(), isEmpty, reason: 'wide letters need a fourth line');
    await tester.enterText(field, 'two\nlines');
    expect(typed(), isNot(contains('\n')));
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('the layer holds the whole text, also in Malayalam', (
    tester,
  ) async {
    for (final text in ['Nope', 'ശുഭരാത്രി', 'gjpqy 😀']) {
      for (final (centre, name) in [
        (const Offset(0.5, 1), 'bottom'),
        (Offset.zero, 'corner'),
      ]) {
        final layer = await layerOf(
          tester,
          StickerWords(
            ' $text ',
            size: StickerTextSize.large,
            centre: centre,
          ).fitted,
        );
        expect(layer.words, text);
        expect(layer.rgba.length, stickerEdge * stickerEdge * 4);
        final drawn = box(layer);
        expect(drawn.bottom, greaterThan(drawn.top), reason: '$text $name');
        expect(drawn.left, greaterThan(0), reason: '$text $name');
        expect(drawn.right, lessThan(stickerEdge - 1), reason: '$text $name');
        expect(drawn.bottom, lessThan(stickerEdge - 1), reason: '$text $name');
        expect(drawn.top, greaterThan(0), reason: '$text $name');
        if (name == 'corner') {
          expect(drawn.top, lessThan(stickerEdge / 4));
        }
        if (name == 'bottom') {
          expect(drawn.bottom, greaterThan(stickerEdge / 2));
        }
      }
    }
    expect(await const StickerWords('  ').layer(8), isNull);
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('the text on a photo sticker goes to the core, once', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)
      ..memberDevices = const [
        MemberDevice(user: akira, device: '01'),
        MemberDevice(user: bob, device: '03'),
      ];
    final gallery = FakePicker();
    await openAppWithStickers(tester, core, gallery, FakeSegmenter());
    Future<void> make() async {
      gallery.next = png;
      await tap(tester, find.byKey(const Key('attach-image')));
      await tap(tester, find.byKey(const Key('attach-saved-sticker')));
      await tap(tester, find.byKey(const Key('new-sticker')));
      await settle(tester);
    }

    await make();
    await tap(tester, write);
    await tester.enterText(field, 'Hello');
    await tap(tester, done);
    expect(find.byTooltip('Change text'), findsOneWidget);
    await tester.tap(find.byKey(const Key('send-sticker')));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 200)),
    );
    await settle(tester);
    expect(core.stickerTexts.single!.words, 'Hello');
    expect(core.stickerTexts.single!.edge, stickerEdge);

    await make();
    expect(find.byTooltip('Add text'), findsOneWidget);
    await tap(tester, find.byKey(const Key('send-sticker')));
    expect(core.stickerTexts.last, isNull, reason: 'the next one is blank');
  });

  Future<FakeCoreService> showBubble(
    WidgetTester tester, {
    int width = 2048,
    int height = 1024,
    bool transparent = true,
    String? caption,
  }) async {
    final core = FakeCoreService(storedUser: bob);
    core.cachedPictures[7] = png;
    core.writtenOn[png.first] = 'Good night';
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Center(
            child: ImageBubble(
              key: UniqueKey(),
              core: core,
              messageId: 7,
              image: ImageView(
                width: width,
                height: height,
                caption: caption,
                thumbhash: transparent
                    ? FakeCoreService.stickerThumbhash
                    : Uint8List.fromList([1, 2]),
                size: BigInt.from(1000),
                state: MediaStatus.available,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    return core;
  }

  // spec: app-ui/sticker-size-in-the-chat
  testWidgets('a sticker is at most 180 wide or tall, a photo is not', (
    tester,
  ) async {
    Size size() => tester.getSize(find.byType(ImageBubble));
    await showBubble(tester);
    expect(size(), const Size(180, 90));
    await showBubble(tester, width: 512, height: 1024);
    expect(size(), const Size(90, 180));
    await showBubble(tester, transparent: false);
    expect(size(), const Size(260, 130));
    await showBubble(tester, caption: 'look');
    expect(size(), const Size(260, 130));
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('a screen reader hears the text of a sticker', (tester) async {
    await showBubble(tester);
    expect(find.bySemanticsLabel('Sticker: Good night'), findsOneWidget);
    await showBubble(tester, transparent: false);
    expect(find.bySemanticsLabel('Picture'), findsOneWidget);
  });
}
