// app-ui: Create a sticker. The preview of a cutout before it is sent: the
// transparent RGBA drawn over a checkerboard so the cut-out edges and the
// transparency read. This only displays the pixels the native plugin produced;
// it does not transform them for the wire (the core encodes). A received
// sticker is drawn by the image bubble, not here.
import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/arcade/tokens.dart';
import 'sticker_plugins.dart';

/// Draws [cutout]'s RGBA over a checkerboard. Decoding the raw RGBA to a
/// drawable image is async, so a blank box shows for the first frame.
class StickerPreview extends StatefulWidget {
  const StickerPreview({super.key, required this.cutout, this.size = 120});

  final Cutout cutout;

  /// The box's side in logical pixels.
  final double size;

  @override
  State<StickerPreview> createState() => _StickerPreviewState();
}

class _StickerPreviewState extends State<StickerPreview> {
  ui.Image? _image;
  late Rect _subject;

  @override
  void initState() {
    super.initState();
    _decode();
  }

  @override
  void didUpdateWidget(StickerPreview old) {
    super.didUpdateWidget(old);
    if (old.cutout.pixels != widget.cutout.pixels) {
      _image?.dispose();
      _image = null;
      _decode();
    }
  }

  void _decode() {
    _subject = _subjectOf(widget.cutout);
    ui.decodeImageFromPixels(
      widget.cutout.pixels,
      widget.cutout.width,
      widget.cutout.height,
      ui.PixelFormat.rgba8888,
      (image) {
        if (!mounted) {
          image.dispose();
          return;
        }
        setState(() => _image = image);
      },
    );
  }

  @override
  void dispose() {
    _image?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SizedBox.square(
    dimension: widget.size,
    child: _onChecker(context, _image, _subject),
  );
}

/// The part of [cutout] with anything in it, as fractions of its size: the core cuts
/// the empty margins away, so the previews leave them out.
Rect _subjectOf(Cutout cutout) {
  final Cutout(:pixels, :width, :height) = cutout;
  bool empty(int x, int y) => pixels[(y * width + x) * 4 + 3] == 0;
  bool emptyRow(int y) {
    for (var x = 0; x < width; x++) {
      if (!empty(x, y)) return false;
    }
    return true;
  }

  var top = 0;
  var bottom = height;
  while (top < bottom && emptyRow(top)) {
    top++;
  }
  while (bottom > top && emptyRow(bottom - 1)) {
    bottom--;
  }
  if (top == bottom) return const Rect.fromLTWH(0, 0, 1, 1);
  bool emptyColumn(int x) {
    for (var y = top; y < bottom; y++) {
      if (!empty(x, y)) return false;
    }
    return true;
  }

  var left = 0;
  var right = width;
  while (emptyColumn(left)) {
    left++;
  }
  while (emptyColumn(right - 1)) {
    right--;
  }
  return Rect.fromLTRB(
    left / width,
    top / height,
    right / width,
    bottom / height,
  );
}

Widget _onChecker(BuildContext context, ui.Image? image, Rect subject) => ClipRect(
  child: CustomPaint(
    painter: _CheckerPainter(Theme.of(context).brightness),
    foregroundPainter: image == null
        ? null
        : _StickerPainter(image, subject),
    child: const SizedBox.expand(),
  ),
);

/// A small picture of a cutout, so a screen of many keeps no full-size pixels
/// (app-ui: Make several stickers at once). It notifies when it can be drawn.
class StickerThumb extends ChangeNotifier {
  StickerThumb(Cutout cutout) {
    _subject = _subjectOf(cutout);
    final scale = math.min(
      1.0,
      _edge /
          math.max(
            cutout.width * _subject.width,
            cutout.height * _subject.height,
          ),
    );
    int scaled(int side) => math.max(1, (side * scale).round());
    ui.decodeImageFromPixels(
      cutout.pixels,
      cutout.width,
      cutout.height,
      ui.PixelFormat.rgba8888,
      (image) {
        if (_disposed) {
          image.dispose();
          return;
        }
        _image = image;
        notifyListeners();
      },
      targetWidth: scaled(cutout.width),
      targetHeight: scaled(cutout.height),
    );
  }

  static const _edge = 320;

  late final Rect _subject;

  ui.Image? _image;
  bool _disposed = false;

  @override
  void dispose() {
    _disposed = true;
    _image?.dispose();
    super.dispose();
  }
}

/// Draws [thumb] over a checkerboard, filling its place.
class StickerThumbView extends StatelessWidget {
  const StickerThumbView({super.key, required this.thumb});

  final StickerThumb thumb;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: thumb,
    builder: (context, _) => _onChecker(context, thumb._image, thumb._subject),
  );
}

/// A grey checkerboard, the universal "this is transparent" backdrop.
class _CheckerPainter extends CustomPainter {
  _CheckerPainter(this.brightness);

  final Brightness brightness;
  static const _cell = 10.0;

  @override
  void paint(Canvas canvas, Size size) {
    final dark = brightness == Brightness.dark;
    final a = Paint()
      ..color = dark ? const Color(0xFF3A3A3A) : const Color(0xFFE8E8E8);
    final b = Paint()
      ..color = dark ? const Color(0xFF2E2E2E) : const Color(0xFFFFFFFF);
    for (var y = 0.0; y < size.height; y += _cell) {
      for (var x = 0.0; x < size.width; x += _cell) {
        final even = ((x ~/ _cell) + (y ~/ _cell)).isEven;
        canvas.drawRect(Rect.fromLTWH(x, y, _cell, _cell), even ? a : b);
      }
    }
  }

  @override
  bool shouldRepaint(_CheckerPainter old) => old.brightness != brightness;
}

/// The [subject] of the cutout, scaled to fit the box, keeping its aspect ratio.
class _StickerPainter extends CustomPainter {
  _StickerPainter(this.image, this.subject);

  final ui.Image image;
  final Rect subject;

  @override
  void paint(Canvas canvas, Size size) {
    final from = Rect.fromLTRB(
      subject.left * image.width,
      subject.top * image.height,
      subject.right * image.width,
      subject.bottom * image.height,
    );
    final to = applyBoxFit(BoxFit.contain, from.size, size).destination;
    canvas.drawImageRect(
      image,
      from,
      Alignment.center.inscribe(to, Offset.zero & size),
      Paint(),
    );
  }

  @override
  bool shouldRepaint(_StickerPainter old) => old.image != image;
}

/// Plays the square RGBA pictures in [rgba] over and over, with the round corners
/// the core gives a video sticker (app-ui: Make a video sticker). With reduced
/// motion it shows the first one.
class StickerLoop extends StatefulWidget {
  const StickerLoop({
    super.key,
    required this.rgba,
    required this.edge,
    required this.count,
    required this.fps,
    this.restarts = 0,
  });

  /// Starts over whenever this changes.
  final int restarts;

  final Uint8List rgba;
  final int edge;
  final int count;
  final int fps;

  @override
  State<StickerLoop> createState() => _StickerLoopState();
}

class _StickerLoopState extends State<StickerLoop>
    with SingleTickerProviderStateMixin {
  late final _at = AnimationController(vsync: this);
  List<ui.Image> _pictures = const [];
  bool _still = false;

  @override
  void initState() {
    super.initState();
    unawaited(_decode());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // Such a pack stops what moves by itself, not the preview the user is making.
    _still = context.look.movesByItself
        ? reducedMotion(context)
        : phoneReducesMotion(context);
    _play();
  }

  @override
  void didUpdateWidget(StickerLoop old) {
    super.didUpdateWidget(old);
    if (old.rgba != widget.rgba) unawaited(_decode());
    if (old.restarts != widget.restarts) _play();
  }

  Future<void> _decode() async {
    final rgba = widget.rgba;
    final size = widget.edge * widget.edge * 4;
    final pictures = <ui.Image>[];
    for (var i = 0; i < widget.count; i++) {
      final picture = Completer<ui.Image>();
      ui.decodeImageFromPixels(
        Uint8List.sublistView(rgba, i * size, (i + 1) * size),
        widget.edge,
        widget.edge,
        ui.PixelFormat.rgba8888,
        picture.complete,
      );
      pictures.add(await picture.future);
      if (!mounted || rgba != widget.rgba) return _drop(pictures);
    }
    _drop(_pictures);
    setState(() => _pictures = pictures);
    _play();
  }

  void _play() {
    if (_still || _pictures.length < 2) {
      _at
        ..stop()
        ..value = 0;
      return;
    }
    _at
      ..duration = Duration(milliseconds: _pictures.length * 1000 ~/ widget.fps)
      ..repeat();
  }

  static void _drop(List<ui.Image> pictures) {
    for (final picture in pictures) {
      picture.dispose();
    }
  }

  @override
  void dispose() {
    _at.dispose();
    _drop(_pictures);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AspectRatio(
    aspectRatio: 1,
    child: LayoutBuilder(
      builder: (context, box) => ClipRRect(
        borderRadius: BorderRadius.circular(box.maxWidth / 4),
        child: AnimatedBuilder(
          animation: _at,
          builder: (context, _) => _pictures.isEmpty
              ? const SizedBox.expand()
              : RawImage(
                  image:
                      _pictures[(_at.value * _pictures.length).floor().clamp(
                        0,
                        _pictures.length - 1,
                      )],
                  fit: BoxFit.cover,
                ),
        ),
      ),
    ),
  );
}

/// How much of a sticker [StickerOnce] plays: over and over, once, or only its
/// first picture.
enum StickerPass { loop, once, first }

/// Plays the animated [webp] from its first picture, which `Image` cannot do again;
/// [placeholder] shows until that is decoded.
class StickerOnce extends StatefulWidget {
  const StickerOnce({
    super.key,
    required this.webp,
    required this.placeholder,
    this.pass = StickerPass.loop,
    this.onEnd,
  });

  final StickerPass pass;

  /// Called when [StickerPass.once] has shown its last picture for its time.
  final VoidCallback? onEnd;

  final Uint8List webp;
  final Widget placeholder;

  @override
  State<StickerOnce> createState() => _StickerOnceState();
}

class _StickerOnceState extends State<StickerOnce> {
  ui.Image? _picture;

  @override
  void initState() {
    super.initState();
    unawaited(_play());
  }

  Future<void> _play() async {
    final ui.Codec codec;
    try {
      codec = await ui.instantiateImageCodec(widget.webp);
    } catch (_) {
      if (widget.pass == StickerPass.once) widget.onEnd?.call();
      return;
    }
    final once = widget.pass == StickerPass.once;
    final clock = Stopwatch()..start();
    var due = Duration.zero;
    try {
      for (var shown = 0; mounted; shown++) {
        if (once && shown == codec.frameCount) {
          await Future<void>.delayed(due - clock.elapsed);
          if (mounted) widget.onEnd?.call();
          return;
        }
        final frame = await codec.getNextFrame();
        final wait = due - clock.elapsed;
        if (wait > Duration.zero) await Future<void>.delayed(wait);
        if (!mounted) {
          frame.image.dispose();
          return;
        }
        due += frame.duration;
        _picture?.dispose();
        setState(() => _picture = frame.image);
        if (widget.pass == StickerPass.first) return;
        if (codec.frameCount < 2 && !once) return;
      }
    } catch (_) {
      // The last picture stays.
      if (once && mounted) widget.onEnd?.call();
    } finally {
      codec.dispose();
    }
  }

  @override
  void dispose() {
    _picture?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => switch (_picture) {
    null => widget.placeholder,
    final picture => RawImage(
      image: picture,
      fit: BoxFit.cover,
      filterQuality: FilterQuality.medium,
    ),
  };
}
