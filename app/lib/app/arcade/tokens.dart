// app-ui: Arcade look and Theme choice. A theme is a pair of token sets,
// light and dark, holding its colours AND its look (how rough the lines are,
// whether things tilt and bob, pixel headings, hard shadows); widgets read it
// through the ColorScheme and through [ArcadeTokens] for what a ColorScheme
// has no slot for.
import 'package:flutter/material.dart';

/// Square corners everywhere.
const double arcadeRadius = 0;

/// The border width of every card, button, field, dialog and bubble (reduced
/// from the brief's 4px, then from 2px to 1px after owner review 3: still too
/// heavy on a phone).
const double arcadeBorderWidth = 1;

/// Hard (blur 0) shadow offsets (reduced from 12/4/6 after review; bubbles 2).
const double cardShadow = 6;
const double buttonShadow = 3;
const double bubbleShadow = 2;

/// The corner radius of the Bouncy Balls theme's boxes.
const double ballRadius = 19;

/// The corner radius of the Calm theme's boxes.
const double calmRadius = 16;

/// The heading's red offset shadow.
const double headingShadow = 4;

/// The text scale cap.
const double maxTextScale = 1.3;

const Color _navy = Color(0xFF0F0F23);
const Color _cardDark = Color(0xFF1B1B3A);

/// The dark mode's yellow: a warm amber, duller than pure #FFFF00 and than the
/// lemon #E6D84D (owner review 3: still too bright at night).
const Color _yellow = Color(0xFFD9B84A);
/// The dark heading's offset shadow: a softer red than pure #FF0000, so it
/// does not outshine the dimmer yellow (owner review 3).
const Color _red = Color(0xFFE5484D);
const Color _purple = Color(0xFF764BA2);
/// The light page is butter, and its cards a warm off-white, so no large area
/// reads as pure white (owner review 3).
const Color _butter = Color(0xFFF6EBCB);
const Color _butterCard = Color(0xFFFFFBEF);

/// The light heading's offset shadow: a dull gold, echoing the dark yellow.
const Color _gold = Color(0xFFD9A520);

/// The fills only Calm has (app-ui: Calm look): it draws no line, so what the
/// other themes outline has a fill here.
@immutable
class CalmFills {
  const CalmFills({
    required this.row,
    required this.fieldFocus,
    required this.mention,
    required this.avatar,
    required this.off,
    required this.online,
  });

  /// An unread chat's row.
  final Color row;

  /// The text field being written in, and a row with keyboard focus.
  final Color fieldFocus;

  /// A message that mentions this user.
  final Color mention;

  /// Every avatar.
  final Color avatar;

  /// The track of a switch that is off.
  final Color off;

  /// The mark of someone who is Online.
  final Color online;
}

/// The arcade palette for one brightness.
@immutable
class ArcadeTokens extends ThemeExtension<ArcadeTokens> {
  const ArcadeTokens({
    required this.brightness,
    required this.bg,
    required this.text,
    required this.border,
    required this.card,
    required this.heading,
    required this.headingShadowColor,
    required this.button,
    required this.onButton,
    required this.focus,
    required this.bubbleMine,
    required this.onBubbleMine,
    required this.bubbleTheirs,
    required this.onBubbleTheirs,
    required this.shadow,
    required this.muted,
    required this.error,
    required this.onError,
    required this.mention,
    required this.disabled,
    this.rough = 2,
    this.lively = true,
    this.pixelHeadings = true,
    this.shadowScale = 1,
    this.bouncy = false,
    this.calm,
    this._glass,
    this._bar,
  });

  final Brightness brightness;
  final Color bg;
  final Color text;
  final Color border;
  final Color card;
  final Color heading;
  final Color headingShadowColor;
  final Color button;
  final Color onButton;
  final Color focus;
  final Color bubbleMine;
  final Color onBubbleMine;
  final Color bubbleTheirs;
  final Color onBubbleTheirs;

  /// The hard shadow colour (black in both modes).
  final Color shadow;

  // Derived (outside the owner's validated palette; contrast-tested).
  final Color muted;
  final Color error;
  final Color onError;
  final Color mention;
  final Color disabled;

  // The look (app-ui: Theme choice).

  /// How far a box's corners sit off true, in px; 0 draws straight lines.
  final double rough;

  /// Whether boxes are set askew, bubbles offset and icons bob.
  final bool lively;

  /// Pixel-font headings with a red hard shadow; else plain monospace bold.
  final bool pixelHeadings;

  /// 1 for the hard offset shadows, 0 for none.
  final double shadowScale;

  /// Bouncy Balls (app-ui: Bouncy Balls look): round shapes with no lines,
  /// see-through over drifting balls, in the rounded all-capitals font.
  final bool bouncy;

  /// Calm's own fills (app-ui: Calm look); null in the other themes.
  final CalmFills? calm;

  final Color? _glass;
  final Color? _bar;

  /// Whether this theme draws no borders, rules or shadows.
  bool get lineless => bouncy || calm != null;

  /// The fill of a surface that lies on the page (a field, a tile, a quote).
  Color get glass => _glass ?? card;

  /// The fill of a bar that floats over a list.
  Color get bar => _bar ?? card;

  /// The corner radius of a round theme's boxes; null for square ones.
  double? get radius => bouncy
      ? ballRadius
      : calm != null
      ? calmRadius
      : null;

  static const dark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: _navy,
    text: Colors.white,
    border: Colors.white,
    card: _cardDark,
    heading: _yellow,
    headingShadowColor: _red,
    button: _yellow,
    onButton: _navy,
    focus: _yellow,
    bubbleMine: _yellow,
    onBubbleMine: _navy,
    bubbleTheirs: _cardDark,
    onBubbleTheirs: Colors.white,
    shadow: Colors.black,
    muted: Color(0xFFB4B4D6),
    error: Color(0xFFFF7B7B),
    onError: _navy,
    mention: Color(0xFF00FFFF),
    disabled: Color(0xFF8A8AAD),
  );

  static const light = ArcadeTokens(
    brightness: Brightness.light,
    bg: _butter,
    text: _navy,
    border: _navy,
    card: _butterCard,
    heading: _navy,
    headingShadowColor: _gold,
    button: _purple,
    onButton: Colors.white,
    focus: _navy,
    bubbleMine: _purple,
    onBubbleMine: Colors.white,
    bubbleTheirs: _butterCard,
    onBubbleTheirs: _navy,
    shadow: Colors.black,
    muted: Color(0xFF4A4A6A),
    error: Color(0xFFB00020),
    onError: Colors.white,
    mention: Color(0xFF0057B8),
    disabled: Color(0xFF5E5E78),
  );

  /// Calm, light: no lines, warm paper fills, a brown accent.
  static const calmLight = ArcadeTokens(
    brightness: Brightness.light,
    bg: Color(0xFFF4F1EA),
    text: Color(0xFF2A2722),
    border: Color(0xFF554F45),
    card: Color(0xFFE2DBCB),
    heading: Color(0xFF2A2722),
    headingShadowColor: Colors.transparent,
    button: Color(0xFF8A4510),
    onButton: Color(0xFFFFFFFF),
    focus: Color(0xFF8A4510),
    bubbleMine: Color(0xFFD9CFBA),
    onBubbleMine: Color(0xFF2A2722),
    bubbleTheirs: Color(0xFFF4F1EA),
    onBubbleTheirs: Color(0xFF2A2722),
    shadow: Colors.transparent,
    muted: Color(0xFF554F45),
    error: Color(0xFF8C1D18),
    onError: Color(0xFFFFFFFF),
    mention: Color(0xFF8A4510),
    disabled: Color(0xFF625C51),
    rough: 0,
    lively: false,
    pixelHeadings: false,
    shadowScale: 0,
    calm: CalmFills(
      row: Color(0xFFE9E3D6),
      fieldFocus: Color(0xFFCDC1A6),
      mention: Color(0xFFF0CFA0),
      avatar: Color(0xFFD3C9B4),
      off: Color(0xFF7A7365),
      online: Color(0xFF2C6A3B),
    ),
  );

  /// Calm, dark.
  static const calmDark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: Color(0xFF1A1916),
    text: Color(0xFFEAE6DC),
    border: Color(0xFFC2BBAC),
    card: Color(0xFF36332C),
    heading: Color(0xFFEAE6DC),
    headingShadowColor: Colors.transparent,
    button: Color(0xFFE5B07A),
    onButton: Color(0xFF2B1704),
    focus: Color(0xFFE5B07A),
    bubbleMine: Color(0xFF48433A),
    onBubbleMine: Color(0xFFEAE6DC),
    bubbleTheirs: Color(0xFF1A1916),
    onBubbleTheirs: Color(0xFFEAE6DC),
    shadow: Colors.transparent,
    muted: Color(0xFFC2BBAC),
    error: Color(0xFFFFB4AB),
    onError: Color(0xFF3A0806),
    mention: Color(0xFFE5B07A),
    disabled: Color(0xFFA59E8F),
    rough: 0,
    lively: false,
    pixelHeadings: false,
    shadowScale: 0,
    calm: CalmFills(
      row: Color(0xFF2A2822),
      fieldFocus: Color(0xFF4C463A),
      mention: Color(0xFF5E401C),
      avatar: Color(0xFF48433A),
      off: Color(0xFF8F8878),
      online: Color(0xFF7CC98F),
    ),
  );

  /// Bouncy Balls, light: ink on white, a deep pink accent.
  static const bouncyLight = ArcadeTokens(
    brightness: Brightness.light,
    bg: Colors.white,
    text: Color(0xFF221A2B),
    border: Color(0xFF40384B),
    card: Color(0xFFFFF4F8),
    heading: Color(0xFF221A2B),
    headingShadowColor: Colors.transparent,
    button: Color(0xFF9C0F44),
    onButton: Colors.white,
    focus: Color(0xFF9C0F44),
    bubbleMine: Color(0x24C2185B),
    onBubbleMine: Color(0xFF221A2B),
    bubbleTheirs: Color(0x99FFFFFF),
    onBubbleTheirs: Color(0xFF221A2B),
    shadow: Colors.black,
    muted: Color(0xFF40384B),
    error: Color(0xFF8C1D18),
    onError: Colors.white,
    mention: Color(0xFF123F85),
    disabled: Color(0xFF4F475A),
    rough: 0,
    lively: false,
    pixelHeadings: false,
    shadowScale: 0,
    bouncy: true,
    glass: Color(0x99FFFFFF),
    bar: Color(0xE0FFFFFF),
  );

  /// Bouncy Balls, dark.
  static const bouncyDark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: Color(0xFF17121F),
    text: Color(0xFFF6F0FB),
    border: Color(0xFFDDD5E6),
    card: Color(0xFF2B2238),
    heading: Color(0xFFF6F0FB),
    headingShadowColor: Colors.transparent,
    button: Color(0xFFFFB3CB),
    onButton: Color(0xFF2A0614),
    focus: Color(0xFFFFB3CB),
    bubbleMine: Color(0x26FF8FB3),
    onBubbleMine: Color(0xFFF6F0FB),
    bubbleTheirs: Color(0x14FFFFFF),
    onBubbleTheirs: Color(0xFFF6F0FB),
    shadow: Colors.black,
    muted: Color(0xFFDDD5E6),
    error: Color(0xFFFFB4AB),
    onError: Color(0xFF2A0614),
    mention: Color(0xFFA9D2FF),
    disabled: Color(0xFFBDB3C9),
    rough: 0,
    lively: false,
    pixelHeadings: false,
    shadowScale: 0,
    bouncy: true,
    glass: Color(0x14FFFFFF),
    bar: Color(0xE62B2238),
  );

  static ArcadeTokens of(Brightness brightness) =>
      brightness == Brightness.dark ? dark : light;

  /// The Material colour scheme these tokens map onto, so stock widgets and
  /// every `colorScheme.x` read in the app follow the palette.
  ColorScheme get scheme => ColorScheme(
    brightness: brightness,
    primary: button,
    onPrimary: onButton,
    primaryContainer: button,
    onPrimaryContainer: onButton,
    secondary: bubbleMine,
    onSecondary: onBubbleMine,
    secondaryContainer: bubbleMine,
    onSecondaryContainer: onBubbleMine,
    tertiary: mention,
    onTertiary: bg,
    error: error,
    onError: onError,
    errorContainer: error,
    onErrorContainer: onError,
    surface: bg,
    onSurface: text,
    onSurfaceVariant: muted,
    surfaceContainerLowest: card,
    surfaceContainerLow: card,
    surfaceContainer: card,
    surfaceContainerHigh: bubbleTheirs,
    surfaceContainerHighest: glass,
    outline: border,
    outlineVariant: border,
    shadow: shadow,
    scrim: Colors.black,
    inverseSurface: card,
    onInverseSurface: text,
    inversePrimary: button,
    surfaceTint: Colors.transparent,
  );

  @override
  ArcadeTokens copyWith() => this;

  @override
  ArcadeTokens lerp(ThemeExtension<ArcadeTokens>? other, double t) =>
      t < 0.5 ? this : (other as ArcadeTokens? ?? this);
}

extension ArcadeContext on BuildContext {
  /// The arcade tokens of the current theme.
  ArcadeTokens get arcade =>
      Theme.of(this).extension<ArcadeTokens>() ??
      ArcadeTokens.of(Theme.of(this).brightness);
}
