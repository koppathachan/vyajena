// app-ui: Arcade look, A Lavender dream look and Theme choice. A theme is a
// pair of token sets, light and dark, holding its colours AND its look (how
// rough the lines are, whether things tilt and bob, the heading font, hard
// shadows); widgets read it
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

/// The text scale cap.
const double maxTextScale = 1.3;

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

/// One theme's palette and look for one brightness.
@immutable
class ArcadeTokens extends ThemeExtension<ArcadeTokens> {
  const ArcadeTokens({
    required this.brightness,
    required this.bg,
    required this.text,
    required this.border,
    required this.card,
    required this.heading,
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
    this.rough = 0,
    this.lineWidth = arcadeBorderWidth,
    this.askew = false,
    this.bobs = false,
    this.handwritten = false,
    this.people,
    this.shadowScale = 0,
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
  final Color button;
  final Color onButton;
  final Color focus;
  final Color bubbleMine;
  final Color onBubbleMine;
  final Color bubbleTheirs;
  final Color onBubbleTheirs;

  /// The hard shadow colour.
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

  /// How thick a box's line is.
  final double lineWidth;

  /// Whether icons and buttons are set a little askew.
  final bool askew;

  /// Whether icons bob like sprites.
  final bool bobs;

  /// A Lavender dream (app-ui: A Lavender dream look): titles in handwriting
  /// over text in the phone's own font.
  final bool handwritten;

  /// Arcade Max (app-ui: Arcade look): the strong colours a person's avatar
  /// and name take; null in the other themes.
  final List<Color>? people;

  /// 1 for the hard offset shadows, 0 for none.
  final double shadowScale;

  /// Bouncy Balls (app-ui: Bouncy Balls look): round shapes with no lines,
  /// see-through over drifting balls, in the rounded all-capitals font.
  final bool bouncy;

  /// Calm's own fills (app-ui: Calm look); null in the other themes.
  final CalmFills? calm;

  final Color? _glass;
  final Color? _bar;

  /// Arcade Max: pixel titles and labels, scan lines on the bars, two-digit
  /// counters.
  bool get cabinet => people != null;

  /// Whether text is in the platform's monospace.
  bool get monospace => !lineless && !handwritten;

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

  /// A Lavender dream, light: deep violet on lavender.
  static const lavenderLight = ArcadeTokens(
    brightness: Brightness.light,
    bg: Color(0xFFEFE8FB),
    text: Color(0xFF2C2147),
    border: Color(0xFF6A55A6),
    card: Color(0xFFFBF8FF),
    heading: Color(0xFF6344AE),
    button: Color(0xFF6344AE),
    onButton: Color(0xFFFFFFFF),
    focus: Color(0xFF6344AE),
    bubbleMine: Color(0xFFD5C6F5),
    onBubbleMine: Color(0xFF2C2147),
    bubbleTheirs: Color(0xFFFBF8FF),
    onBubbleTheirs: Color(0xFF2C2147),
    shadow: Color(0xFFCDBDEE),
    muted: Color(0xFF574A78),
    error: Color(0xFFA3173F),
    onError: Color(0xFFFFFFFF),
    mention: Color(0xFF8A2C86),
    disabled: Color(0xFF6B6088),
    rough: 2,
    askew: true,
    bobs: true,
    handwritten: true,
    shadowScale: 1,
  );

  /// A Lavender dream, dark: pale lavender on deep violet.
  static const lavenderDark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: Color(0xFF1E1733),
    text: Color(0xFFF1EBFF),
    border: Color(0xFFA995E0),
    card: Color(0xFF2B2247),
    heading: Color(0xFFC9B5FA),
    button: Color(0xFFC9B5FA),
    onButton: Color(0xFF241A3F),
    focus: Color(0xFFC9B5FA),
    bubbleMine: Color(0xFF4D3C85),
    onBubbleMine: Color(0xFFF7F2FF),
    bubbleTheirs: Color(0xFF2B2247),
    onBubbleTheirs: Color(0xFFF1EBFF),
    shadow: Color(0xFF120D20),
    muted: Color(0xFFBDB0DD),
    error: Color(0xFFFF9DB0),
    onError: Color(0xFF2A0614),
    mention: Color(0xFFF3A6EA),
    disabled: Color(0xFF9A8DBB),
    rough: 2,
    askew: true,
    bobs: true,
    handwritten: true,
    shadowScale: 1,
  );

  /// Arcade Max, light: blue lines and red titles on a cool near-white.
  static const arcadeMaxLight = ArcadeTokens(
    brightness: Brightness.light,
    bg: Color(0xFFEEF1F8),
    text: Color(0xFF0B0B14),
    border: Color(0xFF1C3FE0),
    card: Color(0xFFFFFFFF),
    heading: Color(0xFFC40018),
    button: Color(0xFFC40018),
    onButton: Color(0xFFFFFFFF),
    focus: Color(0xFFC40018),
    bubbleMine: Color(0xFF1C3FE0),
    onBubbleMine: Color(0xFFFFFFFF),
    bubbleTheirs: Color(0xFFFFFFFF),
    onBubbleTheirs: Color(0xFF0B0B14),
    shadow: Colors.transparent,
    muted: Color(0xFF4A4F66),
    error: Color(0xFFA30014),
    onError: Color(0xFFFFFFFF),
    mention: Color(0xFFC40018),
    disabled: Color(0xFF5A6078),
    lineWidth: 2,
    bobs: true,
    people: [
      Color(0xFFC40018),
      Color(0xFF0A6B2C),
      Color(0xFFA3147F),
      Color(0xFF1C3FE0),
      Color(0xFF8A4B00),
    ],
  );

  /// Arcade Max, dark: a cabinet's screen, blue lines and yellow titles on
  /// near-black.
  static const arcadeMaxDark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: Color(0xFF050507),
    text: Color(0xFFF4F4F4),
    border: Color(0xFF3F74FF),
    card: Color(0xFF0C0D16),
    heading: Color(0xFFFFE100),
    button: Color(0xFFFFE100),
    onButton: Color(0xFF050507),
    focus: Color(0xFFFFE100),
    bubbleMine: Color(0xFF1C3FE0),
    onBubbleMine: Color(0xFFFFFFFF),
    bubbleTheirs: Color(0xFF0C0D16),
    onBubbleTheirs: Color(0xFFF4F4F4),
    shadow: Colors.transparent,
    muted: Color(0xFFA9AFC6),
    error: Color(0xFFFF6B6B),
    onError: Color(0xFF050507),
    mention: Color(0xFFFFE100),
    disabled: Color(0xFF8A90AB),
    lineWidth: 2,
    bobs: true,
    people: [
      Color(0xFFFF4040),
      Color(0xFF3DFF6E),
      Color(0xFFFF7AE0),
      Color(0xFF35E0FF),
      Color(0xFFFFE100),
    ],
  );

  /// Calm, light: no lines, pale green fills, a green accent.
  static const calmLight = ArcadeTokens(
    brightness: Brightness.light,
    bg: Color(0xFFEBF4EB),
    text: Color(0xFF212924),
    border: Color(0xFF445348),
    card: Color(0xFFCDE1D0),
    heading: Color(0xFF212924),
    button: Color(0xFF18643B),
    onButton: Color(0xFFFFFFFF),
    focus: Color(0xFF18643B),
    bubbleMine: Color(0xFFB7D8BC),
    onBubbleMine: Color(0xFF212924),
    bubbleTheirs: Color(0xFFEBF4EB),
    onBubbleTheirs: Color(0xFF212924),
    shadow: Colors.transparent,
    muted: Color(0xFF445348),
    error: Color(0xFF8C1D18),
    onError: Color(0xFFFFFFFF),
    mention: Color(0xFF18643B),
    disabled: Color(0xFF526055),
    calm: CalmFills(
      row: Color(0xFFD7E8D9),
      fieldFocus: Color(0xFFA6CBAF),
      mention: Color(0xFFD1DC6A),
      avatar: Color(0xFFB4D1BB),
      off: Color(0xFF65796A),
      online: Color(0xFF196B40),
    ),
  );

  /// Calm, dark.
  static const calmDark = ArcadeTokens(
    brightness: Brightness.dark,
    bg: Color(0xFF151A17),
    text: Color(0xFFDEE9DF),
    border: Color(0xFFAEC0B1),
    card: Color(0xFF2A362E),
    heading: Color(0xFFDEE9DF),
    button: Color(0xFF7ECA98),
    onButton: Color(0xFF082012),
    focus: Color(0xFF7ECA98),
    bubbleMine: Color(0xFF34483B),
    onBubbleMine: Color(0xFFDEE9DF),
    bubbleTheirs: Color(0xFF151A17),
    onBubbleTheirs: Color(0xFFDEE9DF),
    shadow: Colors.transparent,
    muted: Color(0xFFAEC0B1),
    error: Color(0xFFFFB4AB),
    onError: Color(0xFF3A0806),
    mention: Color(0xFF7ECA98),
    disabled: Color(0xFF91A394),
    calm: CalmFills(
      row: Color(0xFF212A24),
      fieldFocus: Color(0xFF374B3D),
      mention: Color(0xFF45491C),
      avatar: Color(0xFF34483B),
      off: Color(0xFF7A8E7D),
      online: Color(0xFF7AC995),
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
    bouncy: true,
    glass: Color(0x14FFFFFF),
    bar: Color(0xE62B2238),
  );

  /// The default theme's tokens.
  static ArcadeTokens of(Brightness brightness) =>
      brightness == Brightness.dark ? lavenderDark : lavenderLight;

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
