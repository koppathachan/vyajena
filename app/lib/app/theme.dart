// app-ui: Theme choice. One Material theme built from a theme's token set
// (arcade/tokens.dart): its fonts, shapes, lines and shadows. Stock Material
// widgets, themed here, so screens rarely style themselves.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'arcade/app_theme.dart';
import 'arcade/arcade_border.dart';
import 'arcade/balls.dart';
import 'arcade/cabinet.dart';
import 'arcade/chain.dart';
import 'arcade/page_backdrop.dart';
import 'arcade/steps.dart';
import 'arcade/tokens.dart';

/// The bundled pixel font (SIL OFL), for Arcade Max's titles and labels only.
const String pixelFont = 'PressStart2P';

/// The handwriting (SIL OFL) of a polaroid card and of A Lavender dream's titles.
const String handFont = 'Caveat';

/// Arcade Max's body font: the platform's monospace.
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
/// Null where it is the phone's own.
String? plainFont(ArcadeTokens t) => t.bouncy
    ? ballFont
    : t.monospace
    ? bodyFont
    : null;

/// The font of a small label a widget styles by hand (an avatar's tag).
String? labelFont(ArcadeTokens t) => t.cabinet ? pixelFont : plainFont(t);

TextStyle _ball(double size, Color color, {bool strong = false}) => TextStyle(
  fontFamily: ballFont,
  fontSize: size,
  height: 1.35,
  letterSpacing: size * 0.03,
  color: color,
  fontWeight: strong ? FontWeight.w500 : FontWeight.w400,
);

/// The phone's own font (app-ui: Calm look, A Lavender dream look).
TextStyle _sans(double size, Color color, {bool strong = false}) => TextStyle(
  fontSize: size,
  height: 1.4,
  color: color,
  fontWeight: strong ? FontWeight.w600 : FontWeight.w400,
);

/// Text in the font of a theme that is not in monospace.
TextStyle _round(
  ArcadeTokens t,
  double size,
  Color color, {
  bool strong = false,
}) => t.bouncy
    ? _ball(size, color, strong: strong)
    : _sans(size, color, strong: strong);

/// A title in handwriting, whose letters are small for their size.
TextStyle _hand(double size, Color color) => TextStyle(
  fontFamily: handFont,
  fontSize: size,
  height: 1.1,
  color: color,
  fontWeight: FontWeight.w700,
  fontVariations: const [FontVariation('wght', 700)],
);

/// [style] for a list row, which animates from the default row's when the theme
/// changes: the two must both inherit nothing.
TextStyle _row(TextStyle style) =>
    style.copyWith(inherit: false, textBaseline: TextBaseline.alphabetic);

TextStyle _pixel(double size, Color color) => TextStyle(
  letterSpacing: 1,
  fontFamily: pixelFont,
  fontFamilyFallback: bodyFontFallback,
  fontSize: size,
  height: 1.5,
  color: color,
);

/// A heading or label of [size] in the pixel font, or what stands for it in
/// [t]: a title in handwriting, a label in the phone's own font, or the
/// monospace in bold, a little larger since the pixel font is one em per glyph.
TextStyle _head(ArcadeTokens t, double size, Color color) => t.cabinet
    ? _pixel(size, color)
    : !t.handwritten
    ? _mono(size < 12 ? size + 4 : size + 2, color, weight: FontWeight.w700)
    : size >= 16
    ? _hand(size * 1.75, color)
    : _sans(size < 10 ? 12 : 14, color, strong: true);

TextStyle _mono(double size, Color color, {FontWeight? weight}) => TextStyle(
  fontFamily: bodyFont,
  fontFamilyFallback: bodyFontFallback,
  fontSize: size,
  height: 1.4,
  color: color,
  fontWeight: weight,
);

/// The text theme: titles and labels in the theme's heading font, and a body
/// that is never in it.
TextTheme textThemeFor(ArcadeTokens t) {
  if (t.bouncy) return _ballTextTheme(t);
  if (t.calm != null) return _sansTextTheme(t);
  final titles = TextTheme(
    displayLarge: _head(t, 32, t.heading),
    displayMedium: _head(t, 28, t.heading),
    displaySmall: _head(t, 24, t.heading),
    headlineLarge: _head(t, 22, t.heading),
    headlineMedium: _head(t, 20, t.heading),
    headlineSmall: _head(t, 16, t.heading),
    titleLarge: _head(t, 16, t.heading),
  );
  if (t.handwritten) return _sansTextTheme(t).merge(titles);
  return titles.copyWith(
    titleMedium: _mono(15, t.text, weight: FontWeight.bold),
    titleSmall: _mono(13, t.text, weight: FontWeight.bold),
    labelLarge: _pixel(10, t.text),
    labelMedium: _pixel(8, t.text),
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

TextTheme _sansTextTheme(ArcadeTokens t) => TextTheme(
  displayLarge: _sans(34, t.heading, strong: true),
  displayMedium: _sans(30, t.heading, strong: true),
  displaySmall: _sans(26, t.heading, strong: true),
  headlineLarge: _sans(24, t.heading, strong: true),
  headlineMedium: _sans(22, t.heading, strong: true),
  headlineSmall: _sans(20, t.heading, strong: true),
  titleLarge: _sans(20, t.heading, strong: true),
  titleMedium: _sans(16, t.text, strong: true),
  titleSmall: _sans(16, t.text, strong: true),
  labelLarge: _sans(14, t.text, strong: true),
  labelMedium: _sans(14, t.text, strong: true),
  labelSmall: _sans(12, t.muted),
  bodyLarge: _sans(16, t.text),
  bodyMedium: _sans(16, t.text),
  bodySmall: _sans(14, t.muted),
);

ArcadeBorder _box(
  ArcadeTokens t, {
  double shadow = 0,
  Color? color,
  int seed = 0,
  double? radius,
}) => ArcadeBorder(
  color: color ?? t.border,
  width: t.lineWidth,
  shadow: shadow * t.shadowScale,
  shadowColor: t.shadow,
  seed: seed,
  rough: t.rough,
  radius: radius ?? t.radius,
);

SketchInputBorder _field(ArcadeTokens t, Color color) => SketchInputBorder(
  borderSide: BorderSide(color: color, width: t.lineWidth),
  seed: 11,
  rough: t.rough,
  radius: t.radius,
);

/// The phone's own bars in a theme of [brightness]: their icons readable on it,
/// and no strip in the phone's colour behind Android's navigation buttons.
SystemUiOverlayStyle _systemBars(Brightness brightness) {
  final icons = brightness == Brightness.dark
      ? Brightness.light
      : Brightness.dark;
  return SystemUiOverlayStyle(
    statusBarColor: Colors.transparent,
    statusBarBrightness: brightness,
    statusBarIconBrightness: icons,
    systemNavigationBarColor: Colors.transparent,
    systemNavigationBarIconBrightness: icons,
    systemNavigationBarContrastEnforced: false,
  );
}

/// The height of a top bar whose title is in handwriting.
const double handTopBarHeight = 64;

/// A radius that makes any button fully round at its ends.
const double _pill = 100;

/// The shape of a control with no line of its own.
OutlinedBorder _plainShape(ArcadeTokens t) =>
    t.lineless ? const StadiumBorder() : const RoundedRectangleBorder();

/// Whether a button swaps its fill and its label's colour: under Calm, with no
/// line to draw round it, that is how keyboard focus shows (app-ui: Calm states
/// without lines).
bool _swapped(ArcadeTokens t, Set<WidgetState> states) =>
    t.calm != null && states.contains(WidgetState.focused);

/// The colours of a focused control under Calm that is otherwise filled with
/// [fill]. The dark fill is too near the accent to be seen to change, so what
/// is filled with the accent turns light and warm instead.
({Color fill, Color ink}) calmFocusColors(ArcadeTokens t, Color? fill) =>
    fill == t.button
    ? (fill: t.calm!.mention, ink: t.text)
    : (fill: t.text, ink: t.bg);

/// The colours of an icon button filled with [fill], or bare when it is null.
({WidgetStateProperty<Color?> fill, WidgetStateProperty<Color?> icon})
iconButtonColors(ArcadeTokens t, {Color? fill, required Color icon}) => (
  fill: WidgetStateProperty.resolveWith(
    (s) => _swapped(t, s)
        ? calmFocusColors(t, fill).fill
        : s.contains(WidgetState.disabled)
        ? fill?.withValues(alpha: 0.5)
        : fill,
  ),
  icon: WidgetStateProperty.resolveWith(
    (s) => _swapped(t, s)
        ? calmFocusColors(t, fill).ink
        : s.contains(WidgetState.disabled)
        ? icon.withValues(alpha: 0.7)
        : icon,
  ),
);

ButtonStyle _buttonStyle(
  ArcadeTokens t, {
  required Color fill,
  required Color onFill,
  bool border = true,
}) => ButtonStyle(
  backgroundColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.disabled)
        ? t.disabled
        : _swapped(t, s)
        ? calmFocusColors(t, fill).fill
        : fill,
  ),
  foregroundColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.disabled)
        ? t.bg
        : _swapped(t, s)
        ? calmFocusColors(t, fill).ink
        : onFill,
  ),
  overlayColor: WidgetStateProperty.resolveWith(
    (s) => _swapped(t, s)
        ? Colors.transparent
        : s.contains(WidgetState.focused)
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
            radius: t.lineless ? _pill : null,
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
    t.monospace ? _head(t, 10, t.text) : _round(t, 15, t.text, strong: true),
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
  final line = t.lineless ? Colors.transparent : t.border;
  final seeThrough = t.bouncy || t.cabinet;
  return ThemeData(
    useMaterial3: true,
    brightness: t.brightness,
    colorScheme: scheme,
    extensions: [t],
    // See-through pages show what moves behind them (BackdropPageTransitions).
    scaffoldBackgroundColor: seeThrough ? Colors.transparent : t.bg,
    canvasColor: t.bouncy ? t.card : t.bg,
    fontFamily: t.bouncy ? ballFont : null,
    pageTransitionsTheme: seeThrough ? BackdropPageTransitions.theme : null,
    badgeTheme: t.cabinet
        ? BadgeThemeData(
            backgroundColor: t.button,
            textColor: t.onButton,
            textStyle: _pixel(8, t.onButton),
          )
        : t.lineless
        ? BadgeThemeData(
            backgroundColor: t.button,
            textColor: t.onButton,
            largeSize: 22,
            padding: const EdgeInsets.symmetric(horizontal: 7),
            textStyle: _round(t, 13, t.onButton, strong: true),
          )
        : null,
    navigationRailTheme: t.lineless
        ? NavigationRailThemeData(
            backgroundColor: t.calm?.row ?? Colors.transparent,
            indicatorColor: t.button,
            selectedIconTheme: IconThemeData(color: t.onButton),
            unselectedIconTheme: IconThemeData(color: t.text),
            selectedLabelTextStyle: _round(t, 13, t.text, strong: true),
            unselectedLabelTextStyle: _round(t, 13, t.text),
          )
        : null,
    bannerTheme: t.lineless
        ? MaterialBannerThemeData(
            backgroundColor: t.glass,
            dividerColor: Colors.transparent,
            contentTextStyle: text.bodyMedium,
          )
        : null,
    chipTheme: t.lineless
        ? null
        : ChipThemeData(backgroundColor: t.card, shape: _box(t, seed: 41)),
    checkboxTheme: t.lineless
        ? null
        : CheckboxThemeData(shape: _box(t, seed: 43)),
    textTheme: text,
    primaryTextTheme: text,
    splashFactory: NoSplash.splashFactory,
    highlightColor: t.focus.withValues(alpha: 0.2),
    focusColor: t.calm?.fieldFocus ?? t.focus.withValues(alpha: 0.35),
    hoverColor: Colors.transparent,
    dividerColor: line,
    dividerTheme: DividerThemeData(
      color: line,
      thickness: t.lineWidth,
      space: 2,
    ),
    iconTheme: IconThemeData(color: t.text),
    appBarTheme: AppBarTheme(
      toolbarHeight: t.bouncy
          ? ballTopBarHeight
          // A title in handwriting and the user under it, at the largest text.
          : t.handwritten
          ? handTopBarHeight
          : t.cabinet
          ? chainBarHeight
          : null,
      // The bar has no colour to read light or dark from.
      systemOverlayStyle: t.cabinet || t.handwritten
          ? _systemBars(t.brightness)
          : !t.bouncy
          ? null
          : t.brightness == Brightness.dark
          ? SystemUiOverlayStyle.light
          : SystemUiOverlayStyle.dark,
      backgroundColor: t.bouncy
          ? Colors.transparent
          : t.calm != null
          ? t.bg
          : t.card,
      foregroundColor: t.text,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: false,
      titleTextStyle: text.titleLarge,
      shape: t.cabinet
          ? cabinetBar(t)
          : SketchEdgeBorder(
              color: line,
              width: t.ruleWidth,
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
      // account: link this device"), so they use the body font, bold.
      style:
          _buttonStyle(
            t,
            fill: Colors.transparent,
            onFill: t.text,
            border: false,
          ).copyWith(
            textStyle: WidgetStatePropertyAll(
              t.monospace
                  ? _mono(13, t.text, weight: FontWeight.bold)
                  : _round(t, 15, t.text, strong: true),
            ),
          ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(_plainShape(t)),
        backgroundColor: iconButtonColors(t, icon: t.text).fill,
        foregroundColor: t.calm == null
            ? WidgetStatePropertyAll(t.text)
            : iconButtonColors(t, icon: t.text).icon,
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    floatingActionButtonTheme: FloatingActionButtonThemeData(
      backgroundColor: t.button,
      foregroundColor: t.calm == null
          ? t.onButton
          : WidgetStateColor.resolveWith(
              (s) => s.contains(WidgetState.focused) ? t.text : t.onButton,
            ),
      focusColor: t.calm?.mention,
      elevation: 0,
      focusElevation: 0,
      hoverElevation: 0,
      highlightElevation: 0,
      shape: _box(
        t,
        shadow: buttonShadow,
        seed: 5,
        radius: t.lineless ? _pill : null,
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: switch (t.calm) {
        final CalmFills calm => WidgetStateColor.resolveWith(
          (s) => s.contains(WidgetState.focused) ? calm.fieldFocus : t.glass,
        ),
        null => t.glass,
      },
      border: _field(t, t.border),
      enabledBorder: _field(t, t.border),
      focusedBorder: _field(t, t.focus),
      errorBorder: _field(t, t.error),
      focusedErrorBorder: _field(t, t.error),
      disabledBorder: _field(t, t.disabled),
      labelStyle: t.monospace ? _mono(14, t.muted) : _round(t, 15, t.muted),
      floatingLabelStyle: t.calm == null
          ? null
          : WidgetStateTextStyle.resolveWith(
              (s) => _sans(
                15,
                s.contains(WidgetState.error) ? t.error : t.text,
                strong: s.contains(WidgetState.focused),
              ),
            ),
      hintStyle: t.monospace
          ? _mono(14, t.muted)
          : _round(t, t.bouncy ? 15 : 16, t.muted),
      helperStyle: t.monospace ? null : _round(t, 14, t.muted),
      // The core's errors may name a person.
      errorStyle: t.bouncy
          ? _ball(14, t.error).copyWith(fontFamily: ballTextFont)
          : t.monospace
          ? _mono(12, t.error)
          : _sans(14, t.error, strong: true),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: t.focus,
      selectionColor: t.focus.withValues(alpha: 0.35),
      selectionHandleColor: t.focus,
    ),
    dialogTheme: DialogThemeData(
      insetPadding: const EdgeInsets.symmetric(horizontal: 20, vertical: 24),
      backgroundColor: t.calm != null ? t.bg : t.card,
      elevation: 0,
      surfaceTintColor: Colors.transparent,
      shape: _box(t, shadow: cardShadow, seed: 7),
      titleTextStyle: text.titleLarge,
      contentTextStyle: text.bodyMedium,
    ),
    bottomSheetTheme: BottomSheetThemeData(
      // Dimmed pages lie behind sheets and dialogs, so under Calm they are
      // page-coloured and the fields in them keep a fill of their own.
      backgroundColor: t.calm != null ? t.bg : t.card,
      modalBackgroundColor: t.calm != null ? t.bg : t.card,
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
      // Menu entries are sentences: the body font, not the pixel label.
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
      titleTextStyle: t.monospace
          ? null
          : _row(_round(t, t.bouncy ? 15 : 16, t.text)),
      subtitleTextStyle: t.monospace ? null : _row(_round(t, 14, t.muted)),
      minVerticalPadding: t.calm != null ? 8 : null,
      shape: t.lineless
          ? RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(t.radius!),
            )
          : const RoundedRectangleBorder(),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      // Arcade Max lights up the chosen tab itself; the others fill a box.
      indicatorColor: t.cabinet ? Colors.transparent : t.button,
      indicatorShape: t.cabinet
          ? const RoundedRectangleBorder()
          : _box(t, seed: 17),
      labelTextStyle: WidgetStateProperty.resolveWith(
        (s) => t.cabinet
            ? _pixel(8, s.contains(WidgetState.selected) ? t.button : t.text)
            : _head(t, 8, t.text),
      ),
      iconTheme: WidgetStateProperty.resolveWith(
        (s) => IconThemeData(
          color: !s.contains(WidgetState.selected)
              ? t.text
              : t.cabinet
              ? t.button
              : t.onButton,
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
        width: t.lineWidth,
        seed: 13,
        rough: t.rough,
        radius: t.radius,
      ),
      textStyle: text.bodySmall?.copyWith(color: t.text),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(
          _box(t, radius: t.lineless ? _pill : null),
        ),
        side: WidgetStatePropertyAll(
          BorderSide(color: line, width: t.lineWidth),
        ),
        backgroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.button : t.glass,
        ),
        foregroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.onButton : t.text,
        ),
        textStyle: WidgetStatePropertyAll(
          t.monospace
              ? _head(t, 8, t.text)
              : _round(t, 14, t.text, strong: true),
        ),
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    switchTheme: SwitchThemeData(
      // A switch has no line of its own in handwriting: its track is filled.
      trackOutlineColor: WidgetStatePropertyAll(
        t.handwritten ? Colors.transparent : line,
      ),
      // Never by colour alone: a tick, and the thumb's place.
      thumbIcon: t.calm == null && !t.handwritten
          ? null
          : WidgetStateProperty.resolveWith(
              (s) => s.contains(WidgetState.selected)
                  ? Icon(Icons.check, color: t.button)
                  : null,
            ),
      thumbColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected)
            ? t.onButton
            : t.calm != null || t.handwritten
            ? t.bg
            : t.heading,
      ),
      trackColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected)
            ? t.button
            : t.calm != null
            ? t.calm!.off
            : t.handwritten
            ? t.disabled
            : t.bouncy
            // Glass alone would vanish on the plain page.
            ? t.muted.withValues(alpha: 0.28)
            : t.card,
      ),
    ),
  );
}

/// The default theme, light.
final ThemeData lightTheme = themeFor(AppTheme.standard, Brightness.light);

/// The default theme, dark.
final ThemeData darkTheme = themeFor(AppTheme.standard, Brightness.dark);

final Map<ArcadeTokens, ThemeData> _built = {};

/// The Material theme of [theme] in [brightness] (app-ui: Theme choice).
ThemeData themeFor(AppTheme theme, Brightness brightness) {
  final t = theme.tokens(brightness);
  return _built.putIfAbsent(t, () => arcadeTheme(t));
}

/// Light or dark follows the phone.
const ThemeMode themeMode = ThemeMode.system;
