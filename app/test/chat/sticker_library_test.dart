// sticker-library: Saved sticker library. The device-local library seam, driven
// through its fake, with no core and no OS.
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/sticker_library.dart';
import 'package:vyajena/chat/sticker_plugins.dart' show Cutout;
import 'package:vyajena/core/core_service.dart' show StickerSource;

import '../support/fake_sticker_library.dart';

Cutout _cutout() => Cutout(
  source: StickerSource.iosVision,
  width: 4,
  height: 4,
  pixels: Uint8List(4 * 4 * 4),
);

void main() {
  group('sticker library', () {
    // spec: sticker-library/saved-sticker-library
    test('save lists most-recent first, delete removes', () async {
      final lib = FakeStickerLibrary();
      final first = await lib.saveCutout(_cutout());
      final second = await lib.saveCutout(_cutout());

      var saved = await lib.list();
      expect(saved.map((s) => s.id), [second, first]);

      await lib.delete(first);
      saved = await lib.list();
      expect(saved.map((s) => s.id), [second]);
    });

    // spec: sticker-library/saved-sticker-library
    test('a full library refuses a save', () async {
      final lib = FakeStickerLibrary(full: true);
      expect(
        () => lib.saveCutout(_cutout()),
        throwsA(
          isA<StickerSaveException>().having(
            (e) => e.reason,
            'reason',
            StickerSaveError.full,
          ),
        ),
      );
    });

    // spec: sticker-library/save-a-sticker
    test('saving a received message copies it in', () async {
      final lib = FakeStickerLibrary();
      final id = await lib.saveReceived(42);
      expect(lib.savedReceived, [42]);
      expect((await lib.list()).single.id, id);
    });

    // spec: sticker-library/a-saved-sticker-is-still-an-ordinary-image
    test('send routes a saved sticker to a chat', () async {
      final lib = FakeStickerLibrary();
      final id = await lib.saveCutout(_cutout());
      final messageId = await lib.send(id, chatId: 7);
      expect(lib.sent, [7]);
      expect(messageId, greaterThan(0));
    });

    // spec: sticker-library/saved-sticker-library
    test('reorder moves a sticker to the front', () async {
      final lib = FakeStickerLibrary();
      final a = await lib.saveCutout(_cutout());
      final b = await lib.saveCutout(_cutout());
      // Newest-first is [b, a]; put a in front.
      await lib.reorder([a, b]);
      expect((await lib.list()).map((s) => s.id), [a, b]);
    });
  });
}
