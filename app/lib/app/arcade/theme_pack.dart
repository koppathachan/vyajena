// theme-packs: A theme is a pack of data, and A pack is checked before it is
// offered. Reads a pack's file into a theme, or says why it cannot be used. A
// pack holds no code: it names parts the app already has.
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../theme.dart';
import 'app_theme.dart';
import 'balls.dart';
import 'fire.dart';
import 'tokens.dart';

/// The newest format this app reads.
const int packFormat = 1;

/// The list of packs, in the order they are offered.
const String packListFile = 'assets/themes/packs.json';

String packFile(String id) => 'assets/themes/$id/theme.json';

/// The sound [name] of pack [id]: `send` or `receive`.
String packSoundFile(String id, String name) => 'assets/themes/$id/$name.wav';

/// The fonts a pack can name: those the app ships, and the phone's monospace.
const Set<String> packFonts = {
  pixelFont,
  handFont,
  ballFont,
  ballTextFont,
  bodyFont,
};

/// The least contrast of a text and what is behind it.
const double leastContrast = 4.5;

/// Why a pack cannot be used.
class PackError implements Exception {
  const PackError(this.pack, this.reason);

  final String pack;
  final String reason;

  @override
  String toString() => 'Theme pack $pack left out: $reason';
}

/// The ids in [list] that are on. The default theme is on whatever it says.
List<String> packsOn(String list) {
  final entries = _Fields.list(packListFile, jsonDecode(list));
  final on = <String>[];
  for (final entry in entries) {
    final id = entry.text('id');
    if (entry.flag('on') || id == AppTheme.standardName) on.add(id);
    entry.end();
  }
  return on.contains(AppTheme.standardName)
      ? on
      : [AppTheme.standardName, ...on];
}

/// The theme in [json], the file of pack [id]. Throws a [PackError].
AppTheme readPack(String id, String json) {
  final Object? data;
  try {
    data = jsonDecode(json);
  } on FormatException {
    throw PackError(id, 'the file is not JSON');
  }
  final pack = _Fields(id, '', data);
  final format = pack.whole('format', 1, 1 << 30);
  if (format > packFormat) {
    throw PackError(id, 'format $format is newer than $packFormat');
  }
  if (pack.text('id') != id) throw PackError(id, 'it has another id');
  final label = pack.text('name');
  final description = pack.text('description');
  final sounds = pack.flag('sounds') ? ThemeSounds(id) : ThemeSounds.none;
  final look = _look(pack);
  final light = pack.maybeFields('light');
  final dark = pack.maybeFields('dark');
  pack.end();
  final lightTokens = light == null
      ? null
      : _tokens(light, Brightness.light, look);
  final darkTokens = dark == null ? null : _tokens(dark, Brightness.dark, look);
  final one = lightTokens ?? darkTokens;
  if (one == null) throw PackError(id, 'it has no colours');
  for (final t in [?lightTokens, ?darkTokens]) {
    _checkContrast(id, t);
  }
  return AppTheme(
    name: id,
    label: label,
    description: description,
    sounds: sounds,
    light: lightTokens ?? one,
    dark: darkTokens ?? one,
  );
}

Look _look(_Fields pack) {
  final parts = pack.fields('parts');
  final switches = pack.fields('switches');
  final sizes = pack.fields('sizes');
  final hues = pack.maybeFields('avatarHues');
  final lineWidth = sizes.number('lineWidth', 0.5, 4);
  final sentMs = sizes.maybeNumber('sentMs', 200, 2000);
  final look = Look(
    boxes: parts.part('boxes', BoxLook.values),
    backdrop: parts.part('backdrop', BackdropLook.values),
    barEdge: parts.part('barEdge', BarEdgeLook.values),
    tabs: parts.part('tabs', TabsLook.values),
    actions: parts.part('actions', ActionLook.values),
    icons: parts.part('icons', IconLook.values),
    rows: parts.part('rows', RowLook.values),
    sent: parts.part('sent', SentLook.values),
    received: parts.part('received', ReceivedLook.values),
    card: parts.part('card', CardLook.values),
    petState: parts.part('petState', PetStateLook.values),
    games: parts.part('games', GamesLook.values),
    askew: switches.flag('askew'),
    petsWalk: switches.flag('petsWalk'),
    movesByItself: switches.flag('movesByItself'),
    lineWidth: lineWidth,
    ruleWidth: sizes.maybeNumber('ruleWidth', 0.5, 4) ?? lineWidth,
    rough: sizes.maybeNumber('rough', 0, 4) ?? 0,
    shadow: sizes.maybeNumber('shadow', 0, 1) ?? 0,
    radius: sizes.maybeNumber('radius', 0, 28),
    barHeight: sizes.maybeNumber('barHeight', 40, 96),
    rowHeight: sizes.maybeNumber('rowHeight', 48, 80),
    avatar: sizes.number('avatar', 16, 24),
    counter: sizes.maybeNumber('counter', 11, 16),
    counterDigits: sizes.maybeNumber('counterDigits', 1, 3)?.round() ?? 1,
    sentTime: sentMs == null ? null : Duration(milliseconds: sentMs.round()),
    hueFrom: hues?.number('from', 0, 360) ?? 0,
    hueSpan: hues?.number('span', 0, 360) ?? 360,
    faces: _faces(pack.fields('faces')),
    styles: _styles(pack.fields('styles')),
  );
  for (final fields in [parts, switches, sizes, ?hues]) {
    fields.end();
  }
  for (final style in look.styles.values) {
    if (!look.faces.containsKey(style.face)) {
      throw PackError(pack.pack, 'faces.${style.face.name} is missing');
    }
  }
  final named = look.tabs == TabsLook.bar || look.tabs == TabsLook.pushButtons;
  if (named && !look.styles.containsKey(TextPlace.navLabel)) {
    throw PackError(pack.pack, 'styles.navLabel is missing');
  }
  if (!look.boxes.drawsLines && look.radius == null) {
    throw PackError(pack.pack, 'sizes.radius is missing');
  }
  return look;
}

Map<FacePlace, Face> _faces(_Fields fields) {
  final faces = {
    for (final place in FacePlace.values)
      place: ?switch (place == FacePlace.written
          ? fields.maybeFields(place.name)
          : fields.fields(place.name)) {
        final face? => _face(face),
        null => null,
      },
  };
  fields.end();
  return faces;
}

Face _face(_Fields fields) {
  final family = fields.maybeText('family');
  if (family != null && !packFonts.contains(family)) {
    throw PackError(fields.pack, 'there is no font $family');
  }
  final face = Face(
    family: family,
    fallback: fields.maybeTexts('fallback'),
    height: fields.maybeNumber('height', 1, 2),
    spacing: fields.maybeNumber('spacing', 0, 2) ?? 0,
    spacingEm: fields.maybeNumber('spacingEm', 0, 0.2) ?? 0,
    boldest: fields.maybeWeight('boldest') ?? FontWeight.w700,
    variable: fields.maybeFlag('variable') ?? false,
  );
  fields.end();
  return face;
}

Map<TextPlace, TextLook> _styles(_Fields fields) {
  final styles = <TextPlace, TextLook>{};
  for (final place in TextPlace.values) {
    final style = place.optional
        ? fields.maybeFields(place.name)
        : fields.fields(place.name);
    if (style == null) continue;
    styles[place] = TextLook(
      style.part('face', FacePlace.values),
      style.number('size', 8, 64),
      style.part('color', TextInk.values),
      style.maybeWeight('weight'),
    );
    style.end();
  }
  fields.end();
  return styles;
}

ArcadeTokens _tokens(_Fields colors, Brightness brightness, Look look) {
  final fills = look.boxes == BoxLook.filled ? colors.fields('fills') : null;
  final tokens = ArcadeTokens(
    brightness: brightness,
    look: look,
    bg: colors.color('bg'),
    text: colors.color('text'),
    border: colors.color('border'),
    card: colors.color('card'),
    heading: colors.color('heading'),
    button: colors.color('button'),
    onButton: colors.color('onButton'),
    focus: colors.color('focus'),
    bubbleMine: colors.color('bubbleMine'),
    onBubbleMine: colors.color('onBubbleMine'),
    bubbleTheirs: colors.color('bubbleTheirs'),
    onBubbleTheirs: colors.color('onBubbleTheirs'),
    shadow: colors.color('shadow'),
    muted: colors.color('muted'),
    error: colors.color('error'),
    onError: colors.color('onError'),
    mention: colors.color('mention'),
    disabled: colors.color('disabled'),
    glass: colors.maybeColor('glass'),
    bar: colors.maybeColor('bar'),
    people: colors.maybeColors('people'),
    fills: fills == null
        ? null
        : Fills(
            row: fills.color('row'),
            fieldFocus: fills.color('fieldFocus'),
            mention: fills.color('mention'),
            avatar: fills.color('avatar'),
            off: fills.color('off'),
            online: fills.color('online'),
          ),
  );
  fills?.end();
  colors.end();
  return tokens;
}

/// How well [a] and [b] are told apart (WCAG 2).
double contrastOf(Color a, Color b) {
  final (x, y) = (a.computeLuminance(), b.computeLuminance());
  return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
}

/// What a text on the page in [t] may have behind it.
List<Color> _pages(ArcadeTokens t) => [
  t.bg,
  ...switch (t.look.backdrop) {
    BackdropLook.none => const <Color>[],
    BackdropLook.fire => [
      for (final c in fireColors)
        Color.alphaBlend(c.withValues(alpha: pageFire), t.bg),
    ],
    BackdropLook.balls => [
      for (final c in ballColors)
        Color.alphaBlend(
          c.withValues(alpha: ballOpacity(t.brightness)),
          t.bg,
        ),
    ],
  },
];

void _checkContrast(String id, ArcadeTokens t) {
  const none = Colors.transparent;
  final pages = _pages(t);
  for (final (name, ink, fill) in [
    ('text on the page', t.text, none),
    ('heading on the page', t.heading, none),
    ('muted on the page', t.muted, none),
    ('error on the page', t.error, none),
    ('mention on the page', t.mention, none),
    ('text on card', t.text, t.card),
    ('heading on card', t.heading, t.card),
    ('muted on card', t.muted, t.card),
    ('error on card', t.error, t.card),
    ('text on glass', t.text, t.glass),
    ('muted on glass', t.muted, t.glass),
    ('text on bar', t.text, t.bar),
    ('onButton on button', t.onButton, t.button),
    ('onBubbleMine on bubbleMine', t.onBubbleMine, t.bubbleMine),
    ('onBubbleTheirs on bubbleTheirs', t.onBubbleTheirs, t.bubbleTheirs),
    ('onError on error', t.onError, t.error),
    for (final person in t.people ?? const <Color>[])
      ('people on card', person, t.card),
    if (t.fills case final fills?) ...[
      ('text on fills.row', t.text, fills.row),
      ('text on fills.fieldFocus', t.text, fills.fieldFocus),
      ('text on fills.mention', t.text, fills.mention),
      ('text on fills.avatar', t.text, fills.avatar),
    ],
  ]) {
    final worst = pages
        .map((page) => contrastOf(ink, Color.alphaBlend(fill, page)))
        .reduce(math.min);
    if (worst < leastContrast) {
      throw PackError(
        id,
        '${t.brightness.name}: $name has a contrast of '
        '${worst.toStringAsFixed(2)}',
      );
    }
  }
}

/// The values of one JSON object, each read once; what is left over at [end] is
/// an error, so a misspelt name does not pass.
class _Fields {
  _Fields(this.pack, this._path, Object? json)
    : _json = json is Map<String, Object?>
          ? json
          : throw PackError(pack, '${_path.isEmpty ? 'it' : _path} has no fields');

  static List<_Fields> list(String pack, Object? json) => json is List
      ? [for (final (i, entry) in json.indexed) _Fields(pack, '$i', entry)]
      : throw PackError(pack, 'it is not a list');

  final String pack;
  final String _path;
  final Map<String, Object?> _json;
  final Set<String> _read = {};

  String _name(String key) => _path.isEmpty ? key : '$_path.$key';

  Never _wrong(String key) =>
      throw PackError(pack, '${_name(key)} cannot be ${_json[key]}');

  T? _maybe<T extends Object>(String key) {
    _read.add(key);
    return switch (_json[key]) {
      null => null,
      final T value => value,
      _ => _wrong(key),
    };
  }

  T _need<T extends Object>(String key, T? value) =>
      value ?? (throw PackError(pack, '${_name(key)} is missing'));

  String? maybeText(String key) => _maybe<String>(key);

  String text(String key) {
    final text = _need(key, maybeText(key));
    return text.trim().isEmpty ? _wrong(key) : text;
  }

  List<String>? maybeTexts(String key) {
    final texts = _maybe<List<Object?>>(key);
    if (texts == null) return null;
    return [
      for (final text in texts) text is String ? text : _wrong(key),
    ];
  }

  bool? maybeFlag(String key) => _maybe<bool>(key);

  bool flag(String key) => _need(key, maybeFlag(key));

  double? maybeNumber(String key, double least, double most) {
    final number = _maybe<num>(key)?.toDouble();
    if (number == null) return null;
    return number >= least && number <= most ? number : _wrong(key);
  }

  double number(String key, double least, double most) =>
      _need(key, maybeNumber(key, least, most));

  int whole(String key, int least, int most) {
    final number = _need(key, _maybe<int>(key));
    return number >= least && number <= most ? number : _wrong(key);
  }

  FontWeight? maybeWeight(String key) {
    final weight = _maybe<int>(key);
    if (weight == null) return null;
    return FontWeight.values.where((w) => w.value == weight).firstOrNull ??
        _wrong(key);
  }

  E part<E extends Enum>(String key, List<E> parts) {
    final name = text(key);
    return parts.asNameMap()[name] ?? _wrong(key);
  }

  /// `#RRGGBB`, or `#RRGGBBAA` for a see-through one.
  Color? _color(Object? value) {
    if (value is! String || !_hex.hasMatch(value)) return null;
    final rgb = int.parse(value.substring(1, 7), radix: 16);
    final alpha = value.length == 9
        ? int.parse(value.substring(7), radix: 16)
        : 0xFF;
    return Color(alpha << 24 | rgb);
  }

  static final _hex = RegExp(r'^#([0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$');

  Color? maybeColor(String key) {
    final text = _maybe<String>(key);
    return text == null ? null : _color(text) ?? _wrong(key);
  }

  Color color(String key) => _need(key, maybeColor(key));

  List<Color>? maybeColors(String key) {
    final colors = _maybe<List<Object?>>(key);
    if (colors == null) return null;
    if (colors.isEmpty) _wrong(key);
    return [for (final color in colors) _color(color) ?? _wrong(key)];
  }

  _Fields? maybeFields(String key) {
    _read.add(key);
    final value = _json[key];
    return value == null ? null : _Fields(pack, _name(key), value);
  }

  _Fields fields(String key) => _need(key, maybeFields(key));

  void end() {
    for (final key in _json.keys) {
      if (!_read.contains(key)) {
        throw PackError(pack, '${_name(key)} is not known');
      }
    }
  }
}
