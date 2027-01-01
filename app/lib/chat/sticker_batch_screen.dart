// app-ui: Make several stickers at once. The review screen: the photos are cut
// out one after another, the user unticks bad results and saves the rest in one
// tap. The work itself is in sticker_batch.dart.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/errors.dart';
import '../app/page_bar.dart';
import 'picture_picker.dart' show PhotoReader;
import 'sticker_batch.dart';
import 'sticker_library.dart';
import 'sticker_plugins.dart';
import 'sticker_preview.dart';
import 'sticker_screens.dart';
import 'sticker_text.dart';

/// Opens the review screen on [photos] and returns what was saved there, in
/// words; null if the user left without saving.
Future<String?> reviewStickers(
  BuildContext context,
  List<PhotoReader> photos,
  Segmenter segmenter,
) async {
  final batch = StickerBatch(
    photos: photos,
    segmenter: segmenter,
    library: StickerLibraryScope.of(context),
  );
  await Navigator.of(context).push(
    MaterialPageRoute<void>(builder: (_) => StickerBatchScreen(batch: batch)),
  );
  return batch.saveTried ? savedSummary(batch) : null;
}

String _stickers(int count) => count == 1 ? '1 sticker' : '$count stickers';

/// What a save did, in one or more short sentences.
String savedSummary(StickerBatch batch) {
  final saved = batch.count(BatchState.saved);
  final there = batch.count(BatchState.duplicate);
  final noRoom = batch.noRoom;
  final unusable = batch.items
      .where((i) => i.state == BatchState.failed && i.thumb != null)
      .length;
  final error = batch.saveError;
  final left = batch.chosen.length - noRoom;
  return [
    'Saved ${_stickers(saved)}.',
    if (there > 0) '$there already in your stickers.',
    if (noRoom > 0) '$noRoom not saved: your sticker library is full.',
    if (unusable > 0) '$unusable could not be made into a sticker.',
    if (error != null)
      '$left not saved: ${errorText(error)}'
    else if (left > 0)
      '$left not saved yet.',
  ].join(' ');
}

class StickerBatchScreen extends StatefulWidget {
  const StickerBatchScreen({super.key, required this.batch});

  /// The photos to work on; this screen starts it and disposes of it.
  final StickerBatch batch;

  @override
  State<StickerBatchScreen> createState() => _StickerBatchScreenState();
}

class _StickerBatchScreenState extends State<StickerBatchScreen> {
  StickerBatch get _batch => widget.batch;

  @override
  void initState() {
    super.initState();
    unawaited(_batch.cut());
  }

  @override
  void dispose() {
    _batch.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final navigator = Navigator.of(context);
    final asked = _batch.chosen;
    await _batch.save();
    if (!mounted) return;
    final allSaved = asked.every(
      (item) =>
          item.state == BatchState.saved || item.state == BatchState.duplicate,
    );
    if (allSaved) navigator.pop();
  }

  Future<void> _write(BatchItem item) async {
    final thumb = item.thumb;
    if (thumb == null) return;
    final words = await editStickerText(
      context,
      preview: StickerThumbView(thumb: thumb),
      words: item.words,
    );
    if (words != null && mounted) _batch.write(item, words);
  }

  void _makeRoom() => Navigator.of(
    context,
  ).push(MaterialPageRoute<void>(builder: (_) => const StickerManageScreen()));

  /// Above the grid: how far the work is, or how it ended.
  Widget _status(BuildContext context) {
    final working = _batch.work != BatchWork.idle;
    final at = math.min(_batch.done + 1, _batch.total);
    final ready = _batch.count(BatchState.ready);
    final text = switch (_batch.work) {
      BatchWork.cutting => 'Cutting out $at of ${_batch.total}',
      BatchWork.saving => 'Saving $at of ${_batch.total}',
      BatchWork.idle when _batch.saveTried => savedSummary(_batch),
      BatchWork.idle when ready == 0 =>
        'No sticker could be made. Try photos with a clear subject.',
      BatchWork.idle => 'Untick the ones you do not want.',
    };
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Row(
              children: [
                Expanded(
                  child: Semantics(
                    liveRegion: !working,
                    child: Text(text, key: const Key('batch-status')),
                  ),
                ),
                if (working)
                  TextButton(
                    key: const Key('batch-stop'),
                    onPressed: _batch.stopping ? null : _batch.stop,
                    child: Text(_batch.stopping ? 'Stopping…' : 'Stop'),
                  )
                else if (_batch.noRoom > 0)
                  TextButton(
                    key: const Key('batch-make-room'),
                    onPressed: _makeRoom,
                    child: const Text('Make room'),
                  ),
              ],
            ),
          ),
          const SizedBox(height: 4),
          // It keeps its place when the work ends, so the grid stays put.
          SizedBox(
            height: 4,
            child: working
                ? LinearProgressIndicator(
                    value: _batch.done / _batch.total,
                    backgroundColor: context.arcade.card,
                  )
                : null,
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _batch,
    builder: (context, _) {
      final chosen = _batch.chosen.length;
      return PopScope(
        canPop: _batch.work != BatchWork.saving,
        child: Scaffold(
          key: const Key('sticker-batch'),
          appBar: pageBar(
            leading: CloseButton(
              key: const Key('batch-close'),
              onPressed: _batch.work == BatchWork.saving
                  ? null
                  : () => Navigator.of(context).pop(),
            ),
            title: const Text('New stickers'),
          ),
          body: SafeArea(
            top: false,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _status(context),
                Expanded(
                  child: GridView.builder(
                    padding: const EdgeInsets.all(16),
                    gridDelegate:
                        const SliverGridDelegateWithMaxCrossAxisExtent(
                          maxCrossAxisExtent: 160,
                          mainAxisSpacing: 12,
                          crossAxisSpacing: 12,
                        ),
                    itemCount: _batch.items.length,
                    itemBuilder: (context, index) => _BatchTile(
                      key: Key('batch-item-$index'),
                      item: _batch.items[index],
                      number: index + 1,
                      onTap: () => _batch.toggle(_batch.items[index]),
                      onWrite: _batch.work == BatchWork.saving
                          ? null
                          : () => _write(_batch.items[index]),
                    ),
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
                  child: FilledButton(
                    key: const Key('batch-save'),
                    onPressed: _batch.work == BatchWork.idle && chosen > 0
                        ? _save
                        : null,
                    child: Text(chosen == 0 ? 'Save' : 'Save $chosen'),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    },
  );
}

/// One photo on the review screen: its cutout with a tick, or what became of
/// it.
class _BatchTile extends StatelessWidget {
  const _BatchTile({
    super.key,
    required this.item,
    required this.number,
    required this.onTap,
    required this.onWrite,
  });

  final BatchItem item;
  final int number;
  final VoidCallback onTap;

  /// Opens the text of the sticker; null while that cannot change.
  final VoidCallback? onWrite;

  String? get _note => switch (item.state) {
    BatchState.waiting => 'Waiting',
    BatchState.cutting => null,
    BatchState.ready => item.noRoom ? 'No room' : null,
    BatchState.noSubject => 'No subject',
    BatchState.failed => 'Failed',
    BatchState.saved => 'Saved',
    BatchState.duplicate => 'Already saved',
  };

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final scheme = Theme.of(context).colorScheme;
    final ready = item.state == BatchState.ready;
    final thumb = item.thumb;
    final note = _note;
    final tile = Semantics(
      container: true,
      checked: ready ? item.ticked : null,
      enabled: ready ? true : null,
      label: [
        ready ? 'Sticker $number' : 'Photo $number',
        ?note,
        ?item.words?.words,
        if (item.state == BatchState.cutting) 'Cutting out',
      ].join(', '),
      excludeSemantics: true,
      onTap: ready ? onTap : null,
      child: InkWell(
        onTap: ready ? onTap : null,
        child: DecoratedBox(
          decoration: sketchBox(
            rough: t.rough,
            radius: t.radius,
            fill: t.glass,
            border: scheme.outline,
            seed: sketchSeed('batch-$number'),
          ),
          child: Stack(
            fit: StackFit.expand,
            children: [
              if (thumb != null)
                Padding(
                  padding: const EdgeInsets.all(6),
                  child: Opacity(
                    opacity: ready && !item.ticked ? 0.35 : 1,
                    child: Center(
                      child: AspectRatio(
                        aspectRatio: 1,
                        child: StickerWordsOver(
                          words: item.words,
                          child: StickerThumbView(thumb: thumb),
                        ),
                      ),
                    ),
                  ),
                ),
              if (item.state == BatchState.cutting)
                const Center(child: CircularProgressIndicator()),
              if (note != null)
                Align(
                  alignment: thumb == null
                      ? Alignment.center
                      : Alignment.bottomCenter,
                  child: Container(
                    color: thumb == null ? null : t.card,
                    margin: const EdgeInsets.all(6),
                    padding: const EdgeInsets.all(4),
                    child: Text(
                      note,
                      textAlign: TextAlign.center,
                      style: Theme.of(
                        context,
                      ).textTheme.bodySmall?.copyWith(color: t.text),
                    ),
                  ),
                ),
              if (ready)
                Positioned(
                  top: 2,
                  right: 2,
                  child: Container(
                    decoration: BoxDecoration(
                      color: t.card,
                      borderRadius: BorderRadius.circular(t.radius ?? 0),
                    ),
                    padding: const EdgeInsets.all(3),
                    child: Icon(
                      item.ticked
                          ? Icons.check_box
                          : Icons.check_box_outline_blank,
                      color: item.ticked ? scheme.primary : t.text,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
    if (!ready) return tile;
    return Stack(
      fit: StackFit.expand,
      children: [
        tile,
        Positioned(
          left: 0,
          top: 0,
          child: IconButton(
            key: Key('batch-text-$number'),
            tooltip: '${stickerTextLabel(item.words)}, sticker $number',
            onPressed: onWrite,
            icon: Container(
              color: t.card,
              padding: const EdgeInsets.all(3),
              child: Icon(Icons.title, color: t.text, size: 18),
            ),
          ),
        ),
      ],
    );
  }
}
