// app-ui: Send a saved sticker, Manage your stickers, Import a sticker
// (sticker-library). The saved-sticker tray (reuse) and the "Your stickers"
// management screen, both driven through [StickerLibraryScope.of] so a widget
// test runs on a fake and never touches the core or the OS. A saved sticker is
// an ordinary image (sticker-library: A saved sticker is still an ordinary
// image), so sending one is just another image send — nothing here encodes,
// encrypts or uploads.
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/page_bar.dart';
import 'picture_picker.dart';
import 'sticker_library.dart';
import 'sticker_plugins.dart'
    show SegmentError, SegmentException, SegmenterScope;

const emptyTrayText =
    'No stickers yet.\nTap New to cut them out of your photos, '
    'one or many at a time.';
const emptyTrayNoCutoutText =
    'No stickers yet.\nThis device cannot cut out photos now. '
    'Save a sticker from a chat, or add a picture under Manage.';
const emptyLibraryText =
    'No saved stickers yet.\nAdd one from a photo or a chat.';
const fullLibraryText = 'Your sticker library is full. Delete one to add more.';
const savedStickerText = 'Added to your stickers';
const stickerImportedText = 'Imported to your stickers';
const badStickerText = 'That image could not be saved as a sticker';

/// One saved sticker's picture, from the core's device-local store. Shows a
/// neutral placeholder while the bytes load and if they cannot be decoded, so a
/// widget test on a fake (whose bytes are not a real image) never throws.
class SavedStickerImage extends StatelessWidget {
  const SavedStickerImage({super.key, required this.library, required this.id});

  final StickerLibrary library;
  final int id;

  @override
  Widget build(BuildContext context) => FutureBuilder<Uint8List>(
    future: library.image(id),
    builder: (context, snap) {
      final bytes = snap.data;
      if (bytes == null) return const _StickerPlaceholder();
      // A video sticker plays in the chat only (app-ui: Play a video sticker).
      return TickerMode(
        enabled: false,
        child: Image.memory(
          bytes,
          semanticLabel: library.textOn(bytes),
          excludeFromSemantics: library.textOn(bytes) == null,
          fit: BoxFit.contain,
          gaplessPlayback: true,
          errorBuilder: (_, _, _) => const _StickerPlaceholder(),
        ),
      );
    },
  );
}

class _StickerPlaceholder extends StatelessWidget {
  const _StickerPlaceholder();

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(
      color: Theme.of(context).colorScheme.surfaceContainerHighest,
      borderRadius: BorderRadius.circular(8),
    ),
    child: const AspectRatio(aspectRatio: 1, child: SizedBox.expand()),
  );
}

/// What the user chose in the sticker tray.
sealed class StickerTrayChoice {
  const StickerTrayChoice();
}

/// Send saved sticker [id].
class SendSticker extends StickerTrayChoice {
  const SendSticker(this.id);
  final int id;
}

/// Make new stickers from photos.
class MakeStickers extends StickerTrayChoice {
  const MakeStickers();
}

/// Make a sticker from a clip.
class MakeVideoSticker extends StickerTrayChoice {
  const MakeVideoSticker();
}

/// Opens the sticker tray, a bottom sheet of the saved stickers, most-recent
/// first, under "New" where the device [canMake] stickers, "From a video" where
/// it [canMakeVideo], and [note], a line about what was just saved. Returns what the
/// user chose, or null for nothing. Reads the library from
/// [StickerLibraryScope.of], so a widget test runs on a fake (app-ui: Send a
/// saved sticker).
Future<StickerTrayChoice?> showStickerTray(
  BuildContext context, {
  required bool canMake,
  bool canMakeVideo = false,
  String? note,
}) {
  final library = StickerLibraryScope.of(context);
  final navigator = Navigator.of(context);
  return showModalBottomSheet<StickerTrayChoice>(
    context: context,
    isScrollControlled: true,
    builder: (sheet) => _StickerTray(
      library: library,
      canMake: canMake,
      canMakeVideo: canMakeVideo,
      note: note,
      onManage: () {
        Navigator.of(sheet).pop();
        navigator.push(
          MaterialPageRoute<void>(builder: (_) => const StickerManageScreen()),
        );
      },
    ),
  );
}

class _StickerTray extends StatefulWidget {
  const _StickerTray({
    required this.library,
    required this.canMake,
    required this.canMakeVideo,
    required this.note,
    required this.onManage,
  });

  final StickerLibrary library;
  final bool canMake;
  final bool canMakeVideo;
  final String? note;
  final VoidCallback onManage;

  @override
  State<_StickerTray> createState() => _StickerTrayState();
}

class _StickerTrayState extends State<_StickerTray> {
  late final Future<List<SavedSticker>> _stickers = widget.library.list();

  @override
  Widget build(BuildContext context) => SafeArea(
    child: Padding(
      key: const Key('sticker-tray'),
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  'Stickers',
                  style: Theme.of(context).textTheme.titleMedium,
                ),
              ),
              TextButton.icon(
                key: const Key('manage-stickers'),
                onPressed: widget.onManage,
                icon: const Icon(Icons.tune),
                label: const Text('Manage'),
              ),
            ],
          ),
          if (widget.canMake)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: FilledButton.icon(
                key: const Key('new-sticker'),
                onPressed: () =>
                    Navigator.of(context).pop(const MakeStickers()),
                icon: const Icon(Icons.add_photo_alternate_outlined),
                label: const Text('New'),
              ),
            ),
          if (widget.canMakeVideo)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: OutlinedButton.icon(
                key: const Key('new-video-sticker'),
                onPressed: () =>
                    Navigator.of(context).pop(const MakeVideoSticker()),
                icon: const Icon(Icons.video_library_outlined),
                label: const Text('From a video'),
              ),
            ),
          if (widget.note case final note?)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: Semantics(
                liveRegion: true,
                child: Text(note, key: const Key('sticker-tray-note')),
              ),
            ),
          const SizedBox(height: 12),
          Flexible(
            child: FutureBuilder<List<SavedSticker>>(
              future: _stickers,
              builder: (context, snap) {
                final stickers = snap.data;
                if (stickers == null) {
                  return const Padding(
                    padding: EdgeInsets.all(24),
                    child: Center(
                      heightFactor: 1,
                      child: CircularProgressIndicator(),
                    ),
                  );
                }
                if (stickers.isEmpty) {
                  return SingleChildScrollView(
                    key: const Key('sticker-tray-empty'),
                    padding: const EdgeInsets.symmetric(vertical: 24),
                    child: Text(
                      widget.canMake ? emptyTrayText : emptyTrayNoCutoutText,
                      textAlign: TextAlign.center,
                    ),
                  );
                }
                return ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 280),
                  child: GridView.count(
                    crossAxisCount: 4,
                    shrinkWrap: true,
                    mainAxisSpacing: 8,
                    crossAxisSpacing: 8,
                    children: [
                      for (final (index, sticker) in stickers.indexed)
                        Semantics(
                          button: true,
                          label: 'Send sticker ${index + 1}',
                          child: InkWell(
                            key: Key('tray-sticker-${sticker.id}'),
                            onTap: () => Navigator.of(
                              context,
                            ).pop(SendSticker(sticker.id)),
                            child: SavedStickerImage(
                              library: widget.library,
                              id: sticker.id,
                            ),
                          ),
                        ),
                    ],
                  ),
                );
              },
            ),
          ),
        ],
      ),
    ),
  );
}

/// The "Your stickers" management screen: list the saved stickers (most-recent
/// first), delete and reorder them, and import one from the phone — all through
/// [StickerLibraryScope.of] (app-ui: Manage your stickers, Import a
/// sticker). Deleting removes a sticker from the library only; messages already
/// sent are untouched (the core keeps no link back).
class StickerManageScreen extends StatefulWidget {
  const StickerManageScreen({super.key});

  @override
  State<StickerManageScreen> createState() => _StickerManageScreenState();
}

class _StickerManageScreenState extends State<StickerManageScreen> {
  late StickerLibrary _library;
  List<SavedSticker> _stickers = const [];
  bool _loading = true;
  bool _full = false;
  bool _importing = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _library = StickerLibraryScope.of(context);
    _reload();
  }

  Future<void> _reload() async {
    final stickers = await _library.list();
    if (mounted) {
      setState(() {
        _stickers = stickers;
        _loading = false;
      });
    }
  }

  Future<void> _delete(int id) async {
    await _library.delete(id);
    if (mounted) setState(() => _full = false);
    await _reload();
  }

  /// [ReorderableListView.onReorderItem] already adjusts [newIndex] for the
  /// item removed at [oldIndex], so no off-by-one correction is needed here.
  Future<void> _reorder(int oldIndex, int newIndex) async {
    final order = [..._stickers];
    final moved = order.removeAt(oldIndex);
    order.insert(newIndex, moved);
    setState(() => _stickers = order);
    await _library.reorder([for (final s in order) s.id]);
  }

  /// Import a photo as a sticker: pick one, run the on-device cutout if the
  /// device has one and the user wants it,
  /// then ask the core to save it. A full library or an unusable image is
  /// reported and nothing is saved (app-ui: Import a sticker).
  Future<void> _import() async {
    if (_importing) return;
    final messenger = ScaffoldMessenger.of(context);
    final picker = PicturePickerScope.of(context);
    final segmenter = SegmenterScope.of(context);
    final canCutOut = await segmenter.available();
    if (!mounted) return;
    final cutOut = !canCutOut
        ? false
        : await showModalBottomSheet<bool>(
      context: context,
      builder: (sheet) => SafeArea(
        child: Column(
          key: const Key('import-choice-sheet'),
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              key: const Key('import-cutout'),
              leading: const Icon(Icons.auto_awesome_outlined),
              title: const Text('Cut the subject out'),
              onTap: () => Navigator.of(sheet).pop(true),
            ),
            ListTile(
              key: const Key('import-as-is'),
              leading: const Icon(Icons.image_outlined),
              title: const Text('Keep the whole image'),
              onTap: () => Navigator.of(sheet).pop(false),
            ),
          ],
        ),
      ),
    );
    if (cutOut == null) return;
    setState(() => _importing = true);
    try {
      final photo = await picker.pick();
      if (photo == null) return;
      if (cutOut) {
        final cutout = await segmenter.cutout(photo);
        await _library.saveCutout(cutout);
      } else {
        await _library.saveImported(photo);
      }
      if (mounted) setState(() => _full = false);
      messenger.showSnackBar(
        const SnackBar(content: Text(stickerImportedText)),
      );
      await _reload();
    } on StickerSaveException catch (e) {
      if (!mounted) return;
      if (e.reason == StickerSaveError.full) {
        setState(() => _full = true);
      } else {
        messenger.showSnackBar(const SnackBar(content: Text(badStickerText)));
      }
    } on SegmentException catch (e) {
      if (!mounted) return;
      final text = e.reason == SegmentError.unsupported
          ? 'Cutouts are not available on this device'
          : 'No subject found in that photo';
      messenger.showSnackBar(SnackBar(content: Text(text)));
    } finally {
      if (mounted) setState(() => _importing = false);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    key: const Key('sticker-manage'),
    appBar: pageBar(
      title: const Text('Your stickers'),
      actions: [
        IconButton(
          key: const Key('import-sticker'),
          tooltip: 'Import a sticker',
          onPressed: _importing ? null : _import,
          icon: const Icon(Icons.add_photo_alternate_outlined),
        ),
      ],
    ),
    body: _loading
        ? const Center(child: CircularProgressIndicator())
        : Column(
            children: [
              if (_full)
                Container(
                  key: const Key('sticker-full'),
                  width: double.infinity,
                  color: Theme.of(context).colorScheme.errorContainer,
                  padding: const EdgeInsets.all(12),
                  child: Text(
                    fullLibraryText,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.onErrorContainer,
                    ),
                  ),
                ),
              Expanded(
                child: _stickers.isEmpty
                    ? const Center(
                        child: Padding(
                          key: Key('sticker-manage-empty'),
                          padding: EdgeInsets.all(24),
                          child: Text(
                            emptyLibraryText,
                            textAlign: TextAlign.center,
                          ),
                        ),
                      )
                    : ReorderableListView(
                        onReorderItem: _reorder,
                        padding: const EdgeInsets.all(12),
                        children: [
                          for (final sticker in _stickers)
                            ListTile(
                              key: Key('manage-sticker-${sticker.id}'),
                              leading: SizedBox(
                                width: 48,
                                height: 48,
                                child: SavedStickerImage(
                                  library: _library,
                                  id: sticker.id,
                                ),
                              ),
                              title: Text('${sticker.width}×${sticker.height}'),
                              trailing: IconButton(
                                key: Key('delete-sticker-${sticker.id}'),
                                tooltip: 'Delete',
                                icon: const Icon(Icons.delete_outline),
                                onPressed: () => _delete(sticker.id),
                              ),
                            ),
                        ],
                      ),
              ),
            ],
          ),
  );
}
