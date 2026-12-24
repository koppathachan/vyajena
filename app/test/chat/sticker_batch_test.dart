// app-ui: Make several stickers at once. The work behind the review screen,
// without a screen: one cutout at a time, failures, stopping, what is held in
// memory, duplicates and a full library.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/picture_picker.dart';
import 'package:vyajena/chat/sticker_batch.dart';
import 'package:vyajena/chat/sticker_batch_screen.dart';

import '../support/fake_sticker.dart';
import '../support/fake_sticker_library.dart';

List<PhotoReader> photos(int count) => [
  for (var i = 0; i < count; i++) () async => Uint8List.fromList([i]),
];

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late FakeSegmenter segmenter;
  late FakeStickerLibrary library;
  setUp(() {
    segmenter = FakeSegmenter();
    library = FakeStickerLibrary();
  });

  StickerBatch batchOf(int count, {int heldBytes = maxHeldCutoutBytes}) {
    final batch = StickerBatch(
      photos: photos(count),
      segmenter: segmenter,
      library: library,
      heldBytes: heldBytes,
    );
    addTearDown(batch.dispose);
    return batch;
  }

  // spec: app-ui/make-several-stickers-at-once
  test('cuts one photo at a time and goes on past the bad ones', () async {
    segmenter.next.addAll([
      Outcome.cutout,
      Outcome.noSubject,
      Outcome.unsupported,
    ]);
    final batch = batchOf(4);
    await batch.cut();
    expect(segmenter.mostRunning, 1);
    expect(batch.items.map((i) => i.state), [
      BatchState.ready,
      BatchState.noSubject,
      BatchState.failed,
      BatchState.ready,
    ]);
    expect(batch.chosen, hasLength(2));
    expect(library.savesAsked, 0);
  });

  // spec: app-ui/make-several-stickers-at-once
  test('a photo that cannot be read does not stop the others', () async {
    final batch = StickerBatch(
      photos: [() async => throw StateError('gone'), ...photos(1)],
      segmenter: segmenter,
      library: library,
    );
    addTearDown(batch.dispose);
    await batch.cut();
    expect(batch.items.map((i) => i.state), [
      BatchState.failed,
      BatchState.ready,
    ]);
  });

  // spec: app-ui/make-several-stickers-at-once
  test('stop ends after the photo in hand and keeps what is done', () async {
    final gate = segmenter.gate = Completer();
    final batch = batchOf(3);
    final cutting = batch.cut();
    batch.stop();
    gate.complete();
    await cutting;
    expect(segmenter.cutouts, 1);
    expect(batch.chosen, hasLength(1));
    await batch.save();
    expect(library.stickers, hasLength(1));
  });

  // spec: app-ui/make-several-stickers-at-once
  test('leaving cuts nothing more and saves nothing', () async {
    final gate = segmenter.gate = Completer();
    final batch = StickerBatch(
      photos: photos(3),
      segmenter: segmenter,
      library: library,
    );
    final cutting = batch.cut();
    batch.dispose();
    gate.complete();
    await cutting;
    expect(segmenter.cutouts, 1);
    expect(library.savesAsked, 0);
  });

  // spec: app-ui/make-several-stickers-at-once
  test('only the ticked ones are saved', () async {
    final batch = batchOf(3);
    await batch.cut();
    batch.toggle(batch.items[1]);
    await batch.save();
    expect(library.savesAsked, 2);
    expect(batch.count(BatchState.saved), 2);
    expect(batch.items[1].state, BatchState.ready);
  });

  // spec: app-ui/make-several-stickers-at-once
  test('cutouts over the memory limit are made again on save', () async {
    // One 4 × 4 cutout is 64 bytes.
    final batch = batchOf(3, heldBytes: 64);
    await batch.cut();
    expect(segmenter.cutouts, 3);
    await batch.save();
    expect(segmenter.cutouts, 5);
    expect(library.stickers, hasLength(3));
  });

  // spec: app-ui/make-several-stickers-at-once
  test('a full library is told, and the rest can be saved later', () async {
    library = FakeStickerLibrary(cap: 2);
    final batch = batchOf(5);
    await batch.cut();
    await batch.save();
    expect(library.stickers, hasLength(2));
    expect(batch.noRoom, 3);
    expect(batch.chosen, hasLength(3));
    expect(
      savedSummary(batch),
      'Saved 2 stickers. 3 not saved: your sticker library is full.',
    );

    library.stickers.clear();
    batch.toggle(batch.chosen.first);
    await batch.save();
    expect(batch.count(BatchState.saved), 4);
    expect(savedSummary(batch), 'Saved 4 stickers.');
  });

  // spec: app-ui/make-several-stickers-at-once
  test('a sticker already there is not counted as saved', () async {
    final there = await library.saveImported(Uint8List.fromList([1]));
    final batch = batchOf(3);
    await batch.cut();
    library.duplicates.add(there);
    await batch.save();
    expect(batch.items.first.state, BatchState.duplicate);
    expect(
      savedSummary(batch),
      'Saved 2 stickers. 1 already in your stickers.',
    );
  });

  // spec: app-ui/make-several-stickers-at-once
  test('an unexpected error leaves that sticker to be saved again', () async {
    final batch = batchOf(2);
    await batch.cut();
    library.nextError = StateError('stopped');
    await batch.save();
    expect(batch.count(BatchState.saved), 1);
    expect(batch.chosen, hasLength(1));
    expect(savedSummary(batch), startsWith('Saved 1 sticker. 1 not saved: '));
    await batch.save();
    expect(batch.count(BatchState.saved), 2);
  });
}
