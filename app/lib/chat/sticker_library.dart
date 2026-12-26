// app-ui: Save a sticker, Send a saved sticker, Manage your stickers, Import or
// export a sticker (sticker-library). A personal, device-local library of
// stickers built on top of the shipped photo-sticker cutout. A saved sticker is
// an ordinary transparent Image (sticker-library: A saved sticker is still an
// ordinary image), so sending one reuses the image path and nothing here
// encodes, encrypts or uploads — the core owns the device-local store and the
// bytes (sticker-library: Saved sticker library; client-runtime: Saved sticker
// store).
//
// This is the one door the sticker screens use; widget tests give them a fake
// (test/support/fake_sticker_library.dart) through [StickerLibraryScope], so no
// test touches the core or the OS.
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../core/core_service.dart';
import 'sticker_plugins.dart' show Cutout;
import 'video_plugins.dart' show ClipFrames;

/// One saved sticker, as the library lists it for display: the core holds the
/// encoded transparent WebP; the app shows a thumbnail and keeps only the id.
class SavedSticker {
  const SavedSticker({
    required this.id,
    required this.width,
    required this.height,
    required this.thumbhash,
    required this.addedAt,
  });

  /// The library id (distinct from a message's local id), stable across sends.
  final int id;

  /// Pixel width of the saved sticker.
  final int width;

  /// Pixel height of the saved sticker.
  final int height;

  /// The ThumbHash for a quick blurred placeholder while the full sticker loads.
  final Uint8List thumbhash;

  /// When it was added, for the most-recent-first order.
  final DateTime addedAt;
}

/// Raised when a save cannot be stored, so the app can tell the user
/// (sticker-library: Saved sticker library — "The library is full").
enum StickerSaveError {
  /// The library is at the `protocol/` count or total-bytes cap.
  full,

  /// The bytes were not a usable image (malformed or oversized on import).
  badImage,
}

/// Thrown by a [StickerLibrary] when a save cannot be stored.
class StickerSaveException implements Exception {
  const StickerSaveException(this.reason);
  final StickerSaveError reason;
}

/// The device-local sticker library, behind one interface so the screens never
/// talk to the core directly. Every method goes through the core, which owns the
/// bytes and the store; the app only shows thumbnails and asks to save, list,
/// send and delete (sticker-library: Saved sticker library).
abstract class StickerLibrary {
  const StickerLibrary();

  /// The saved stickers, most-recent first.
  Future<List<SavedSticker>> list();

  /// The full transparent-WebP bytes of saved sticker [id], from the core's
  /// device-local store, for display and for export through the OS.
  Future<Uint8List> image(int id);

  /// The text drawn into the sticker [webp], for reading aloud, or null.
  String? textOn(Uint8List webp) => null;

  /// Saves a fresh cutout to the library and returns its library id. Throws
  /// [StickerSaveException] with [StickerSaveError.full] when the cap is hit.
  Future<int> saveCutout(Cutout cutout);

  /// Saves a video sticker made of [frames] and returns its library id. Throws
  /// as [saveCutout] does.
  Future<int> saveVideo(ClipFrames frames);

  /// Saves a copy of the received image message [messageId] to the library and
  /// returns its library id, so the saved sticker survives the message's expiry
  /// or deletion (sticker-library: The library stays on the device).
  Future<int> saveReceived(int messageId);

  /// Saves an image imported from the phone (already-encoded bytes, not run
  /// through the cutout) to the library and returns its library id. Throws
  /// [StickerSaveException] with [StickerSaveError.badImage] for unusable bytes.
  Future<int> saveImported(Uint8List image);

  /// Sends saved sticker [id] into chat [chatId] as an ordinary image, with no
  /// re-cutout and no re-encode (sticker-library: A saved sticker is still an
  /// ordinary image); returns the new message's local id.
  Future<int> send(int id, {int chatId});

  /// Removes saved sticker [id] from the library only; messages already sent are
  /// unaffected.
  Future<void> delete(int id);

  /// Reorders the library to the given ids, most-recent/front first.
  Future<void> reorder(List<int> orderedIds);
}

/// The real [StickerLibrary], backed by the core through [CoreService]. It maps
/// the core's [SavedStickerView] to [SavedSticker] and the core's save errors to
/// [StickerSaveException]; it adds no logic of its own — the core owns the
/// device-local store, the bytes and the cap.
class CoreStickerLibrary extends StickerLibrary {
  const CoreStickerLibrary(this._core);

  final CoreService _core;

  @override
  Future<List<SavedSticker>> list() async {
    final views = await _core.savedStickers();
    return [
      for (final v in views)
        SavedSticker(
          id: v.id,
          width: v.width,
          height: v.height,
          thumbhash: v.thumbhash,
          addedAt: DateTime.fromMillisecondsSinceEpoch(v.addedAtMs),
        ),
    ];
  }

  @override
  Future<Uint8List> image(int id) => _core.savedStickerImage(id);

  @override
  String? textOn(Uint8List webp) => _core.stickerText(webp);

  @override
  Future<int> saveCutout(Cutout cutout) => _saving(
    () => _core.saveStickerCutout(
      cutout.pixels,
      source: cutout.source,
      width: cutout.width,
      height: cutout.height,
      text: cutout.text,
    ),
  );

  @override
  Future<int> saveVideo(ClipFrames frames) => _saving(
    () => _core.saveVideoSticker(
      frames.rgba,
      edge: frames.edge,
      text: frames.text,
      sound: frames.sound,
    ),
  );

  @override
  Future<int> saveReceived(int messageId) =>
      _saving(() => _core.saveStickerFromMessage(messageId));

  @override
  Future<int> saveImported(Uint8List image) =>
      _saving(() => _core.saveStickerImported(image));

  @override
  Future<int> send(int id, {int chatId = 0}) =>
      _core.sendSavedSticker(id, chatId: chatId);

  @override
  Future<void> delete(int id) => _core.deleteSavedSticker(id);

  @override
  Future<void> reorder(List<int> orderedIds) =>
      _core.reorderSavedStickers(orderedIds);

  /// Runs a save and turns the core's save errors into a [StickerSaveException]:
  /// a full library, or bytes the core could not use as an image.
  static Future<int> _saving(Future<int> Function() save) async {
    try {
      return await save();
    } on CoreError catch (e) {
      switch (e.kind) {
        case CoreErrorKind.stickerLibraryFull:
          throw const StickerSaveException(StickerSaveError.full);
        case CoreErrorKind.imageUnsupported:
        case CoreErrorKind.imageTooLarge:
          throw const StickerSaveException(StickerSaveError.badImage);
        default:
          rethrow;
      }
    }
  }
}

/// Offers a [StickerLibrary] to every screen below it, so a widget test can give
/// the app a [StickerLibrary] fake without threading it through the screens. The
/// app wraps its root in a scope holding the core-backed library.
class StickerLibraryScope extends InheritedWidget {
  const StickerLibraryScope({
    super.key,
    required this.library,
    required super.child,
  });

  final StickerLibrary library;

  /// The library in scope. The app always wraps its root in a
  /// [StickerLibraryScope]; a missing one is a wiring bug, so this throws rather
  /// than silently doing nothing.
  static StickerLibrary of(BuildContext context) {
    final scope = context
        .dependOnInheritedWidgetOfExactType<StickerLibraryScope>();
    assert(scope != null, 'No StickerLibraryScope in the widget tree');
    return scope!.library;
  }

  /// The library in scope, or null when there is none — so a screen can hide a
  /// sticker affordance (a widget test or a platform without the library) rather
  /// than throw.
  static StickerLibrary? maybeOf(BuildContext context) => context
      .dependOnInheritedWidgetOfExactType<StickerLibraryScope>()
      ?.library;

  @override
  bool updateShouldNotify(StickerLibraryScope old) => library != old.library;
}
