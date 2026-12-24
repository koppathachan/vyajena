// app-ui: Save a sticker, Send a saved sticker, Import a sticker
// (sticker-library). The app flows over the real CoreStickerLibrary seam backed
// by the fake core, so no test touches the real core or the OS: save a cutout
// from the preview, save a received image, and send a saved sticker from the
// composer tray.
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/sticker_library.dart';
import 'package:vyajena/chat/sticker_screens.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_sticker.dart';

final attach = find.byKey(const Key('attach-image'));
final newSticker = find.byKey(const Key('new-sticker'));
final savedStickerItem = find.byKey(const Key('attach-saved-sticker'));
final saveCutout = find.byKey(const Key('save-cutout-sticker'));

FakeCoreService group() => FakeCoreService(storedUser: bob)
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: bob, device: '03'),
  ];

/// Seeds the fake core's library with [count] saved stickers.
void seedLibrary(FakeCoreService core, int count) {
  for (var i = 0; i < count; i++) {
    core.savedLibrary.add((
      id: i + 1,
      width: 8,
      height: 8,
      webp: Uint8List.fromList(const [1, 2, 3, 4]),
    ));
  }
}

/// A transparent 24x24 WebP, the kind the core keeps.
final webp = base64Decode(
  'UklGRo4AAABXRUJQVlA4TIEAAAAvF8AFEEcwVgM+eooBoIGTHQABxNJ/C+CGMQSPA1E4sW'
  '1bbW5gAOwjI5OyrKysrGSYAElu77wfFEYQ0X8FbtsoPmZ4Bv4WOpt9P9TGJDlRkqdgKaZU'
  'ZuKhMQYqGjXQWCM14gzMrT1wsehmZ7/bX+a/y3+v+w/+/3z+N6BzkP/8IQAA',
);

void main() {
  // spec: app-ui/save-a-sticker
  testWidgets('Add to my stickers saves the cutout through the core', (
    tester,
  ) async {
    final core = group();
    final picker = FakePicker(FakeCoreService.blurPng);
    await openAppWithStickers(tester, core, picker, FakeSegmenter());

    await tap(tester, attach);
    await tap(tester, savedStickerItem);
    await tap(tester, newSticker);
    expect(find.byKey(const Key('sticker-preview-bar')), findsOneWidget);

    await tap(tester, saveCutout);
    // The app asked the core to save it and confirmed; the cutout stays in the
    // preview so it can still be sent.
    expect(core.calls, contains('saveStickerCutout'));
    expect(core.savedLibrary, hasLength(1));
    expect(find.text(savedStickerText), findsOneWidget);
    expect(find.byKey(const Key('sticker-preview-bar')), findsOneWidget);
  });

  // spec: app-ui/save-a-sticker
  testWidgets('a full library tells the user and saves nothing', (
    tester,
  ) async {
    final core = group();
    // Fill the library so the next save reports full.
    seedLibrary(core, 1);
    core.fails['saveStickerCutout'] = const CoreError(
      kind: CoreErrorKind.stickerLibraryFull,
      message: 'full',
    );
    final picker = FakePicker(FakeCoreService.blurPng);
    await openAppWithStickers(tester, core, picker, FakeSegmenter());

    await tap(tester, attach);
    await tap(tester, savedStickerItem);
    await tap(tester, newSticker);
    await tap(tester, saveCutout);

    expect(find.text(fullLibraryText), findsOneWidget);
    // Nothing new was stored (the seed stays, the save threw before adding).
    expect(core.savedLibrary, hasLength(1));
  });

  // spec: app-ui/save-a-sticker
  testWidgets('long-press a received image saves it to the library', (
    tester,
  ) async {
    final core = group();
    await openApp(tester, core);
    core.receiveSticker(akira);
    await settle(tester);

    await tester.longPress(find.byKey(const Key('image-bubble')));
    await settle(tester);
    await tap(tester, find.byKey(const Key('save-sticker')));

    expect(core.calls, contains('saveStickerFromMessage'));
    expect(core.savedLibrary, hasLength(1));
    expect(find.text('Saved to your stickers'), findsOneWidget);
  });

  // spec: app-ui/send-a-saved-sticker
  testWidgets('tap a saved sticker in the tray to send it', (tester) async {
    final core = group();
    seedLibrary(core, 1);
    final picker = FakePicker(FakeCoreService.blurPng);
    await openAppWithStickers(tester, core, picker, FakeSegmenter());

    await tap(tester, attach);
    await tap(tester, savedStickerItem);
    expect(find.byKey(const Key('sticker-tray')), findsOneWidget);

    await tap(tester, find.byKey(const Key('tray-sticker-1')));
    // The app sent it through send_saved_sticker as an ordinary image.
    expect(core.calls, contains('sendSavedSticker'));
    expect(
      core.messages.any((m) => m.body is ChatBody_Image && m.outgoing),
      isTrue,
    );
  });

  // spec: app-ui/send-a-saved-sticker
  testWidgets('the tray draws a saved sticker from its WebP bytes', (
    tester,
  ) async {
    final core = group()
      ..savedLibrary.add((id: 1, width: 24, height: 24, webp: webp));
    await tester.pumpWidget(
      MaterialApp(
        home: SavedStickerImage(library: CoreStickerLibrary(core), id: 1),
      ),
    );
    await tester.pump();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 200)),
    );
    await tester.pumpAndSettle();
    final drawn = tester.widget<RawImage>(find.byType(RawImage)).image;
    expect((drawn?.width, drawn?.height), (24, 24));
  });

  // spec: app-ui/send-a-saved-sticker
  testWidgets('there is one sticker entry, and an empty tray leads to New', (
    tester,
  ) async {
    final core = group();
    final picker = FakePicker(FakeCoreService.blurPng);
    await openAppWithStickers(tester, core, picker, FakeSegmenter());

    await tap(tester, attach);
    expect(find.textContaining('Sticker'), findsOneWidget);
    await tap(tester, savedStickerItem);

    expect(find.byKey(const Key('sticker-tray-empty')), findsOneWidget);
    expect(find.text(emptyTrayText), findsOneWidget);
    expect(newSticker, findsOneWidget);
    expect(core.calls, isNot(contains('sendSavedSticker')));
  });
}
