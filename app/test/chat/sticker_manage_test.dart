// app-ui: Manage your stickers, Import a sticker (sticker-library).
// The "Your stickers" management screen, driven through a FakeStickerLibrary in
// a StickerLibraryScope: list, delete, reorder, empty state, full-library
// message, and import from the picker (as-is or through the on-device cutout).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/picture_picker.dart';
import 'package:vyajena/chat/sticker_library.dart';
import 'package:vyajena/chat/sticker_plugins.dart';
import 'package:vyajena/chat/sticker_screens.dart';

import '../support/app.dart' show FakePicker, settle, tap;
import '../support/fake_sticker.dart';
import '../support/fake_sticker_library.dart';

/// Pumps the manage screen under a sticker-library scope (and the picker and
/// segmenter scopes it needs for import), with [library] as the fake store.
Future<void> pumpManage(
  WidgetTester tester,
  FakeStickerLibrary library, {
  PicturePicker? picker,
  Segmenter? segmenter,
}) async {
  await tester.pumpWidget(
    StickerLibraryScope(
      library: library,
      child: PicturePickerScope(
        picker: picker ?? FakePicker(),
        child: SegmenterScope(
          segmenter: segmenter ?? FakeSegmenter(),
          child: const MaterialApp(home: StickerManageScreen()),
        ),
      ),
    ),
  );
  await settle(tester);
}

Future<int> _seed(FakeStickerLibrary lib) => lib.saveImported(
  Uint8List.fromList(const [1, 2, 3, 4]),
);

void main() {
  // spec: app-ui/manage-your-stickers
  testWidgets('an empty library shows the empty state', (tester) async {
    await pumpManage(tester, FakeStickerLibrary());
    expect(find.byKey(const Key('sticker-manage-empty')), findsOneWidget);
  });

  // spec: app-ui/manage-your-stickers
  testWidgets('deleting a sticker removes it from the library', (tester) async {
    final lib = FakeStickerLibrary();
    final first = await _seed(lib);
    final second = await _seed(lib);
    await pumpManage(tester, lib);

    expect(find.byKey(Key('manage-sticker-$first')), findsOneWidget);
    await tap(tester, find.byKey(Key('delete-sticker-$second')));

    expect(lib.stickers.map((s) => s.id), [first]);
    expect(find.byKey(Key('manage-sticker-$second')), findsNothing);
  });

  // spec: app-ui/manage-your-stickers
  testWidgets('a full library shows the full message on import', (
    tester,
  ) async {
    final lib = FakeStickerLibrary(full: true);
    lib.stickers.add(
      SavedSticker(
        id: 9,
        width: 8,
        height: 8,
        thumbhash: Uint8List.fromList(const [0, 0, 0]),
        addedAt: DateTime.now(),
      ),
    );
    await pumpManage(
      tester,
      lib,
      picker: FakePicker(Uint8List.fromList(const [9, 9, 9, 9])),
    );

    await tap(tester, find.byKey(const Key('import-sticker')));
    await tap(tester, find.byKey(const Key('import-as-is')));

    expect(find.byKey(const Key('sticker-full')), findsOneWidget);
    expect(find.text(fullLibraryText), findsOneWidget);
  });

  // spec: app-ui/import-a-sticker
  testWidgets('import through the cutout saves the cutout result', (
    tester,
  ) async {
    final lib = FakeStickerLibrary();
    final segmenter = FakeSegmenter();
    await pumpManage(
      tester,
      lib,
      picker: FakePicker(Uint8List.fromList(const [5, 5, 5, 5])),
      segmenter: segmenter,
    );

    await tap(tester, find.byKey(const Key('import-sticker')));
    await tap(tester, find.byKey(const Key('import-cutout')));

    // The on-device cutout ran and the result was saved.
    expect(segmenter.cutouts, 1);
    expect(lib.stickers, hasLength(1));
    expect(find.text(stickerImportedText), findsOneWidget);
  });

  // spec: app-ui/import-a-sticker
  testWidgets('import as-is saves the image without the cutout', (
    tester,
  ) async {
    final lib = FakeStickerLibrary();
    final segmenter = FakeSegmenter();
    await pumpManage(
      tester,
      lib,
      picker: FakePicker(Uint8List.fromList(const [5, 5, 5, 5])),
      segmenter: segmenter,
    );

    await tap(tester, find.byKey(const Key('import-sticker')));
    await tap(tester, find.byKey(const Key('import-as-is')));

    expect(segmenter.cutouts, 0);
    expect(lib.stickers, hasLength(1));
  });

  // spec: app-ui/import-a-sticker
  testWidgets('without a cutout, import goes straight to the picker', (
    tester,
  ) async {
    final lib = FakeStickerLibrary();
    final picker = FakePicker(Uint8List.fromList(const [5, 5, 5, 5]));
    await pumpManage(
      tester,
      lib,
      picker: picker,
      segmenter: FakeSegmenter(supported: false),
    );

    await tap(tester, find.byKey(const Key('import-sticker')));
    expect(find.byKey(const Key('import-choice-sheet')), findsNothing);
    expect(picker.opened, 1);
    expect(lib.stickers, hasLength(1));
  });

  // spec: app-ui/manage-your-stickers
  testWidgets('dragging a sticker to the front reorders the library', (
    tester,
  ) async {
    final lib = FakeStickerLibrary();
    final first = await _seed(lib);
    final second = await _seed(lib);
    // Newest-first: [second, first].
    await pumpManage(tester, lib);
    expect(lib.stickers.map((s) => s.id), [second, first]);

    // Drag the older sticker (the bottom row) up above the newer one, to the
    // front. ReorderableListView starts the drag on a long-press, so hold, then
    // move up in steps past the first row before releasing.
    final handle = find.byKey(Key('manage-sticker-$first'));
    final gesture = await tester.startGesture(tester.getCenter(handle));
    await tester.pump(const Duration(milliseconds: 500));
    for (var i = 0; i < 6; i++) {
      await gesture.moveBy(const Offset(0, -40));
      await tester.pump(const Duration(milliseconds: 50));
    }
    await gesture.up();
    await tester.pumpAndSettle();

    expect(lib.stickers.map((s) => s.id), [first, second]);
  });

  // spec: app-ui/import-a-sticker
  testWidgets('a malformed image is reported and saves nothing', (
    tester,
  ) async {
    final lib = FakeStickerLibrary();
    // The fake treats empty bytes as a bad image.
    await pumpManage(tester, lib, picker: FakePicker(Uint8List(0)));

    await tap(tester, find.byKey(const Key('import-sticker')));
    await tap(tester, find.byKey(const Key('import-as-is')));

    expect(find.text(badStickerText), findsOneWidget);
    expect(lib.stickers, isEmpty);
  });
}
