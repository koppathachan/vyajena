// app-ui: Make several stickers at once. From "New" in the tray over the review
// screen and back, on the fake core.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/sticker_batch.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_sticker.dart';

final screen = find.byKey(const Key('sticker-batch'));
final save = find.byKey(const Key('batch-save'));

Future<({FakeCoreService core, FakePicker picker})> openReview(
  WidgetTester tester,
  FakeSegmenter segmenter, {
  int photos = 4,
}) async {
  final core = FakeCoreService(storedUser: bob)
    ..memberDevices = const [
      MemberDevice(user: akira, device: '01'),
      MemberDevice(user: bob, device: '03'),
    ];
  final picker = FakePicker()
    ..many = [
      for (var i = 0; i < photos; i++) Uint8List.fromList([i]),
    ];
  await openAppWithStickers(tester, core, picker, segmenter);
  await tap(tester, find.byKey(const Key('attach-image')));
  await tap(tester, find.byKey(const Key('attach-saved-sticker')));
  await tap(tester, find.byKey(const Key('new-sticker')));
  return (core: core, picker: picker);
}

void main() {
  // spec: app-ui/make-several-stickers-at-once
  testWidgets('several photos: untick one, save the rest, see them in the '
      'tray', (tester) async {
    final semantics = tester.ensureSemantics();
    final segmenter = FakeSegmenter()
      ..next.addAll([Outcome.cutout, Outcome.noSubject]);
    final (:core, :picker) = await openReview(tester, segmenter);
    expect(screen, findsOneWidget);
    expect(picker.askedLimit, maxStickerPhotos);
    expect(find.text('No subject'), findsOneWidget);
    expect(find.text('Save 3'), findsOneWidget);
    expect(find.bySemanticsLabel('Photo 2, No subject'), findsOneWidget);
    expect(
      tester.getSemantics(find.bySemanticsLabel('Sticker 1')),
      isSemantics(
        hasCheckedState: true,
        isChecked: true,
        isEnabled: true,
        hasTapAction: true,
      ),
    );

    await tap(tester, find.byKey(const Key('batch-item-0')));
    expect(find.text('Save 2'), findsOneWidget);
    expect(core.savedLibrary, isEmpty);

    await tap(tester, save);
    expect(core.savedLibrary, hasLength(2));
    expect(screen, findsNothing);
    expect(picker.discarded, 1);
    expect(
      find.descendant(
        of: find.byKey(const Key('sticker-tray')),
        matching: find.text('Saved 2 stickers.'),
      ),
      findsOneWidget,
    );
    expect(find.byKey(const Key('tray-sticker-1')), findsOneWidget);
    semantics.dispose();
  });

  // spec: app-ui/make-several-stickers-at-once
  testWidgets('progress shows, and Stop keeps what is done', (tester) async {
    final gate = Completer<void>();
    final segmenter = FakeSegmenter()..gate = gate;
    await openReview(tester, segmenter);
    expect(find.text('Cutting out 1 of 4'), findsOneWidget);
    expect(tester.widget<FilledButton>(save).onPressed, isNull);

    await tap(tester, find.byKey(const Key('batch-stop')));
    gate.complete();
    await settle(tester);
    expect(segmenter.cutouts, 1);
    expect(find.text('Save 1'), findsOneWidget);
    expect(find.text('Waiting'), findsNWidgets(3));
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('each sticker can have its own text', (tester) async {
    final (:core, picker: _) = await openReview(
      tester,
      FakeSegmenter(),
      photos: 3,
    );
    final field = find.byKey(const Key('sticker-text-field'));
    Future<void> write(int number, String text) async {
      await tap(tester, find.byKey(Key('batch-text-$number')));
      await tester.enterText(field, text);
      await tap(tester, find.byKey(const Key('sticker-text-done')));
    }

    await write(1, 'One');
    await write(3, 'Three');
    await write(1, '');
    expect(find.byTooltip('Add text, sticker 1'), findsOneWidget);
    expect(find.byTooltip('Change text, sticker 3'), findsOneWidget);
    expect(find.text('Save 3'), findsOneWidget, reason: 'the ticks stay');

    await tester.tap(save);
    for (var i = 0; i < 3; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await settle(tester);
    }
    expect(
      core.stickerTexts.map((t) => t?.words),
      unorderedEquals([null, null, 'Three']),
    );
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  testWidgets('a single photo is discarded once it is cut out', (tester) async {
    final (core: _, :picker) = await openReview(
      tester,
      FakeSegmenter(),
      photos: 1,
    );
    expect(screen, findsNothing);
    expect(picker.discarded, 1);
  });

  // spec: app-ui/make-several-stickers-at-once
  // spec: app-ui/no-unencrypted-copy-is-left-behind
  testWidgets('closing saves nothing and discards the photos', (tester) async {
    final (:core, :picker) = await openReview(tester, FakeSegmenter());
    expect(picker.discarded, 0);
    await tap(tester, find.byKey(const Key('batch-close')));
    expect(screen, findsNothing);
    expect(picker.discarded, 1);
    expect(core.savedLibrary, isEmpty);
    expect(find.byKey(const Key('sticker-tray')), findsNothing);
  });

  // spec: app-ui/make-several-stickers-at-once
  testWidgets('a full library keeps the screen open and offers to make room', (
    tester,
  ) async {
    final (:core, picker: _) = await openReview(tester, FakeSegmenter());
    core.fails['saveStickerCutout'] = const CoreError(
      kind: CoreErrorKind.stickerLibraryFull,
      message: 'full',
    );
    await tap(tester, save);
    expect(screen, findsOneWidget);
    expect(find.textContaining('your sticker library is full'), findsOneWidget);
    expect(find.text('No room'), findsWidgets);

    await tap(tester, find.byKey(const Key('batch-make-room')));
    expect(find.byKey(const Key('sticker-manage')), findsOneWidget);
  });

  // spec: app-ui/make-several-stickers-at-once
  testWidgets('nothing to save when no photo has a subject', (tester) async {
    await openReview(tester, FakeSegmenter(result: Outcome.noSubject));
    expect(find.textContaining('No sticker could be made'), findsOneWidget);
    expect(tester.widget<FilledButton>(save).onPressed, isNull);
  });
}
