// app-ui: Make several stickers at once. The work behind the review screen:
// cut the photos out one at a time, then save the ticked ones through the
// library. It holds a small picture of each result and only so much of the
// full-size cutouts (design D2), and learns what was saved from the core's
// answers alone (design D3).
import 'package:flutter/foundation.dart';

import 'picture_picker.dart' show PhotoReader;
import 'sticker_library.dart';
import 'sticker_plugins.dart';
import 'sticker_preview.dart';
import 'sticker_text.dart';

/// How many photos the picker is asked for at most.
const maxStickerPhotos = 50;

/// How many bytes of full-size cutouts a batch holds.
const maxHeldCutoutBytes = 64 * 1024 * 1024;

enum BatchState {
  /// Not cut out yet, or not at all after a stop.
  waiting,
  cutting,

  /// Cut out and not saved.
  ready,
  noSubject,

  /// The photo could not be read or cut out, or the core could not use it.
  failed,
  saved,

  /// The library had this sticker already.
  duplicate,
}

/// One picked photo and what became of it.
class BatchItem {
  BatchItem(this._photo);

  final PhotoReader _photo;
  BatchState state = BatchState.waiting;

  /// Whether Save takes it, while it is [BatchState.ready].
  bool ticked = true;

  /// Whether the library had no room for it at the last save.
  bool noRoom = false;

  /// What the user wrote on it.
  StickerWords? words;

  StickerThumb? thumb;
  Cutout? _cutout;
}

enum BatchWork { idle, cutting, saving }

class StickerBatch extends ChangeNotifier {
  StickerBatch({
    required List<PhotoReader> photos,
    required this.segmenter,
    required this.library,
    this.heldBytes = maxHeldCutoutBytes,
  }) : items = [for (final photo in photos) BatchItem(photo)];

  final Segmenter segmenter;
  final StickerLibrary library;
  final int heldBytes;
  final List<BatchItem> items;

  BatchWork work = BatchWork.idle;

  /// How far the current work is, and out of how many.
  int done = 0;
  int total = 0;

  /// Whether a save has run, so the screen says what came of it.
  bool saveTried = false;

  /// What went wrong in the last save, other than a full library or a cutout
  /// the core could not use. The stickers it hit stay ready.
  Object? saveError;

  int _held = 0;
  bool _stop = false;
  bool _disposed = false;

  bool get stopping => _stop && work != BatchWork.idle;

  int count(BatchState state) => items.where((i) => i.state == state).length;

  List<BatchItem> get chosen => [
    for (final item in items)
      if (item.state == BatchState.ready && item.ticked) item,
  ];

  /// How many of [chosen] found the library full at the last save.
  int get noRoom => chosen.where((item) => item.noRoom).length;

  void toggle(BatchItem item) {
    if (item.state != BatchState.ready || work == BatchWork.saving) return;
    item.ticked = !item.ticked;
    notifyListeners();
  }

  /// Writes [words] on [item], or nothing when they are empty.
  void write(BatchItem item, StickerWords words) {
    if (item.state != BatchState.ready || work == BatchWork.saving) return;
    item.words = words.isEmpty ? null : words;
    notifyListeners();
  }

  /// Ends the current work after the photo in hand.
  void stop() {
    _stop = true;
    notifyListeners();
  }

  /// Cuts out every photo not cut out yet.
  Future<void> cut() => _each(
    BatchWork.cutting,
    [
      for (final item in items)
        if (item.state == BatchState.waiting) item,
    ],
    (item) async {
      item.state = BatchState.cutting;
      notifyListeners();
      final cutout = await _cutOut(item);
      if (_disposed || cutout == null) return;
      item
        ..thumb = StickerThumb(cutout)
        ..state = BatchState.ready;
      if (_held + cutout.pixels.length <= heldBytes) {
        item._cutout = cutout;
        _held += cutout.pixels.length;
      }
    },
  );

  /// Saves the ticked stickers, going on past one that cannot be saved.
  Future<void> save() async {
    if (work != BatchWork.idle) return;
    final chosen = this.chosen;
    if (chosen.isEmpty) return;
    saveTried = true;
    saveError = null;
    for (final item in chosen) {
      item.noRoom = false;
    }
    Set<int>? known;
    await _each(BatchWork.saving, chosen, (item) async {
      final cutout = item._cutout ?? await _cutOut(item);
      if (cutout == null) return;
      try {
        final before = known ??= {for (final s in await library.list()) s.id};
        final id = await library.saveCutout(
          cutout.withText(await item.words?.layer(stickerEdge)),
        );
        item.state = before.add(id) ? BatchState.saved : BatchState.duplicate;
        _release(item);
      } on StickerSaveException catch (error) {
        if (error.reason == StickerSaveError.full) {
          item.noRoom = true;
        } else {
          item.state = BatchState.failed;
          _release(item);
        }
      } on Object catch (error) {
        saveError = error;
      }
    });
  }

  /// The cutout of [item]'s photo, or null with its state saying why not.
  Future<Cutout?> _cutOut(BatchItem item) async {
    try {
      return await segmenter.cutout(await item._photo());
    } on SegmentException catch (error) {
      item.state = error.reason == SegmentError.noSubject
          ? BatchState.noSubject
          : BatchState.failed;
    }
    return null;
  }

  Future<void> _each(
    BatchWork kind,
    List<BatchItem> todo,
    Future<void> Function(BatchItem item) step,
  ) async {
    if (work != BatchWork.idle || todo.isEmpty) return;
    work = kind;
    done = 0;
    total = todo.length;
    _stop = false;
    notifyListeners();
    for (final item in todo) {
      if (_stop) break;
      try {
        await step(item);
      } on Object {
        item.state = BatchState.failed;
        _release(item);
      }
      if (_disposed) return;
      done++;
      notifyListeners();
    }
    work = BatchWork.idle;
    notifyListeners();
  }

  void _release(BatchItem item) {
    _held -= item._cutout?.pixels.length ?? 0;
    item._cutout = null;
  }

  @override
  void dispose() {
    _disposed = true;
    _stop = true;
    for (final item in items) {
      item.thumb?.dispose();
    }
    super.dispose();
  }
}
