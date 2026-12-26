// A StickerLibrary for widget tests (sticker-library): no core, no OS. An
// in-memory list of saved stickers that records what the screens asked, so a
// test can drive save / send / delete / reorder without touching the device.
import 'dart:typed_data';

import 'package:vyajena/chat/sticker_library.dart';
import 'package:vyajena/chat/sticker_plugins.dart' show Cutout;
import 'package:vyajena/chat/video_plugins.dart' show ClipFrames;

/// The sticker library, faked. Starts empty; a test can seed it, and can make
/// the next save report a full library.
class FakeStickerLibrary extends StickerLibrary {
  FakeStickerLibrary({this.full = false, this.cap = 200});

  /// The saved stickers, most-recent first (index 0 is the front of the tray).
  final List<SavedSticker> stickers = [];

  /// When true, the next save throws [StickerSaveError.full].
  bool full;

  /// The library cap this fake enforces (sticker-library: Saved sticker library).
  final int cap;

  /// chatId of each [send], in order, so a test can assert where a sticker went.
  final List<int> sent = [];

  /// Message ids passed to [saveReceived], in order.
  final List<int> savedReceived = [];

  var _nextId = 1;
  var _nextMessageId = 1000;

  @override
  Future<List<SavedSticker>> list() async => List.unmodifiable(stickers);

  @override
  Future<Uint8List> image(int id) async {
    if (!stickers.any((s) => s.id == id)) {
      throw StateError('no saved sticker $id');
    }
    return Uint8List.fromList(const [1, 2, 3, 4]);
  }

  /// How many cutouts were handed over to save.
  int savesAsked = 0;

  /// Ids the next cutout saves return without adding anything, as for stickers
  /// the library already has.
  final List<int> duplicates = [];

  /// Thrown by the next cutout save.
  Object? nextError;

  @override
  Future<int> saveCutout(Cutout cutout) async {
    savesAsked++;
    final error = nextError;
    nextError = null;
    if (error != null) throw error;
    if (duplicates.isNotEmpty) return duplicates.removeAt(0);
    return _add(width: cutout.width, height: cutout.height);
  }

  @override
  Future<int> saveVideo(ClipFrames frames) =>
      _add(width: frames.edge, height: frames.edge);

  @override
  Future<int> saveReceived(int messageId) {
    savedReceived.add(messageId);
    return _add(width: 8, height: 8);
  }

  @override
  Future<int> saveImported(Uint8List image) {
    if (image.isEmpty) {
      throw const StickerSaveException(StickerSaveError.badImage);
    }
    return _add(width: 8, height: 8);
  }

  @override
  Future<int> send(int id, {int chatId = 0}) async {
    if (!stickers.any((s) => s.id == id)) {
      throw StateError('no saved sticker $id');
    }
    sent.add(chatId);
    return _nextMessageId++;
  }

  @override
  Future<void> delete(int id) async {
    stickers.removeWhere((s) => s.id == id);
  }

  @override
  Future<void> reorder(List<int> orderedIds) async {
    stickers.sort(
      (a, b) => orderedIds.indexOf(a.id).compareTo(orderedIds.indexOf(b.id)),
    );
  }

  Future<int> _add({required int width, required int height}) async {
    if (full || stickers.length >= cap) {
      throw const StickerSaveException(StickerSaveError.full);
    }
    final id = _nextId++;
    stickers.insert(
      0,
      SavedSticker(
        id: id,
        width: width,
        height: height,
        thumbhash: Uint8List.fromList(const [0, 0, 0]),
        addedAt: DateTime.now(),
      ),
    );
    return id;
  }
}
