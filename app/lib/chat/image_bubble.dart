// app-ui: Image bubble and viewer. An image message is drawn at the picture's
// aspect ratio: first the ThumbHash blur (decoded by the core), then, once the
// user taps it, the downloaded picture. A tap on the loaded picture opens it
// full screen. When the server no longer has the picture the blur stays with
// "Media expired — resend" (the sender can send it again from the message's
// long-press menu); a failed download can be tried again. A video sticker is
// never larger than its own pixels and does not open full screen (app-ui: Play a
// video sticker). Every sticker is drawn smaller than a photo (app-ui: Sticker size
// in the chat). One with sound is heard on a tap (app-ui: Hear a video sticker).
// In a pack in which nothing moves by itself a video sticker plays only when it is tapped (app-ui: Calm stillness).
//
// The caption and its mentions are drawn by the message tile under this.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/arcade/tokens.dart';
import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'gallery.dart';
import 'sticker_sound.dart';
import 'sticker_text.dart' show stickerSide;
import 'tapped_sticker.dart';
import 'video_plugins.dart' show videoStickerEdge;

/// What an image that is gone from the server says.
const mediaExpiredText = 'Media expired — resend';

/// What a download that failed says.
const imageFailedText = "Couldn't load the picture. Tap to try again.";

/// The widest and tallest a picture is drawn in the chat.
const _maxWidth = 260.0;
const _maxHeight = 320.0;

/// The shortest long edge a bubble is drawn at: a tiny picture is scaled up
/// to this so its download button and notices fit and it can be tapped.
const _minLongEdge = 120.0;

/// Whether [image], a transparent picture without a caption, has the shape of a
/// video sticker. A small square photo sticker has it too.
bool isVideoStickerShape(ImageView image) =>
    image.width == image.height && image.width <= videoStickerEdge;

/// Whether [picture] is an animated WebP: the flag in its extended header.
bool isAnimatedWebp(Uint8List picture) =>
    picture.length > 20 &&
    String.fromCharCodes(picture, 8, 16) == 'WEBPVP8X' &&
    picture[20] & 0x02 != 0;

/// The label under a download button: "1.2 MB", "340 KB".
String sizeText(BigInt bytes) {
  final kb = bytes.toInt() / 1024;
  return kb >= 1024
      ? '${(kb / 1024).toStringAsFixed(1)} MB'
      : '${kb.ceil()} KB';
}

/// Whether [image] counts as a sticker: transparent and without a caption
/// (app-ui: Sticker size in the chat).
bool isStickerImage(CoreService core, ImageView image) =>
    (image.caption?.isEmpty ?? true) &&
    image.card == null &&
    core.thumbhashIsTransparent(Uint8List.fromList(image.thumbhash));

/// The picture of one image message.
class ImageBubble extends StatefulWidget {
  const ImageBubble({
    super.key,
    required this.core,
    required this.messageId,
    required this.image,
    this.onForward,
    this.onSave,
    this.sounds,
    this.onDoubleTap,
  });

  /// Plays the sound of video stickers; without it they are silent.
  final StickerSound? sounds;

  /// What a double tap on a sticker that can be heard does, since that takes the taps.
  final VoidCallback? onDoubleTap;

  final CoreService core;

  /// The message's local id, which names the picture to the core.
  final int messageId;

  final ImageView image;

  /// Forward the picture, or save it to the phone's gallery, from the
  /// full-screen viewer; no button when unset.
  final void Function(BuildContext context)? onForward;
  final void Function(BuildContext context)? onSave;

  @override
  State<ImageBubble> createState() => _ImageBubbleState();
}

class _ImageBubbleState extends State<ImageBubble> {
  late final Uint8List? _blur = widget.core.thumbhashPreview(
    Uint8List.fromList(widget.image.thumbhash),
  );
  Uint8List? _picture;
  bool _loading = false;
  bool _expired = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _expired = widget.image.state == MediaStatus.expired;
    if (widget.image.state == MediaStatus.available) _showCached();
  }

  @override
  void didUpdateWidget(ImageBubble old) {
    super.didUpdateWidget(old);
    if (widget.image.state == MediaStatus.expired && _picture == null) {
      _expired = true;
    }
    if (widget.image.state == MediaStatus.available &&
        old.image.state != MediaStatus.available &&
        _picture == null) {
      _showCached();
    }
  }

  Future<void> _showCached() async {
    final cached = await widget.core.cachedImage(widget.messageId);
    if (mounted && cached != null) setState(() => _setPicture(cached));
  }

  /// Whether this is a video sticker. Before the download it goes by the shape,
  /// so the bubble keeps its size when the picture arrives.
  bool get _videoSticker {
    final picture = _picture;
    if (picture != null) return isAnimatedWebp(picture);
    return _sticker && isVideoStickerShape(widget.image);
  }

  late final bool _sticker = isStickerImage(widget.core, widget.image);

  /// The text drawn into the loaded sticker, for reading aloud.
  String? _words;

  /// Whether the loaded video sticker has sound.
  bool _heard = false;

  void _setPicture(Uint8List picture) {
    _picture = picture;
    _heard = _videoSticker && widget.core.stickerHasSound(picture);
    _words = _sticker ? widget.core.stickerText(picture) : null;
  }

  Future<void> _tap() async {
    final picture = _picture;
    if (picture != null) {
      await Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) => ImageViewer(
            picture: picture,
            onForward: widget.onForward,
            onSave: widget.onSave,
          ),
        ),
      );
      return;
    }
    if (_loading || _expired) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final downloaded = await widget.core.downloadImage(widget.messageId);
      if (mounted) setState(() => _setPicture(downloaded));
    } catch (error) {
      if (!mounted) return;
      if (error is CoreError && error.kind == CoreErrorKind.mediaExpired) {
        setState(() => _expired = true);
      } else {
        setState(() => _error = errorText(error));
      }
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  /// The size the picture is drawn at: its own shape, within the limits.
  Size _size(BuildContext context) {
    final w = widget.image.width.toDouble();
    final h = widget.image.height.toDouble();
    final longEdge = w > h ? w : h;
    final scale = [
      if (_videoSticker)
        1 / MediaQuery.devicePixelRatioOf(context)
      else
        1.0 < _minLongEdge / longEdge ? _minLongEdge / longEdge : 1.0,
      (_sticker ? stickerSide : _maxWidth) / w,
      (_sticker ? stickerSide : _maxHeight) / h,
    ].reduce((a, b) => a < b ? a : b);
    return Size(w * scale, h * scale);
  }

  Widget _backdrop(BuildContext context, Size size) {
    final picture = _picture;
    if (picture != null) {
      return Image.memory(
        picture,
        key: const Key('image-picture'),
        fit: BoxFit.cover,
        cacheWidth: (size.width * MediaQuery.devicePixelRatioOf(context))
            .round(),
        gaplessPlayback: true,
      );
    }
    final blur = _blur;
    if (blur != null) {
      return Image.memory(
        blur,
        key: const Key('image-blur'),
        fit: BoxFit.cover,
        filterQuality: FilterQuality.medium,
        gaplessPlayback: true,
      );
    }
    return ColoredBox(
      key: const Key('image-blur'),
      color: Theme.of(context).colorScheme.surfaceContainerHighest,
    );
  }

  Widget _overlay(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    Widget strip(List<Widget> children) => Align(
      alignment: Alignment.bottomCenter,
      child: Container(
        width: double.infinity,
        color: scheme.scrim.withValues(alpha: 0.55),
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
        child: Wrap(
          alignment: WrapAlignment.center,
          crossAxisAlignment: WrapCrossAlignment.center,
          spacing: 8,
          children: children,
        ),
      ),
    );
    final onScrim = text.labelMedium?.copyWith(color: Colors.white);
    if (_picture != null) return const SizedBox.shrink();
    if (_loading) {
      return const Center(
        key: Key('image-loading'),
        child: CircularProgressIndicator(),
      );
    }
    if (_expired) {
      return strip([
        Text(mediaExpiredText, key: const Key('media-expired'), style: onScrim),
      ]);
    }
    if (_error case final error?) {
      return strip([
        Text(imageFailedText, key: const Key('image-failed'), style: onScrim),
        Text(
          error,
          style: asTyped(context, onScrim),
          textAlign: TextAlign.center,
        ),
      ]);
    }
    return Center(
      key: const Key('image-download'),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        decoration: BoxDecoration(
          color: scheme.scrim.withValues(alpha: 0.55),
          borderRadius: BorderRadius.zero,
        ),
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.download, color: Colors.white, size: 18),
              const SizedBox(width: 6),
              Text(sizeText(widget.image.size), style: onScrim),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final size = _size(context);
    final plays = _picture != null && _videoSticker;
    final kind = plays ? 'Video sticker' : 'Sticker';
    final sounds = widget.sounds;
    if (plays && !context.look.movesByItself) {
      return SizedBox.fromSize(
        size: size,
        child: TappedSticker(
          key: ValueKey(widget.messageId),
          id: widget.messageId,
          webp: _picture!,
          label: _words == null ? kind : '$kind: $_words',
          placeholder: _backdrop(context, size),
          sounds: _heard ? sounds : null,
          path: () => widget.core.stickerSound(widget.messageId),
          onDoubleTap: widget.onDoubleTap,
        ),
      );
    }
    if (plays && _heard && sounds != null) {
      return SizedBox.fromSize(
        size: size,
        child: StickerWithSound(
          sounds: sounds,
          id: widget.messageId,
          webp: _picture!,
          path: () => widget.core.stickerSound(widget.messageId),
          label: _words == null ? kind : '$kind: $_words',
          onDoubleTap: widget.onDoubleTap,
          child: _backdrop(context, size),
        ),
      );
    }
    // A sticker stays in the chat: a tap only loads it, which leaves the double
    // tap to the message (app-ui: A sticker does not open on a tap).
    final opens = !plays && !(_sticker && _picture != null);
    return Semantics(
      label: switch (_words) {
        _ when _picture == null => 'Picture, tap to load',
        final words? => '$kind: $words',
        null when plays => kind,
        null => 'Picture',
      },
      button: opens,
      child: InkWell(
        key: const Key('image-bubble'),
        onTap: opens ? _tap : null,
        child: ClipRRect(
          borderRadius: BorderRadius.zero,
          child: SizedBox(
            width: size.width,
            height: size.height,
            child: Stack(
              fit: StackFit.expand,
              children: [_backdrop(context, size), _overlay(context)],
            ),
          ),
        ),
      ),
    );
  }
}

/// A picture full screen, fitted to the screen, which can be pinched,
/// double-tapped and dragged over the whole screen; a one-finger downward swipe
/// at the fitted size closes it. The swipe is read when the interaction ends,
/// so no drag recognizer competes with zoom and pan (app-ui: A zoomed picture
/// pans freely).
class ImageViewer extends StatefulWidget {
  const ImageViewer({
    super.key,
    required this.picture,
    this.onForward,
    this.onSave,
  });

  final Uint8List picture;

  /// See [ImageBubble.onForward] and [ImageBubble.onSave].
  final void Function(BuildContext context)? onForward;
  final void Function(BuildContext context)? onSave;

  @override
  State<ImageViewer> createState() => _ImageViewerState();
}

class _ImageViewerState extends State<ImageViewer>
    with SingleTickerProviderStateMixin {
  static const _maxScale = 6.0;
  static const _doubleTapScale = 3.0;
  static const _closeVelocity = 700.0;

  final _controller = TransformationController();
  late final AnimationController _animation = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 200),
  );
  Animation<Matrix4>? _tween;
  Offset _doubleTapAt = Offset.zero;

  @override
  void initState() {
    super.initState();
    _animation.addListener(() {
      final tween = _tween;
      if (tween != null) _controller.value = tween.value;
    });
  }

  @override
  void dispose() {
    _animation.dispose();
    _controller.dispose();
    super.dispose();
  }

  bool get _fitted => _controller.value.getMaxScaleOnAxis() <= 1.01;

  void _toggleZoom() {
    final Matrix4 end;
    if (_fitted) {
      end = Matrix4.identity()
        ..translateByDouble(
          -_doubleTapAt.dx * (_doubleTapScale - 1),
          -_doubleTapAt.dy * (_doubleTapScale - 1),
          0,
          1,
        )
        ..scaleByDouble(_doubleTapScale, _doubleTapScale, 1, 1);
    } else {
      end = Matrix4.identity();
    }
    _tween = Matrix4Tween(
      begin: _controller.value,
      end: end,
    ).animate(CurvedAnimation(parent: _animation, curve: Curves.easeOut));
    _animation.forward(from: 0);
  }

  /// Escape closes the viewer (desktop-macos-shell: Escape closes a picture).
  @override
  Widget build(BuildContext context) => CallbackShortcuts(
    bindings: {
      const SingleActivator(LogicalKeyboardKey.escape): () =>
          Navigator.of(context).maybePop(),
    },
    child: Focus(autofocus: true, child: _viewer(context)),
  );

  Widget _viewer(BuildContext context) => Scaffold(
    key: const Key('image-viewer'),
    backgroundColor: Colors.black,
    extendBodyBehindAppBar: true,
    appBar: AppBar(
      backgroundColor: Colors.transparent,
      foregroundColor: Colors.white,
      elevation: 0,
      // The theme draws a sketched border under every bar: here it would cut
      // a line across the picture.
      shape: const RoundedRectangleBorder(),
      actions: mediaActions(
        context,
        onForward: widget.onForward,
        onSave: widget.onSave,
      ),
    ),
    body: GestureDetector(
      behavior: HitTestBehavior.opaque,
      onDoubleTapDown: (details) => _doubleTapAt = details.localPosition,
      onDoubleTap: _toggleZoom,
      child: SizedBox.expand(
        child: InteractiveViewer(
          key: const Key('image-zoom'),
          transformationController: _controller,
          maxScale: _maxScale,
          onInteractionEnd: (details) {
            final velocity = details.velocity.pixelsPerSecond;
            if (_fitted &&
                details.pointerCount <= 1 &&
                velocity.dy > _closeVelocity &&
                velocity.dy > velocity.dx.abs()) {
              Navigator.of(context).maybePop();
            }
          },
          child: SizedBox.expand(
            child: Image.memory(widget.picture, fit: BoxFit.contain),
          ),
        ),
      ),
    ),
  );
}
