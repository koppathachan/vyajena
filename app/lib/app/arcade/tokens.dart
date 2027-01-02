// app-ui: Theme choice. A theme is a pair of token sets, light and dark, holding
// its colours and its [Look]; widgets read it through the ColorScheme and
// through [ArcadeTokens] for what a ColorScheme has no slot for.
import 'package:flutter/material.dart';

import 'app_theme.dart';
import 'look.dart';

export 'look.dart';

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

/// The text scale cap.
const double maxTextScale = 1.3;

/// The fills of a pack whose boxes are [BoxLook.filled]: what the others outline
/// has a colour here (app-ui: Calm look).
@immutable
class Fills {
  const Fills({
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

/// One theme's look and its palette for one brightness.
@immutable
class ArcadeTokens extends ThemeExtension<ArcadeTokens> {
  const ArcadeTokens({
    required this.brightness,
    required this.look,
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
    this.people,
    this.fills,
    this._glass,
    this._bar,
  });

  final Brightness brightness;
  final Look look;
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

  /// The strong colours a person's avatar and name take (app-ui: Arcade look);
  /// null where a name's colour comes from [Look.hueFrom].
  final List<Color>? people;

  /// Set in a pack whose boxes are [BoxLook.filled], and only there.
  final Fills? fills;

  final Color? _glass;
  final Color? _bar;

  double get rough => look.rough;

  double get lineWidth => look.lineWidth;

  double get ruleWidth => look.ruleWidth;

  double get shadowScale => look.shadow;

  double? get radius => look.radius;

  /// The fill of a surface that lies on the page (a field, a tile, a quote).
  Color get glass => _glass ?? card;

  /// The fill of a bar that floats over a list.
  Color get bar => _bar ?? card;

  Color ink(TextInk ink) => switch (ink) {
    TextInk.text => text,
    TextInk.muted => muted,
    TextInk.heading => heading,
    TextInk.button => button,
    TextInk.onButton => onButton,
    TextInk.error => error,
  };

  /// The default theme's tokens.
  static ArcadeTokens of(Brightness brightness) =>
      AppTheme.standard.tokens(brightness);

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

  /// What the chosen theme pack gives each place of the app.
  Look get look => arcade.look;
}
