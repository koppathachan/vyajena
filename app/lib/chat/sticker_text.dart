// app-ui: Add text to a sticker. The editor for the one text a sticker can have, and
// the drawing of it. The app lays the text out, since Flutter shapes Malayalam and
// emoji; the core draws the finished layer over the picture and encodes it
// (photo-sticker: Text drawn into a sticker).
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:flutter/services.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/tokens.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// The longest side a sticker is drawn at in the chat (app-ui: Sticker size in the
/// chat). Text is laid out on a square of this side, so its sizes are those seen.
const stickerSide = 180.0;

/// The longest side of a new sticker's file (protocol::photo_sticker::MAX_EDGE).
const stickerEdge = 512;

/// The most characters of the text (protocol::photo_sticker::MAX_TEXT_CHARS).
const stickerTextChars = 60;

const _maxLines = 3;

enum StickerTextSize {
  small('Small', 16),
  medium('Medium', 24),
  large('Large', 40);

  const StickerTextSize(this.label, this.points);

  final String label;
  final double points;
}

enum StickerTextColor {
  white('White', Color(0xFFFFFFFF)),
  yellow('Yellow', Color(0xFFFFD93B)),
  red('Red', Color(0xFFE5352B)),
  green('Green', Color(0xFF3DDC5B)),
  blue('Blue', Color(0xFF2456E6)),
  black('Black', Color(0xFF111111));

  const StickerTextColor(this.label, this.color);

  final String label;
  final Color color;

  Color get outline => switch (this) {
    white || yellow || green => const Color(0xFF111111),
    red || blue || black => const Color(0xFFFFFFFF),
  };
}

/// One text on a sticker: what it says and how it looks.
@immutable
class StickerWords {
  const StickerWords(
    this.words, {
    this.size = StickerTextSize.medium,
    this.color = StickerTextColor.white,
    this.centre = const Offset(0.5, 1),
  });

  final String words;
  final StickerTextSize size;
  final StickerTextColor color;

  /// Where its middle should be on the square, 0 to 1 each way. It is drawn as near
  /// to that as the square's edges let it.
  final Offset centre;

  bool get isEmpty => words.trim().isEmpty;

  StickerWords copyWith({
    String? words,
    StickerTextSize? size,
    StickerTextColor? color,
    Offset? centre,
  }) => StickerWords(
    words ?? this.words,
    size: size ?? this.size,
    color: color ?? this.color,
    centre: centre ?? this.centre,
  );

  double get _outline => size.points * 0.24;

  /// The room for the outline, and for letters that reach out of their box.
  double get _margin => _outline / 2 + 3;

  TextPainter _laidOut([Paint? stroke]) => TextPainter(
    text: TextSpan(
      text: words.trim(),
      style: TextStyle(
        fontFamily: ballTextFont,
        fontWeight: FontWeight.w500,
        fontSize: size.points,
        height: 1.1,
        color: stroke == null ? color.color : null,
        foreground: stroke,
      ),
    ),
    textAlign: TextAlign.center,
    textDirection: TextDirection.ltr,
  )..layout(maxWidth: stickerSide - 2 * _margin);

  /// Whether all of it shows, in at most three lines. Only the small size may break a
  /// word.
  bool get fits {
    final text = _laidOut();
    final whole = text.minIntrinsicWidth <= stickerSide - 2 * _margin;
    final lines = text.computeLineMetrics().length;
    text.dispose();
    return lines <= _maxLines && (whole || size == StickerTextSize.small);
  }

  /// The largest size up to [size] at which it fits.
  StickerWords get fitted {
    for (final smaller in StickerTextSize.values.reversed) {
      if (smaller.index > size.index) continue;
      final words = copyWith(size: smaller);
      if (words.fits) return words;
    }
    return copyWith(size: StickerTextSize.small);
  }

  /// Draws it on a square of [side].
  void paint(Canvas canvas, double side) {
    if (isEmpty) return;
    final fill = _laidOut();
    final stroke = _laidOut(
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = _outline
        ..strokeJoin = StrokeJoin.round
        ..color = color.outline,
    );
    final edge = _margin;
    double at(double centre, double length) =>
        (centre * stickerSide - length / 2).clamp(
          edge,
          math.max(edge, stickerSide - edge - length),
        );
    final offset = Offset(
      at(centre.dx, fill.width),
      at(centre.dy, fill.height),
    );
    canvas
      ..save()
      ..scale(side / stickerSide);
    stroke.paint(canvas, offset);
    fill.paint(canvas, offset);
    canvas.restore();
    fill.dispose();
    stroke.dispose();
  }

  /// It as a transparent picture of [edge] pixels a side, for the core; null when
  /// there is no text.
  Future<StickerText?> layer(int edge) async {
    if (isEmpty) return null;
    final recorder = ui.PictureRecorder();
    paint(Canvas(recorder), edge.toDouble());
    final picture = recorder.endRecording();
    final image = await picture.toImage(edge, edge);
    picture.dispose();
    final rgba = await image.toByteData(
      format: ui.ImageByteFormat.rawStraightRgba,
    );
    image.dispose();
    return StickerText(
      rgba: rgba!.buffer.asUint8List(),
      edge: edge,
      words: words.trim(),
    );
  }
}

/// [child], the square preview of a sticker, with [words] drawn over it.
class StickerWordsOver extends StatelessWidget {
  const StickerWordsOver({super.key, required this.words, required this.child});

  final StickerWords? words;
  final Widget child;

  @override
  Widget build(BuildContext context) => CustomPaint(
    foregroundPainter: switch (words) {
      final words? => _WordsPainter(words),
      null => null,
    },
    child: child,
  );
}

class _WordsPainter extends CustomPainter {
  const _WordsPainter(this.words);

  final StickerWords words;

  @override
  void paint(Canvas canvas, Size size) =>
      words.paint(canvas, size.shortestSide);

  @override
  bool shouldRepaint(_WordsPainter old) => old.words != words;
}

/// Lets the user write on the sticker shown by [preview], starting from [words].
/// Returns the text, which is empty when they removed it, or null if they backed out.
Future<StickerWords?> editStickerText(
  BuildContext context, {
  required Widget preview,
  StickerWords? words,
}) => Navigator.of(context).push(
  MaterialPageRoute<StickerWords>(
    builder: (_) => _StickerTextScreen(
      preview: preview,
      words: words ?? const StickerWords(''),
    ),
  ),
);

/// The button that opens the editor, worded by whether there is a text.
String stickerTextLabel(StickerWords? words) =>
    words == null ? 'Add text' : 'Change text';

class _StickerTextScreen extends StatefulWidget {
  const _StickerTextScreen({required this.preview, required this.words});

  final Widget preview;
  final StickerWords words;

  @override
  State<_StickerTextScreen> createState() => _StickerTextScreenState();
}

class _StickerTextScreenState extends State<_StickerTextScreen> {
  late StickerWords _words = widget.words;
  late final _field = TextEditingController(text: widget.words.words);

  /// The size the user asked for; a longer text may need a smaller one.
  late StickerTextSize _wanted = widget.words.size;

  @override
  void dispose() {
    _field.dispose();
    super.dispose();
  }

  /// Keeps the text to what can be drawn: one that has too many characters or needs
  /// a fourth line at the smallest size is not taken.
  TextEditingValue _limit(TextEditingValue old, TextEditingValue value) {
    final line = value.text.replaceAll(RegExp(r'[\x00-\x1f\x7f-\x9f]'), ' ');
    final text = line == value.text ? value : value.copyWith(text: line);
    final small = StickerWords(line, size: StickerTextSize.small);
    final taken =
        line.runes.length <= stickerTextChars && (small.isEmpty || small.fits);
    return taken || line.length < old.text.length ? text : old;
  }

  void _show(StickerWords words) =>
      setState(() => _words = words.copyWith(size: _wanted).fitted);

  void _drag(Offset by, double side) {
    final to = _words.centre + by / side;
    _show(
      _words.copyWith(centre: Offset(to.dx.clamp(0, 1), to.dy.clamp(0, 1))),
    );
  }

  void _place(double dy) =>
      _show(_words.copyWith(centre: Offset(_words.centre.dx, dy)));

  @override
  Widget build(BuildContext context) => Scaffold(
    key: const Key('sticker-text'),
    appBar: pageBar(
      leading: const CloseButton(key: Key('sticker-text-close')),
      title: const Text('Text'),
      actions: [
        TextButton(
          key: const Key('sticker-text-done'),
          onPressed: () => Navigator.of(context).pop(_words),
          child: const Text('Done'),
        ),
      ],
    ),
    body: SafeArea(
      top: false,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: Center(
                child: AspectRatio(
                  aspectRatio: 1,
                  child: LayoutBuilder(
                    builder: (context, box) => Semantics(
                      image: true,
                      label: 'Preview of the sticker',
                      customSemanticsActions: {
                        const CustomSemanticsAction(
                          label: 'Text to the top',
                        ): () =>
                            _place(0),
                        const CustomSemanticsAction(
                          label: 'Text to the middle',
                        ): () =>
                            _place(0.5),
                        const CustomSemanticsAction(
                          label: 'Text to the bottom',
                        ): () =>
                            _place(1),
                      },
                      child: GestureDetector(
                        key: const Key('sticker-text-place'),
                        onPanUpdate: (drag) => _drag(drag.delta, box.maxWidth),
                        child: StickerWordsOver(
                          words: _words,
                          child: SizedBox.expand(child: widget.preview),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(height: 12),
            TextField(
              key: const Key('sticker-text-field'),
              controller: _field,
              autofocus: true,
              textCapitalization: TextCapitalization.sentences,
              decoration: const InputDecoration(
                hintText: 'Text on the sticker',
                border: OutlineInputBorder(),
                isDense: true,
              ),
              inputFormatters: [TextInputFormatter.withFunction(_limit)],
              onChanged: (text) => _show(_words.copyWith(words: text)),
              onSubmitted: (_) => FocusScope.of(context).unfocus(),
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                for (final size in StickerTextSize.values)
                  Expanded(
                    child: _Choice(
                      key: Key('sticker-text-${size.name}'),
                      label: size.label,
                      chosen: _words.size == size,
                      onTap: _words.isEmpty || _words.copyWith(size: size).fits
                          ? () {
                              _wanted = size;
                              _show(_words);
                            }
                          : null,
                      child: Text(
                        'Aa',
                        style: TextStyle(
                          fontFamily: ballTextFont,
                          fontSize: 12 + size.index * 6,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 8),
            Row(
              children: [
                for (final color in StickerTextColor.values)
                  Expanded(
                    child: _Choice(
                      key: Key('sticker-text-${color.name}'),
                      label: color.label,
                      chosen: _words.color == color,
                      onTap: () => _show(_words.copyWith(color: color)),
                      child: Container(
                        width: 24,
                        height: 24,
                        decoration: !context.look.boxes.drawsLines
                            ? BoxDecoration(
                                color: color.color,
                                shape: BoxShape.circle,
                                border: context.arcade.fills != null
                                    ? null
                                    : Border.all(
                                        color: Theme.of(
                                          context,
                                        ).colorScheme.outline,
                                      ),
                              )
                            : sketchBox(
                                fill: color.color,
                                border: Theme.of(context).colorScheme.outline,
                                width: context.arcade.lineWidth,
                                rough: context.arcade.rough,
                                seed: color.index,
                              ),
                      ),
                    ),
                  ),
              ],
            ),
          ],
        ),
      ),
    ),
  );
}

/// One size or colour to pick.
class _Choice extends StatelessWidget {
  const _Choice({
    super.key,
    required this.label,
    required this.chosen,
    required this.onTap,
    required this.child,
  });

  final String label;
  final bool chosen;
  final VoidCallback? onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) => Semantics(
    button: true,
    selected: chosen,
    enabled: onTap != null,
    label: label,
    excludeSemantics: true,
    onTap: onTap,
    child: Opacity(
      opacity: onTap == null ? 0.35 : 1,
      child: InkWell(
        onTap: onTap,
        child: Container(
          height: 48,
          margin: const EdgeInsets.symmetric(horizontal: 2),
          alignment: Alignment.center,
          decoration: context.arcade.fills != null
              ? BoxDecoration(
                  color: chosen
                      ? Theme.of(context).colorScheme.primary
                      : context.arcade.glass,
                  borderRadius: BorderRadius.circular(context.arcade.radius!),
                )
              : sketchBox(
                  border: chosen
                      ? Theme.of(context).colorScheme.primary
                      : Colors.transparent,
                  width: 2,
                  rough: context.arcade.rough,
                  seed: 51,
                ),
          child: context.arcade.fills != null && chosen
              ? DefaultTextStyle.merge(
                  style: TextStyle(
                    color: Theme.of(context).colorScheme.onPrimary,
                  ),
                  child: child,
                )
              : child,
        ),
      ),
    ),
  );
}
