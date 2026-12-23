// polaroid-cards: Post a card in a channel; The link fills in the card (change
// `channels-tab-and-cards`). The screen that makes a card: a link, a picture, a
// caption and a note, all optional. The core fetches the link once, on this
// device; what the user typed or picked is never replaced by what it found.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/errors.dart';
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

/// What it says under the note.
const cardBackNotice =
    'Left empty, the back shows the caption and where the link leads.';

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

/// Opens the New card screen for the channel named [title]; Post hands the card
/// to [send]. With [link] it starts with that link, and offers to send it as
/// plain text.
Future<NewCardResult?> showNewCard(
  BuildContext context,
  CoreService core, {
  required String title,
  required SendCard send,
  String? link,
}) => Navigator.of(context).push(
  MaterialPageRoute<NewCardResult>(
    builder: (_) =>
        NewCardScreen(core: core, title: title, send: send, link: link),
  ),
);

class NewCardScreen extends StatefulWidget {
  const NewCardScreen({
    super.key,
    required this.core,
    required this.title,
    required this.send,
    this.link,
  });

  final CoreService core;

  /// The channel's name.
  final String title;

  /// Posts the card.
  final SendCard send;

  /// The shared link to start with.
  final String? link;

  @override
  State<NewCardScreen> createState() => _NewCardScreenState();
}

class _NewCardScreenState extends State<NewCardScreen> {
  /// An insertion this long is a paste, so the link is whole; typed links wait
  /// until the field is left, so no half-typed address is contacted.
  static const _pasteLength = 8;

  static const _previewWidth = 190.0;

  late final _link = TextEditingController(text: widget.link);
  final _caption = TextEditingController();
  final _note = TextEditingController();
  final _linkFocus = FocusNode();

  /// The caption the link gave, while it is still in the field unchanged.
  String _linkCaption = '';
  Uint8List? _picture;
  bool _ownPicture = false;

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
    if (_linkError != null) setState(() => _linkError = null);
    if (pasted || text.trim().isEmpty) _fetch();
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

  Widget _preview(BuildContext context) {
    final picture = _picture;
    return Center(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 20),
        child: ListenableBuilder(
          listenable: _caption,
          builder: (context, _) => SizedBox(
            width: _previewWidth,
            child: FittedBox(
              clipBehavior: Clip.none,
              child: PolaroidFront(
                caption: _caption.text,
                picture: Stack(
                  fit: StackFit.expand,
                  children: [
                    if (picture == null)
                      const ColoredBox(
                        color: Color(0xFFD9D3BF),
                        child: Icon(
                          Icons.image_outlined,
                          size: 48,
                          color: Color(0xFF5B5480),
                        ),
                      )
                    else
                      Image.memory(
                        picture,
                        key: const Key('new-card-picture'),
                        fit: BoxFit.cover,
                        gaplessPlayback: true,
                        errorBuilder: (_, _, _) =>
                            const ColoredBox(color: Color(0xFFD9D3BF)),
                      ),
                    if (_loading)
                      const Center(
                        key: Key('new-card-loading'),
                        child: CircularProgressIndicator(),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    const gap = SizedBox(height: 16);
    return Scaffold(
      appBar: AppBar(
        title: const Text('New card'),
        actions: [
          TextButton(
            key: const Key('card-post'),
            onPressed: _posting ? null : _post,
            child: const Text('Post'),
          ),
        ],
      ),
      body: SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('For ${widget.title}', textAlign: TextAlign.center),
              _preview(context),
              Wrap(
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
              ),
              gap,
              TextField(
                key: const Key('card-link'),
                controller: _link,
                focusNode: _linkFocus,
                // Keeps the notice below the field above the keyboard.
                scrollPadding: const EdgeInsets.fromLTRB(20, 20, 20, 110),
                keyboardType: TextInputType.url,
                autocorrect: false,
                textInputAction: TextInputAction.next,
                onChanged: _linkChanged,
                onSubmitted: (_) => _fetch(),
                decoration: InputDecoration(
                  labelText: 'Link (optional)',
                  hintText: 'https://',
                  errorText: _linkError,
                  helperText: _nothingFound
                      ? cardNothingFoundText
                      : cardSiteNotice,
                  helperMaxLines: 5,
                  errorMaxLines: 3,
                ),
              ),
              gap,
              TextField(
                key: const Key('card-caption'),
                controller: _caption,
                maxLength: maxCardCaptionChars,
                maxLengthEnforcement: MaxLengthEnforcement.enforced,
                inputFormatters: const [_CodePointLimit(maxCardCaptionChars)],
                textCapitalization: TextCapitalization.sentences,
                decoration: const InputDecoration(labelText: 'Caption'),
              ),
              gap,
              TextField(
                key: const Key('card-note'),
                controller: _note,
                maxLength: maxCardNoteChars,
                inputFormatters: const [_CodePointLimit(maxCardNoteChars)],
                minLines: 3,
                maxLines: 6,
                textCapitalization: TextCapitalization.sentences,
                decoration: const InputDecoration(
                  labelText: 'Write on the back',
                  helperText: cardBackNotice,
                  helperMaxLines: 3,
                  alignLabelWithHint: true,
                ),
              ),
              if (_error case final error?)
                Text(
                  error,
                  key: const Key('card-error'),
                  style: TextStyle(color: scheme.error),
                ),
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
