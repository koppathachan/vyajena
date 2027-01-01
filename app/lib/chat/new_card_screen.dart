// polaroid-cards: Post a card in a channel; The link fills in the card (change
// `channels-tab-and-cards`); The new card is edited on the card. The screen that
// makes a card: a link first, then the card itself, large, with its caption on
// the front and its note on the back, all optional. The core fetches the link
// once, on this device; what the user typed or picked is never replaced by what
// it found.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'links.dart';
import 'picture_picker.dart';
import 'polaroid.dart';

/// What the screen says under the link.
const cardSiteNotice =
    'Your device opens this link once for its title and picture. The site can '
    'see your address.';

/// What it says when the link gave nothing.
const cardNothingFoundText =
    'This link gave no title or picture. Add your own.';

/// What it says while the back shows.
const cardBackNotice =
    'Tap the lines to write a note. Left empty, the back shows the caption and '
    'where the link leads.';

/// The one `https://` link [text] is, or ends with after a title, as music apps
/// share a song (app-ui: Vyajena is a share target); null for any other text.
String? sharedCardLink(String text) {
  final trimmed = text.trim();
  final links = findLinks(trimmed);
  if (links.length != 1) return null;
  final link = links.single;
  if (link.end != trimmed.length) return null;
  final url = trimmed.substring(link.start, link.end);
  return url.toLowerCase().startsWith('https://') ? url : null;
}

/// What a card made from a text starts with.
typedef CardStart = ({String link, String? note});

final _onlyPunctuation = RegExp(r'^[\s\p{P}]*$', unicode: true);

/// The card [text] is offered as (app-ui: A link is sent as a card): its one
/// `https://` link, and its other words as the note. Null when it has no such
/// link or more words than a note holds.
CardStart? cardStart(String text) {
  final links = findLinks(text);
  if (links.length != 1) return null;
  final (:start, :end) = links.single;
  final link = text.substring(start, end);
  if (!link.toLowerCase().startsWith('https://')) return null;
  final words = '${text.substring(0, start).trimRight()}${text.substring(end)}'
      .trim();
  if (_onlyPunctuation.hasMatch(words)) return (link: link, note: null);
  if (words.runes.length > maxCardNoteChars) return null;
  return (link: link, note: words);
}

/// How the screen was left; null when the user went back.
enum NewCardResult { posted, plainText }

/// Posts what the screen made.
typedef SendCard =
    Future<void> Function({
      Uint8List? picture,
      String? caption,
      String? link,
      String? note,
    });

/// Opens the New card screen for the chat named [title]; Post hands the card
/// to [send]. With [link] it starts with that link, and offers to send it as
/// plain text; [note] is the note it starts with.
Future<NewCardResult?> showNewCard(
  BuildContext context,
  CoreService core, {
  required String title,
  required SendCard send,
  String? link,
  String? note,
}) => Navigator.of(context).push(
  MaterialPageRoute<NewCardResult>(
    builder: (_) => NewCardScreen(
      core: core,
      title: title,
      send: send,
      link: link,
      note: note,
    ),
  ),
);

class NewCardScreen extends StatefulWidget {
  const NewCardScreen({
    super.key,
    required this.core,
    required this.title,
    required this.send,
    this.link,
    this.note,
  });

  final CoreService core;

  /// The chat's name.
  final String title;

  /// Posts the card.
  final SendCard send;

  /// The link to start with.
  final String? link;

  /// The note to start with.
  final String? note;

  @override
  State<NewCardScreen> createState() => _NewCardScreenState();
}

class _NewCardScreenState extends State<NewCardScreen> {
  /// An insertion this long is a paste, so the link is whole; typed links wait
  /// until the field is left, so no half-typed address is contacted.
  static const _pasteLength = 8;

  /// The widest the card is drawn.
  static const _maxCardWidth = 360.0;

  /// Room around the card for its tape, shadow and the turn button.
  static const _cardMargin = 24.0;

  late final _link = TextEditingController(text: widget.link);
  final _caption = TextEditingController();
  late final _note = TextEditingController(text: widget.note);
  final _linkFocus = FocusNode();

  /// The caption the link gave, while it is still in the field unchanged.
  String _linkCaption = '';
  Uint8List? _picture;
  bool _ownPicture = false;

  /// The link as the posted card will show it.
  CardLinkView? _cardLink;

  /// This user, as the back names them.
  String _sender = '';
  bool _turned = false;

  /// The link last fetched or being fetched.
  String _fetched = '';
  Future<void>? _fetching;
  bool _loading = false;
  bool _nothingFound = false;
  bool _posting = false;
  String? _linkError;
  String? _error;
  int _linkLength = 0;

  @override
  void initState() {
    super.initState();
    _linkLength = _link.text.length;
    _linkFocus.addListener(() {
      if (!_linkFocus.hasFocus) _fetch();
    });
    if (widget.link != null) _fetch();
    unawaited(_loadSender());
  }

  Future<void> _loadSender() async {
    final user = widget.core.user.value;
    if (user == null) return;
    try {
      final name = await widget.core.displayName(user);
      if (mounted) setState(() => _sender = name);
    } catch (_) {
      if (mounted) setState(() => _sender = user.username);
    }
  }

  @override
  void dispose() {
    _link.dispose();
    _caption.dispose();
    _note.dispose();
    _linkFocus.dispose();
    super.dispose();
  }

  void _linkChanged(String text) {
    final pasted = text.length - _linkLength >= _pasteLength;
    _linkLength = text.length;
    setState(() => _linkError = null);
    // Closes the keyboard, so the whole card shows as it fills in.
    if (pasted) _linkFocus.unfocus();
    if (pasted || text.trim().isEmpty) _fetch();
  }

  Future<void> _paste() async {
    final data = await Clipboard.getData(Clipboard.kTextPlain);
    final text = data?.text?.trim() ?? '';
    if (text.isEmpty || !mounted) return;
    _setLink(sharedCardLink(text) ?? text);
  }

  void _setLink(String link) {
    _link.text = link;
    _linkLength = link.length;
    _linkFocus.unfocus();
    _fetch();
  }

  void _flip() {
    FocusScope.of(context).unfocus();
    setState(() => _turned = !_turned);
  }

  /// Fetches the link in the field, unless that is what was last fetched.
  Future<void> _fetch() {
    final link = _link.text.trim();
    if (link == _fetched) return _fetching ?? Future.value();
    _fetched = link;
    return _fetching = _load(link);
  }

  Future<void> _load(String link) async {
    setState(() {
      _linkError = null;
      _nothingFound = false;
      _loading = link.isNotEmpty;
      // A picture removed from the last link says nothing about this one's.
      if (_picture == null) _ownPicture = false;
    });
    var found = const CardDefaultsView();
    String? refused;
    if (link.isNotEmpty) {
      try {
        found = await widget.core.cardFromLink(link);
      } catch (error) {
        refused = errorText(error);
      }
    }
    // A newer link took over, or the screen is gone.
    if (!mounted || link != _fetched) return;
    setState(() {
      _loading = false;
      _linkError = refused;
      _cardLink = found.link;
      _nothingFound =
          link.isNotEmpty &&
          refused == null &&
          found.caption == null &&
          found.picture == null;
      if (_caption.text.isEmpty || _caption.text == _linkCaption) {
        _linkCaption = found.caption ?? '';
        _caption.text = _linkCaption;
      }
      if (!_ownPicture) _picture = found.picture;
    });
  }

  Future<void> _pick() async {
    final picked = await PicturePickerScope.of(context).pick();
    if (picked == null || !mounted) return;
    setState(() {
      _picture = picked;
      _ownPicture = true;
    });
  }

  void _removePicture() => setState(() {
    _picture = null;
    // Kept as the user's choice: a link still loading does not bring one back.
    _ownPicture = true;
  });

  /// Whether the card has nothing on it yet, so there is nothing to post.
  bool get _empty =>
      _picture == null &&
      [_link, _caption, _note].every((field) => field.text.trim().isEmpty);

  Future<void> _post() async {
    if (_posting) return;
    setState(() {
      _posting = true;
      _error = null;
    });
    await _fetch();
    if (!mounted) return;
    if (_linkError != null) {
      setState(() => _posting = false);
      // Brings the reason into view.
      _linkFocus.requestFocus();
      return;
    }
    String? text(TextEditingController field) {
      final text = field.text.trim();
      return text.isEmpty ? null : text;
    }

    try {
      await widget.send(
        picture: _picture,
        caption: text(_caption),
        link: text(_link),
        note: text(_note),
      );
      if (mounted) Navigator.of(context).pop(NewCardResult.posted);
    } catch (error) {
      if (!mounted) return;
      setState(() {
        _posting = false;
        _error = errorText(error);
      });
    }
  }

  /// A field written straight onto the card's paper, which looks the same in
  /// every theme.
  InputDecoration _onPaper(String hint, TextStyle style) => InputDecoration(
    border: InputBorder.none,
    enabledBorder: InputBorder.none,
    focusedBorder: InputBorder.none,
    filled: false,
    isDense: true,
    contentPadding: EdgeInsets.zero,
    hintText: hint,
    hintMaxLines: 8,
    hintStyle: style.copyWith(color: polaroidPrinted),
  );

  /// How much of [max] is used, once little is left.
  Widget? _counter(TextEditingController field, int max, bool focused) {
    final used = field.text.runes.length;
    if (!focused || max - used > 10) return null;
    return Text(
      '$used/$max',
      style: const TextStyle(fontSize: 11, color: polaroidPrinted),
    );
  }

  Widget _captionField() => Semantics(
    label: 'Caption',
    child: TextField(
      key: const Key('card-caption'),
      controller: _caption,
      maxLines: null,
      keyboardType: TextInputType.text,
      textInputAction: TextInputAction.done,
      textAlign: TextAlign.center,
      style: polaroidCaptionStyle,
      cursorColor: polaroidCursor,
      maxLength: maxCardCaptionChars,
      maxLengthEnforcement: MaxLengthEnforcement.none,
      buildCounter:
          (_, {required currentLength, required isFocused, maxLength}) =>
              _counter(_caption, maxCardCaptionChars, isFocused),
      inputFormatters: [
        FilteringTextInputFormatter.singleLineFormatter,
        const _CodePointLimit(maxCardCaptionChars),
      ],
      textCapitalization: TextCapitalization.sentences,
      decoration: _onPaper('Write a caption', polaroidCaptionStyle),
    ),
  );

  Widget _noteField() => Semantics(
    label: 'Note',
    child: ListenableBuilder(
      listenable: _caption,
      builder: (context, _) => TextField(
        key: const Key('card-note'),
        controller: _note,
        expands: true,
        maxLines: null,
        textAlignVertical: TextAlignVertical.top,
        style: polaroidNoteStyle,
        strutStyle: StrutStyle.fromTextStyle(
          polaroidNoteStyle,
          forceStrutHeight: true,
        ),
        cursorColor: polaroidCursor,
        maxLength: maxCardNoteChars,
        maxLengthEnforcement: MaxLengthEnforcement.none,
        buildCounter:
            (_, {required currentLength, required isFocused, maxLength}) =>
                _counter(_note, maxCardNoteChars, isFocused),
        inputFormatters: const [_CodePointLimit(maxCardNoteChars)],
        textCapitalization: TextCapitalization.sentences,
        decoration: _onPaper(
          cardBackDefault(caption: _caption.text, link: _cardLink),
          polaroidNoteStyle,
        ),
      ),
    ),
  );

  Widget _face() {
    final picture = _picture;
    return Stack(
      fit: StackFit.expand,
      children: [
        if (picture == null)
          ColoredBox(
            color: const Color(0xFFD9D3BF),
            // The link button stands in the same place.
            child: _cardLink == null
                ? const Icon(
                    Icons.image_outlined,
                    size: 48,
                    color: polaroidPrinted,
                  )
                : null,
          )
        else
          Image.memory(
            picture,
            key: const Key('new-card-picture'),
            fit: BoxFit.cover,
            filterQuality: FilterQuality.medium,
            gaplessPlayback: true,
            excludeFromSemantics: true,
            errorBuilder: (_, _, _) =>
                const ColoredBox(color: Color(0xFFD9D3BF)),
          ),
        if (_loading)
          const Center(
            key: Key('new-card-loading'),
            child: CircularProgressIndicator(
              semanticsLabel: 'Filling in the card',
            ),
          ),
      ],
    );
  }

  /// The card as it will be posted, as wide as the screen allows.
  Widget _card(BuildContext context) => LayoutBuilder(
    builder: (context, space) {
      final link = _cardLink;
      return Center(
        child: SizedBox(
          width: math.min(space.maxWidth, _maxCardWidth + 2 * _cardMargin),
          child: Stack(
            children: [
              Padding(
                padding: const EdgeInsets.all(_cardMargin),
                child: SizedBox(
                  width: double.infinity,
                  child: FittedBox(
                    clipBehavior: Clip.none,
                    child: GestureDetector(
                      key: const Key('new-card'),
                      behavior: HitTestBehavior.opaque,
                      excludeFromSemantics: true,
                      onTap: _flip,
                      child: PolaroidTurn(
                        turned: _turned,
                        front: PolaroidFront(
                          picture: _face(),
                          captionField: _captionField(),
                          host: link?.host,
                        ),
                        back: PolaroidBack(
                          noteField: _noteField(),
                          date: MaterialLocalizations.of(
                            context,
                          ).formatShortDate(DateTime.now()),
                          sender: _sender,
                        ),
                        button: link == null || _loading
                            ? null
                            : CardLinkButton(link: link),
                      ),
                    ),
                  ),
                ),
              ),
              Positioned(
                top: 0,
                right: 0,
                child: IconButton(
                  key: const Key('card-turn'),
                  tooltip: _turned ? 'Show the front' : 'Show the back',
                  onPressed: _flip,
                  style: IconButton.styleFrom(
                    backgroundColor: const Color(0xFF26215C),
                    foregroundColor: Colors.white,
                    shape: const CircleBorder(
                      side: BorderSide(color: Colors.white, width: 2),
                    ),
                  ),
                  icon: const Icon(Icons.cached),
                ),
              ),
            ],
          ),
        ),
      );
    },
  );

  Widget _linkField() {
    // Once the site was contacted for this link, the notice has served.
    final told = _cardLink != null && _link.text.trim() == _fetched;
    return TextField(
      key: const Key('card-link'),
      controller: _link,
      focusNode: _linkFocus,
      // Keeps the notice below the field above the keyboard.
      scrollPadding: const EdgeInsets.fromLTRB(20, 20, 20, 110),
      keyboardType: TextInputType.url,
      autocorrect: false,
      textInputAction: TextInputAction.done,
      onChanged: _linkChanged,
      onSubmitted: (_) => _fetch(),
      decoration: InputDecoration(
        labelText: _link.text.isEmpty ? 'Paste a link' : 'Link',
        hintText: 'https://',
        errorText: _linkError,
        helperText: _nothingFound
            ? cardNothingFoundText
            : told
            ? null
            : cardSiteNotice,
        helperMaxLines: 5,
        errorMaxLines: 3,
        suffixIcon: _link.text.isEmpty
            ? IconButton(
                key: const Key('card-paste'),
                tooltip: 'Paste',
                onPressed: _paste,
                icon: const Icon(Icons.content_paste),
              )
            : IconButton(
                key: const Key('card-link-clear'),
                tooltip: 'Clear the link',
                onPressed: () => _setLink(''),
                icon: const Icon(Icons.close),
              ),
      ),
    );
  }

  /// What can be done to the side shown, below the card.
  Widget _belowCard() => _turned
      ? const Text(cardBackNotice, textAlign: TextAlign.center)
      : Wrap(
          alignment: WrapAlignment.center,
          spacing: 8,
          children: [
            TextButton(
              key: const Key('card-pick'),
              onPressed: _pick,
              child: Text(
                _picture == null ? 'Choose a picture' : 'Change picture',
              ),
            ),
            if (_picture != null)
              TextButton(
                key: const Key('card-remove-picture'),
                onPressed: _removePicture,
                child: const Text('Remove picture'),
              ),
          ],
        );

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    const side = EdgeInsets.symmetric(horizontal: 16);
    return Scaffold(
      appBar: pageBar(
        title: const Text('New card'),
        actions: [
          ListenableBuilder(
            listenable: Listenable.merge([_link, _caption, _note]),
            builder: (context, _) => TextButton(
              key: const Key('card-post'),
              onPressed: _posting || _empty ? null : _post,
              child: const Text('Post'),
            ),
          ),
        ],
      ),
      body: SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                'For ${widget.title}',
                textAlign: TextAlign.center,
                style: asTyped(context),
              ),
              const SizedBox(height: 12),
              Padding(padding: side, child: _linkField()),
              if (_error case final error?)
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
                  child: Text(
                    error,
                    key: const Key('card-error'),
                    style: asTyped(context, TextStyle(color: scheme.error)),
                  ),
                ),
              _card(context),
              Padding(padding: side, child: _belowCard()),
              if (widget.link != null)
                Align(
                  child: TextButton(
                    key: const Key('card-plain-text'),
                    onPressed: _posting
                        ? null
                        : () => Navigator.of(
                            context,
                          ).pop(NewCardResult.plainText),
                    child: const Text('Send as plain text instead'),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Refuses an edit past [max] characters as the core counts them: a family emoji
/// is one on the field's counter and several in the core.
class _CodePointLimit extends TextInputFormatter {
  const _CodePointLimit(this.max);

  final int max;

  @override
  TextEditingValue formatEditUpdate(
    TextEditingValue oldValue,
    TextEditingValue newValue,
  ) {
    final runes = newValue.text.runes;
    if (runes.length <= max) return newValue;
    if (oldValue.text.runes.length >= max) return oldValue;
    final text = String.fromCharCodes(runes.take(max));
    return TextEditingValue(
      text: text,
      selection: TextSelection.collapsed(offset: text.length),
    );
  }
}
