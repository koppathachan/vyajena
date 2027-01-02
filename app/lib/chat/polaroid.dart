// polaroid-cards: A card flips and opens its link; Every card has its own tilt
// (change `channels-tab-and-cards`). A card is a picture message drawn as a
// polaroid: picture, caption and the link's host on the front; note, date and
// sender on the back. A tap turns it over, and the round button on the picture
// opens the link outside the app. What it is drawn as comes from the theme
// (`card_style.dart`). The picture is loaded through the core; nothing here
// contacts the linked site.
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/arcade/push_button.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'card_style.dart';
import 'image_bubble.dart' show mediaExpiredText;
import 'links.dart';

/// The most a caption and a note may hold, in characters; the core refuses more
/// (`protocol::cards`).
const maxCardCaptionChars = 60;
const maxCardNoteChars = 200;

/// What a card without a caption is called in quotes and previews.
const cardQuote = 'Card';

/// What the back says when neither a note, a caption nor a link was given.
const cardNoNoteText = 'No note this time';

/// What the back shows in place of a note nobody wrote: the caption and where
/// the link leads.
String cardBackDefault({String? caption, CardLinkView? link}) {
  final title = caption?.trim() ?? '';
  final lines = [
    if (title.isNotEmpty) title,
    if (link != null) '${link.plays ? 'Listen on' : 'See it on'} ${link.host}',
  ];
  return lines.isEmpty ? cardNoNoteText : lines.join('\n');
}

/// The front of a card: [picture], its caption and the link's host.
/// [captionField] stands in for the caption while the card is being made.
class PolaroidFront extends StatelessWidget {
  const PolaroidFront({
    super.key,
    required this.picture,
    this.caption,
    this.captionField,
    this.host,
  });

  final Widget picture;
  final String? caption;
  final Widget? captionField;
  final String? host;

  @override
  Widget build(BuildContext context) {
    final host = this.host;
    final style = CardStyle.of(context);
    final frame = style.frame;
    return Stack(
      clipBehavior: Clip.none,
      alignment: Alignment.topCenter,
      children: [
        CardBody(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              AspectRatio(
                aspectRatio: 1,
                child: DecoratedBox(
                  position: DecorationPosition.foreground,
                  decoration: BoxDecoration(
                    border: frame == null
                        ? null
                        : Border.all(color: frame, width: 2),
                  ),
                  child: ClipRect(child: picture),
                ),
              ),
              const SizedBox(height: 10),
              captionField ??
                  Text(
                    caption ?? '',
                    textAlign: TextAlign.center,
                    style: style.caption,
                  ),
              if (host != null) ...[
                const SizedBox(height: 3),
                Text(
                  host,
                  key: const Key('card-host'),
                  textAlign: TextAlign.center,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: asTyped(context, style.host),
                ),
              ],
            ],
          ),
        ),
        if (context.look.card == CardLook.polaroid)
          Positioned(
            top: -11,
            child: Transform.rotate(
              angle: -2 * math.pi / 180,
              child: const SizedBox(
                width: 78,
                height: 22,
                child: ColoredBox(color: Color(0xB0DCC88C)),
              ),
            ),
          ),
      ],
    );
  }
}

/// The back of a card: the note on ruled paper, its date and who sent it.
/// Without a note, [fallback] stands there in the card's printed colour, so it
/// does not pass for the sender's words. [noteField] stands in for the note
/// while the card is being made.
class PolaroidBack extends StatelessWidget {
  const PolaroidBack({
    super.key,
    this.note,
    this.noteField,
    this.fallback = cardNoNoteText,
    required this.date,
    required this.sender,
  });

  final String? note;
  final Widget? noteField;
  final String fallback;
  final String? date;
  final String sender;

  @override
  Widget build(BuildContext context) {
    final line = MediaQuery.textScalerOf(context).scale(cardRuledLine);
    final note = this.note;
    final look = CardStyle.of(context);
    final style = look.note.copyWith(color: note == null ? look.printed : null);
    final heading = look.heading;
    final lines = _RuledLines(line, heading.color!);
    return CardBody(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          DecoratedBox(
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: look.rule, width: 1.5)),
            ),
            child: Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: Row(
                children: [
                  Text('Note', style: heading),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      date ?? '',
                      key: const Key('card-date'),
                      textAlign: TextAlign.right,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: heading,
                    ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 6),
          Expanded(
            child: noteField == null
                ? LayoutBuilder(
                    builder: (context, space) => SingleChildScrollView(
                      child: CustomPaint(
                        painter: lines,
                        child: ConstrainedBox(
                          constraints: BoxConstraints(
                            minHeight: space.maxHeight,
                            minWidth: space.maxWidth,
                          ),
                          child: Text(
                            note ?? fallback,
                            key: const Key('card-note-text'),
                            style: style,
                            strutStyle: StrutStyle.fromTextStyle(
                              style,
                              forceStrutHeight: true,
                            ),
                          ),
                        ),
                      ),
                    ),
                  )
                : CustomPaint(painter: lines, child: noteField),
          ),
          const SizedBox(height: 4),
          Transform.rotate(
            angle: -3 * look.slant * math.pi / 180,
            alignment: Alignment.centerRight,
            child: Text(
              sender,
              key: const Key('card-sender'),
              textAlign: TextAlign.right,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: look.sender,
            ),
          ),
        ],
      ),
    );
  }
}

class _RuledLines extends CustomPainter {
  const _RuledLines(this.line, this.color);

  final double line;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..color = color.withValues(alpha: 0.19);
    for (var y = line - 1; y < size.height; y += line) {
      canvas.drawRect(Rect.fromLTWH(0, y, size.width, 1), paint);
    }
  }

  @override
  bool shouldRepaint(_RuledLines old) =>
      line != old.line || color != old.color;
}

/// The two sides of a card, turning over when [turned] changes.
class PolaroidTurn extends StatefulWidget {
  const PolaroidTurn({
    super.key,
    required this.turned,
    required this.front,
    required this.back,
    this.button,
  });

  final bool turned;
  final Widget front;
  final Widget back;

  /// The link button, present only while the front shows.
  final Widget? button;

  @override
  State<PolaroidTurn> createState() => _PolaroidTurnState();
}

class _PolaroidTurnState extends State<PolaroidTurn>
    with SingleTickerProviderStateMixin {
  static const _duration = Duration(milliseconds: 700);

  late final AnimationController _turn = AnimationController(
    vsync: this,
    duration: _duration,
    value: widget.turned ? 1 : 0,
  );
  late final CurvedAnimation _eased = CurvedAnimation(
    parent: _turn,
    curve: const Cubic(0.7, 0.05, 0.3, 1),
  );

  @override
  void didUpdateWidget(PolaroidTurn old) {
    super.didUpdateWidget(old);
    if (widget.turned == old.turned) return;
    final to = widget.turned ? 1.0 : 0.0;
    if (reducedMotion(context)) {
      _turn.value = to;
    } else {
      _turn.animateTo(to);
    }
  }

  @override
  void dispose() {
    _eased.dispose();
    _turn.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: _eased,
    builder: (context, _) {
      final back = _eased.value > 0.5;
      return Transform(
        alignment: Alignment.center,
        transform: Matrix4.identity()
          ..setEntry(3, 2, 1 / 1400)
          // The back turns in from the other side, so it is never mirrored.
          ..rotateY(math.pi * (back ? _eased.value - 1 : _eased.value)),
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            ExcludeFocus(
              excluding: back,
              child: Visibility(
                visible: !back,
                maintainSize: true,
                maintainAnimation: true,
                maintainState: true,
                child: widget.front,
              ),
            ),
            if (back) Positioned.fill(child: widget.back),
            if (!back && widget.button != null)
              Positioned(
                top: 90,
                left: cardWidth / 2 - 30,
                child: widget.button!,
              ),
          ],
        ),
      );
    },
  );
}

/// A whole card, tilted, with its two sides and its link button.
class PolaroidCard extends StatefulWidget {
  const PolaroidCard({
    super.key,
    required this.picture,
    required this.card,
    required this.sender,
    this.caption,
    this.date,
  });

  final Widget picture;
  final CardView card;
  final String sender;
  final String? caption;

  /// When it was sent, as the back shows it.
  final String? date;

  @override
  State<PolaroidCard> createState() => _PolaroidCardState();
}

class _PolaroidCardState extends State<PolaroidCard> {
  bool _turned = false;

  void _flip() => setState(() => _turned = !_turned);

  String? get _note {
    final note = widget.card.note;
    return note == null || note.trim().isEmpty ? null : note;
  }

  String get _fallback =>
      cardBackDefault(caption: widget.caption, link: widget.card.link);

  String get _label {
    String said(Iterable<String?> parts) => parts
        .whereType<String>()
        .where((part) => part.trim().isNotEmpty)
        .join('. ');
    return _turned
        ? said([
            'Back of the card',
            _note ?? _fallback,
            widget.date,
            widget.sender,
          ])
        : said(['Card', widget.caption, widget.card.link?.host]);
  }

  @override
  Widget build(BuildContext context) {
    final link = widget.card.link;
    return Padding(
      // Room for the tape and for the corners a tilt pushes out.
      padding: const EdgeInsets.fromLTRB(14, 20, 14, 14),
      child: Transform.rotate(
        angle:
            CardStyle.of(context).slant *
            widget.card.tiltMillidegrees /
            1000 *
            math.pi /
            180,
        child: Semantics(
          container: true,
          explicitChildNodes: true,
          button: true,
          label: _label,
          onTapHint: 'turn it over',
          onTap: _flip,
          child: GestureDetector(
            key: const Key('polaroid'),
            behavior: HitTestBehavior.opaque,
            excludeFromSemantics: true,
            onTap: _flip,
            child: PolaroidTurn(
              turned: _turned,
              front: ExcludeSemantics(
                child: PolaroidFront(
                  picture: widget.picture,
                  caption: widget.caption,
                  host: link?.host,
                ),
              ),
              back: ExcludeSemantics(
                child: PolaroidBack(
                  note: _note,
                  fallback: _fallback,
                  date: widget.date,
                  sender: widget.sender,
                ),
              ),
              button: link == null ? null : CardLinkButton(link: link),
            ),
          ),
        ),
      ),
    );
  }
}

/// The round button on the picture, which opens [link] outside the app.
class CardLinkButton extends StatelessWidget {
  const CardLinkButton({super.key, required this.link});

  final CardLinkView link;

  Future<void> _open(BuildContext context) async {
    final messenger = ScaffoldMessenger.of(context);
    if (!await openOutside(link.url)) {
      messenger.showSnackBar(typedSnackBar("Couldn't open ${link.host}"));
    }
  }

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    button: true,
    label: link.plays ? 'Play on ${link.host}' : 'Open ${link.host}',
    onTap: () => _open(context),
    excludeSemantics: true,
    child: switch (context.look.card) {
      CardLook.polaroid => SizedBox.square(
        dimension: 60,
        child: Material(
          key: const Key('card-open'),
          color: const Color(0xCC14112B),
          shape: const CircleBorder(
            side: BorderSide(color: Colors.white, width: 2),
          ),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: () => _open(context),
            child: Icon(
              link.plays ? Icons.play_arrow_rounded : Icons.open_in_new,
              color: Colors.white,
              size: link.plays ? 38 : 26,
            ),
          ),
        ),
      ),
      CardLook.cartridge => PushButton(
        key: const Key('card-open'),
        picture: link.plays ? PixelPicture.play : PixelPicture.open,
        color: yellowButton,
        semanticLabel: '',
        onPressed: () => _open(context),
        size: 60,
      ),
    },
  );
}

/// The card of image message [messageId]. Its picture is downloaded as soon
/// as it is shown, since a tap turns the card over.
class CardBubble extends StatefulWidget {
  const CardBubble({
    super.key,
    required this.core,
    required this.messageId,
    required this.image,
    required this.card,
    required this.sender,
    this.date,
  });

  final CoreService core;
  final int messageId;
  final ImageView image;
  final CardView card;
  final String sender;
  final String? date;

  @override
  State<CardBubble> createState() => _CardBubbleState();
}

class _CardBubbleState extends State<CardBubble> {
  late final Uint8List? _blur = widget.core.thumbhashPreview(
    Uint8List.fromList(widget.image.thumbhash),
  );
  Uint8List? _picture;
  bool _expired = false;
  bool _failed = false;

  @override
  void initState() {
    super.initState();
    _expired = widget.image.state == MediaStatus.expired;
    _load();
  }

  Future<void> _load() async {
    if (_failed) setState(() => _failed = false);
    try {
      final cached = await widget.core.cachedImage(widget.messageId);
      final picture = cached ?? (_expired ? null : await _download());
      if (mounted && picture != null) setState(() => _picture = picture);
    } catch (error) {
      if (!mounted) return;
      setState(() {
        if (error is CoreError && error.kind == CoreErrorKind.mediaExpired) {
          _expired = true;
        } else {
          _failed = true;
        }
      });
    }
  }

  Future<Uint8List> _download() => widget.core.downloadImage(widget.messageId);

  Widget _face(BuildContext context) {
    final bytes = _picture ?? _blur;
    return Stack(
      fit: StackFit.expand,
      children: [
        if (bytes == null)
          ColoredBox(color: CardStyle.of(context).empty)
        else
          Image.memory(
            bytes,
            key: Key(_picture == null ? 'card-blur' : 'card-picture'),
            fit: BoxFit.cover,
            filterQuality: FilterQuality.medium,
            cacheWidth: _picture == null
                ? null
                : (cardWidth * 2 * MediaQuery.devicePixelRatioOf(context))
                      .round(),
            gaplessPlayback: true,
          ),
        if (_picture == null && (_expired || _failed))
          Align(
            alignment: Alignment.bottomCenter,
            child: ColoredBox(
              color: const Color(0xCC14112B),
              child: _expired
                  ? const Padding(
                      padding: EdgeInsets.all(6),
                      child: Text(
                        mediaExpiredText,
                        key: Key('media-expired'),
                        textAlign: TextAlign.center,
                        style: TextStyle(color: Colors.white, fontSize: 13),
                      ),
                    )
                  : TextButton(
                      key: const Key('card-retry'),
                      onPressed: _load,
                      style: TextButton.styleFrom(
                        foregroundColor: Colors.white,
                      ),
                      child: const Text('Load the picture again'),
                    ),
            ),
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => PolaroidCard(
    picture: _face(context),
    card: widget.card,
    caption: widget.image.caption,
    sender: widget.sender,
    date: widget.date,
  );
}
