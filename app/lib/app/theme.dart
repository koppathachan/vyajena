// app-ui: Arcade look (change arcade-restyle). One token set (arcade/tokens.dart),
// light and dark from the system: square corners, 2px borders, hard offset
// shadows, Press Start 2P for headings and labels, the platform monospace for
// body text. Stock Material widgets, themed here, so screens rarely style
// themselves.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'arcade/app_theme.dart';
import 'arcade/arcade_border.dart';
import 'arcade/balls.dart';
import 'arcade/steps.dart';
import 'arcade/tokens.dart';

/// The bundled pixel font (SIL OFL), for headings and labels only.
const String pixelFont = 'PressStart2P';

/// The body font: the platform's monospace.
const String bodyFont = 'monospace';
const List<String> bodyFontFallback = ['Menlo', 'Courier', 'Roboto Mono'];

/// The Bouncy Balls font (SIL OFL): Baloo Chettan 2 with its small letters
/// drawn as capitals, so text shows in capitals and stays as it was written.
const String ballFont = 'BallCaps';

/// The same typeface with its real small letters, for what people wrote.
const String ballTextFont = 'BallText';

/// [style] for text a person wrote (a message, a caption, a name) or a line
/// that may hold some: Bouncy Balls draws it as typed, not in capitals. A style
/// with a font of its own (a polaroid's handwriting) and the other themes keep
/// [style] as it is.
TextStyle? asTyped(BuildContext context, [TextStyle? style]) {
  final font = style?.fontFamily;
  return context.arcade.bouncy && (font == null || font == ballFont)
      ? (style ?? const TextStyle()).copyWith(fontFamily: ballTextFont)
      : style;
}

/// A snack bar whose [text] names a person or a chat, or may (an error).
SnackBar typedSnackBar(String text) => SnackBar(
  content: Builder(builder: (context) => Text(text, style: asTyped(context))),
);

/// The font of small text a widget styles by hand (a letter on an avatar).
String plainFont(ArcadeTokens t) => t.bouncy ? ballFont : bodyFont;

/// The font of a small label a widget styles by hand (an avatar's tag).
String labelFont(ArcadeTokens t) => t.pixelHeadings ? pixelFont : plainFont(t);

TextStyle _ball(double size, Color color, {bool strong = false}) => TextStyle(
  fontFamily: ballFont,
  fontSize: size,
  height: 1.35,
  letterSpacing: size * 0.03,
  color: color,
  fontWeight: strong ? FontWeight.w500 : FontWeight.w400,
);

TextStyle _pixel(double size, Color color, {List<Shadow>? shadows}) =>
    TextStyle(
      letterSpacing: 1,
      fontFamily: pixelFont,
      fontFamilyFallback: bodyFontFallback,
      fontSize: size,
      height: 1.5,
      color: color,
      shadows: shadows,
    );

/// A heading or label in [t]'s heading font: the pixel font, or (a theme
/// without pixel headings) the monospace body in bold, a little larger since
/// the pixel font is one em per glyph.
TextStyle _head(
  ArcadeTokens t,
  double size,
  Color color, {
  List<Shadow>? shadows,
}) => t.pixelHeadings
    ? _pixel(size, color, shadows: shadows)
    : _mono(size < 12 ? size + 4 : size + 2, color, weight: FontWeight.w700);

TextStyle _mono(double size, Color color, {FontWeight? weight}) => TextStyle(
  fontFamily: bodyFont,
  fontFamilyFallback: bodyFontFallback,
  fontSize: size,
  height: 1.4,
  color: color,
  fontWeight: weight,
);

/// A heading's red hard shadow. Dark text on a light background reads
/// thinner than light on dark, so in light mode the heading is also drawn a
/// second time 0.6px to the right (a faux bold that keeps the gaps inside
/// letters such as "m" open) to match the dark mode's weight.
List<Shadow> headingShadows(ArcadeTokens t, [double offset = headingShadow]) =>
    !t.pixelHeadings
    ? const <Shadow>[]
    : [
      Shadow(offset: Offset(offset, offset), color: t.headingShadowColor),
      if (t.brightness == Brightness.light)
        Shadow(offset: const Offset(0.6, 0), color: t.heading),
    ];

/// The text theme: pixel headings and labels, monospace body, never a pixel
/// body.
TextTheme textThemeFor(ArcadeTokens t) {
  if (t.bouncy) return _ballTextTheme(t);
  final heading = headingShadows(t);
  return TextTheme(
    displayLarge: _head(t, 32, t.heading, shadows: heading),
    displayMedium: _head(t, 28, t.heading, shadows: heading),
    displaySmall: _head(t, 24, t.heading, shadows: heading),
    headlineLarge: _head(t, 22, t.heading, shadows: heading),
    headlineMedium: _head(t, 20, t.heading, shadows: heading),
    headlineSmall: _head(t, 16, t.heading, shadows: heading),
    // App-bar and small titles: a 2px shadow, so 16px pixel text stays legible.
    titleLarge: _head(t, 16, t.heading, shadows: headingShadows(t, 2)),
    titleMedium: _mono(15, t.text, weight: FontWeight.bold),
    titleSmall: _mono(13, t.text, weight: FontWeight.bold),
    labelLarge: _head(t, 10, t.text),
    labelMedium: _head(t, 8, t.text),
    labelSmall: _mono(11, t.muted),
    bodyLarge: _mono(15, t.text),
    bodyMedium: _mono(13, t.text),
    bodySmall: _mono(11, t.muted),
  );
}

TextTheme _ballTextTheme(ArcadeTokens t) => TextTheme(
  displayLarge: _ball(36, t.heading),
  displayMedium: _ball(32, t.heading),
  displaySmall: _ball(28, t.heading),
  headlineLarge: _ball(26, t.heading),
  headlineMedium: _ball(24, t.heading),
  headlineSmall: _ball(21, t.heading),
  titleLarge: _ball(19, t.heading),
  titleMedium: _ball(16, t.text, strong: true),
  titleSmall: _ball(15, t.text, strong: true),
  labelLarge: _ball(15, t.text, strong: true),
  labelMedium: _ball(14, t.text, strong: true),
  labelSmall: _ball(13, t.muted),
  // Material's text fields write in bodyLarge.
  bodyLarge: _ball(15, t.text).copyWith(fontFamily: ballTextFont),
  bodyMedium: _ball(15, t.text),
  bodySmall: _ball(14, t.muted),
);

ArcadeBorder _box(
  ArcadeTokens t, {
  double shadow = 0,
  Color? color,
  int seed = 0,
  double? radius,
}) => ArcadeBorder(
  color: color ?? t.border,
  shadow: shadow * t.shadowScale,
  shadowColor: t.shadow,
  seed: seed,
  rough: t.rough,
  radius: radius ?? t.radius,
);

SketchInputBorder _field(ArcadeTokens t, Color color) => SketchInputBorder(
  borderSide: BorderSide(color: color, width: arcadeBorderWidth),
  seed: 11,
  rough: t.rough,
  radius: t.radius,
);

/// A radius that makes any button fully round at its ends.
const double _pill = 100;

/// The shape of a control with no line of its own.
OutlinedBorder _plainShape(ArcadeTokens t) =>
    t.bouncy ? const StadiumBorder() : const RoundedRectangleBorder();

ButtonStyle _buttonStyle(
  ArcadeTokens t, {
  required Color fill,
  required Color onFill,
  bool border = true,
}) => ButtonStyle(
  backgroundColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.disabled) ? t.disabled : fill,
  ),
  foregroundColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.disabled) ? t.bg : onFill,
  ),
  overlayColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.focused)
        ? t.focus.withValues(alpha: 0.35)
        : s.contains(WidgetState.pressed) || s.contains(WidgetState.hovered)
        ? onFill.withValues(alpha: 0.15)
        : null,
  ),
  elevation: const WidgetStatePropertyAll(0),
  shadowColor: const WidgetStatePropertyAll(Colors.transparent),
  surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
  // Pressed (or hovered): the shadow is gone and the face has "moved" onto it.
  shape: WidgetStateProperty.resolveWith(
    (s) => border
        ? _box(
            t,
            radius: t.bouncy ? _pill : null,
            shadow:
                s.contains(WidgetState.pressed) ||
                    s.contains(WidgetState.hovered) ||
                    s.contains(WidgetState.disabled)
                ? 0
                : buttonShadow,
          )
        : _plainShape(t),
  ),
  textStyle: WidgetStatePropertyAll(
    t.bouncy ? _ball(15, t.text, strong: true) : _head(t, 10, t.text),
  ),
  minimumSize: const WidgetStatePropertyAll(Size(64, 44)),
  padding: const WidgetStatePropertyAll(
    EdgeInsets.symmetric(horizontal: 14, vertical: 10),
  ),
  animationDuration: hoverDuration,
  foregroundBuilder: !t.bouncy
      ? null
      : (context, states, child) => BallPress(
          pressed: states.contains(WidgetState.pressed),
          child: child ?? const SizedBox.shrink(),
        ),
  splashFactory: NoSplash.splashFactory,
);

/// The theme for [t].
ThemeData arcadeTheme(ArcadeTokens t) {
  final text = textThemeFor(t);
  final scheme = t.scheme;
  // Under a theme without lines nothing is ruled.
  final line = t.bouncy ? Colors.transparent : t.border;
  return ThemeData(
    useMaterial3: true,
    brightness: t.brightness,
    colorScheme: scheme,
    extensions: [t],
    // See-through pages show the balls behind them (BallPageTransitions).
    scaffoldBackgroundColor: t.bouncy ? Colors.transparent : t.bg,
    canvasColor: t.bouncy ? t.card : t.bg,
    fontFamily: t.bouncy ? ballFont : null,
    pageTransitionsTheme: t.bouncy ? BallPageTransitions.theme : null,
    badgeTheme: t.bouncy
        ? BadgeThemeData(
            backgroundColor: t.button,
            textColor: t.onButton,
            largeSize: 22,
            padding: const EdgeInsets.symmetric(horizontal: 7),
            textStyle: _ball(13, t.onButton, strong: true),
          )
        : null,
    navigationRailTheme: t.bouncy
        ? NavigationRailThemeData(
            backgroundColor: Colors.transparent,
            indicatorColor: t.button,
            selectedIconTheme: IconThemeData(color: t.onButton),
            unselectedIconTheme: IconThemeData(color: t.text),
            selectedLabelTextStyle: _ball(13, t.text, strong: true),
            unselectedLabelTextStyle: _ball(13, t.text),
          )
        : null,
    bannerTheme: t.bouncy
        ? MaterialBannerThemeData(
            backgroundColor: t.glass,
            dividerColor: Colors.transparent,
            contentTextStyle: text.bodyMedium,
          )
        : null,
    textTheme: text,
    primaryTextTheme: text,
    splashFactory: NoSplash.splashFactory,
    highlightColor: t.focus.withValues(alpha: 0.2),
    focusColor: t.focus.withValues(alpha: 0.35),
    hoverColor: Colors.transparent,
    dividerColor: line,
    dividerTheme: DividerThemeData(
      color: line,
      thickness: arcadeBorderWidth,
      space: 2,
    ),
    iconTheme: IconThemeData(color: t.text),
    appBarTheme: AppBarTheme(
      toolbarHeight: t.bouncy ? ballTopBarHeight : null,
      // The bar has no colour to read light or dark from.
      systemOverlayStyle: !t.bouncy
          ? null
          : t.brightness == Brightness.dark
          ? SystemUiOverlayStyle.light
          : SystemUiOverlayStyle.dark,
      backgroundColor: t.bouncy ? Colors.transparent : t.card,
      foregroundColor: t.text,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: false,
      titleTextStyle: text.titleLarge,
      shape: SketchEdgeBorder(
        color: line,
        bottom: true,
        seed: 3,
        rough: t.rough,
      ),
    ),
    cardTheme: CardThemeData(
      color: t.glass,
      elevation: 0,
      shadowColor: Colors.transparent,
      surfaceTintColor: Colors.transparent,
      shape: _box(t, shadow: cardShadow, seed: 1),
      margin: EdgeInsets.fromLTRB(
        2,
        2,
        cardShadow * t.shadowScale + 2,
        cardShadow * t.shadowScale + 2,
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: _buttonStyle(t, fill: t.button, onFill: t.onButton),
    ),
    elevatedButtonTheme: ElevatedButtonThemeData(
      style: _buttonStyle(t, fill: t.button, onFill: t.onButton),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: _buttonStyle(
        t,
        fill: t.glass,
        onFill: t.bouncy ? t.button : t.text,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      // Borderless text buttons read as sentences ("I already have an
      // account: link this device"), so they use the monospace body, bold.
      style:
          _buttonStyle(
            t,
            fill: Colors.transparent,
            onFill: t.text,
            border: false,
          ).copyWith(
            textStyle: WidgetStatePropertyAll(
              t.bouncy
                  ? _ball(15, t.text, strong: true)
                  : _mono(13, t.text, weight: FontWeight.bold),
            ),
          ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(_plainShape(t)),
        foregroundColor: WidgetStatePropertyAll(t.text),
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    floatingActionButtonTheme: FloatingActionButtonThemeData(
      backgroundColor: t.button,
      foregroundColor: t.onButton,
      elevation: 0,
      focusElevation: 0,
      hoverElevation: 0,
      highlightElevation: 0,
      shape: _box(
        t,
        shadow: buttonShadow,
        seed: 5,
        radius: t.bouncy ? _pill : null,
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: t.glass,
      border: _field(t, t.border),
      enabledBorder: _field(t, t.border),
      focusedBorder: _field(t, t.focus),
      errorBorder: _field(t, t.error),
      focusedErrorBorder: _field(t, t.error),
      disabledBorder: _field(t, t.disabled),
      labelStyle: t.bouncy ? _ball(15, t.muted) : _mono(14, t.muted),
      hintStyle: t.bouncy ? _ball(15, t.muted) : _mono(14, t.muted),
      helperStyle: t.bouncy ? _ball(14, t.muted) : null,
      // The core's errors may name a person.
      errorStyle: t.bouncy
          ? _ball(14, t.error).copyWith(fontFamily: ballTextFont)
          : _mono(12, t.error),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: t.focus,
      selectionColor: t.focus.withValues(alpha: 0.35),
      selectionHandleColor: t.focus,
    ),
    dialogTheme: DialogThemeData(
      insetPadding: const EdgeInsets.symmetric(horizontal: 20, vertical: 24),
      backgroundColor: t.card,
      elevation: 0,
      surfaceTintColor: Colors.transparent,
      shape: _box(t, shadow: cardShadow, seed: 7),
      titleTextStyle: text.titleLarge,
      contentTextStyle: text.bodyMedium,
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: t.card,
      modalBackgroundColor: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      shape: _box(t),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: t.bouncy ? 6 : 0,
      shape: _box(t, shadow: buttonShadow),
      textStyle: text.bodyMedium,
      // Menu entries are sentences: the monospace body, not the pixel label.
      labelTextStyle: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.disabled)
            ? text.bodyMedium?.copyWith(color: t.disabled)
            : text.bodyMedium,
      ),
    ),
    snackBarTheme: SnackBarThemeData(
      backgroundColor: t.card,
      contentTextStyle: text.bodyMedium,
      actionTextColor: t.heading,
      elevation: 0,
      shape: _box(t),
    ),
    listTileTheme: ListTileThemeData(
      textColor: t.text,
      iconColor: t.text,
      titleTextStyle: t.bouncy ? _ball(15, t.text) : null,
      subtitleTextStyle: t.bouncy ? _ball(14, t.muted) : null,
      shape: t.bouncy
          ? const RoundedRectangleBorder(
              borderRadius: BorderRadius.all(Radius.circular(ballRadius)),
            )
          : const RoundedRectangleBorder(),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      indicatorColor: t.button,
      indicatorShape: _box(t, seed: 17),
      labelTextStyle: WidgetStatePropertyAll(_head(t, 8, t.text)),
      iconTheme: WidgetStateProperty.resolveWith(
        (s) => IconThemeData(
          color: s.contains(WidgetState.selected) ? t.onButton : t.text,
        ),
      ),
    ),
    progressIndicatorTheme: ProgressIndicatorThemeData(
      color: t.heading,
      circularTrackColor: Colors.transparent,
    ),
    tooltipTheme: TooltipThemeData(
      decoration: sketchBox(
        border: t.border,
        fill: t.card,
        seed: 13,
        rough: t.rough,
        radius: t.radius,
      ),
      textStyle: text.bodySmall?.copyWith(color: t.text),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(
          _box(t, radius: t.bouncy ? _pill : null),
        ),
        side: WidgetStatePropertyAll(
          BorderSide(color: line, width: arcadeBorderWidth),
        ),
        backgroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.button : t.glass,
        ),
        foregroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.onButton : t.text,
        ),
        textStyle: WidgetStatePropertyAll(
          t.bouncy ? _ball(14, t.text, strong: true) : _head(t, 8, t.text),
        ),
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    switchTheme: SwitchThemeData(
      trackOutlineColor: WidgetStatePropertyAll(line),
      thumbColor: WidgetStateProperty.resolveWith(
        (s) => t.bouncy && s.contains(WidgetState.selected)
            ? t.onButton
            : t.heading,
      ),
      trackColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected) 
            ? t.button
            : t.bouncy
            // Glass alone would vanish on the plain page.
            ? t.muted.withValues(alpha: 0.28)
            : t.card,
      ),
    ),
  );
}

/// The Arcade theme, light.
final ThemeData lightTheme = arcadeTheme(ArcadeTokens.light);

/// The Arcade theme, dark.
final ThemeData darkTheme = arcadeTheme(ArcadeTokens.dark);

final Map<ArcadeTokens, ThemeData> _built = {
  ArcadeTokens.light: lightTheme,
  ArcadeTokens.dark: darkTheme,
};

/// The Material theme of [theme] in [brightness] (app-ui: Theme choice).
ThemeData themeFor(AppTheme theme, Brightness brightness) {
  final t = theme.tokens(brightness);
  return _built.putIfAbsent(t, () => arcadeTheme(t));
}

/// Light or dark follows the phone.
const ThemeMode themeMode = ThemeMode.system;
