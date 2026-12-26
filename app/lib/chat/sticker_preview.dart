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
    child: _onChecker(context, _image),
  );
}

Widget _onChecker(BuildContext context, ui.Image? image) => ClipRect(
  child: CustomPaint(
    painter: _CheckerPainter(Theme.of(context).brightness),
    foregroundPainter: image == null ? null : _StickerPainter(image),
    child: const SizedBox.expand(),
  ),
);

/// A small picture of a cutout, so a screen of many keeps no full-size pixels
/// (app-ui: Make several stickers at once). It notifies when it can be drawn.
class StickerThumb extends ChangeNotifier {
  StickerThumb(Cutout cutout) {
    final scale = math.min(
      1.0,
      _edge / math.max(cutout.width, cutout.height),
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
    builder: (context, _) => _onChecker(context, thumb._image),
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

/// The cutout, scaled to fit the box, keeping its aspect ratio.
class _StickerPainter extends CustomPainter {
  _StickerPainter(this.image);

  final ui.Image image;

  @override
  void paint(Canvas canvas, Size size) {
    final src = Rect.fromLTWH(
      0,
      0,
      image.width.toDouble(),
      image.height.toDouble(),
    );
    final scale = (size.width / image.width) < (size.height / image.height)
        ? size.width / image.width
        : size.height / image.height;
    final w = image.width * scale;
    final h = image.height * scale;
    final dst = Rect.fromLTWH(
      (size.width - w) / 2,
      (size.height - h) / 2,
      w,
      h,
    );
    canvas.drawImageRect(image, src, dst, Paint());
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
  });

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
    _still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    _play();
  }

  @override
  void didUpdateWidget(StickerLoop old) {
    super.didUpdateWidget(old);
    if (old.rgba != widget.rgba) unawaited(_decode());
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
