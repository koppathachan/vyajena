// app-ui: Theme choice. One Material theme built from a theme's token set
// (arcade/tokens.dart): its fonts, shapes, lines and shadows. Stock Material
// widgets, themed here, so screens rarely style themselves.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'arcade/app_theme.dart';
import 'arcade/arcade_border.dart';
import 'arcade/balls.dart';
import 'arcade/cabinet.dart';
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
/// that may hold some: a pack whose body font changes the letters has another
/// for it. A style with a font of its own (a polaroid's handwriting) and the
/// other packs keep [style] as it is.
TextStyle? asTyped(BuildContext context, [TextStyle? style]) {
  final look = context.look;
  final written = look.written;
  final font = style?.fontFamily;
  return written != null && (font == null || font == look.body.family)
      ? (style ?? const TextStyle()).copyWith(fontFamily: written.family)
      : style;
}

/// A snack bar whose [text] names a person or a chat, or may (an error).
SnackBar typedSnackBar(String text) => SnackBar(
  content: Builder(builder: (context) => Text(text, style: asTyped(context))),
);

/// The font of small text a widget styles by hand (a letter on an avatar).
/// Null where it is the phone's own.
String? plainFont(ArcadeTokens t) => t.look.body.family;

/// The font of a small label a widget styles by hand (an avatar's tag).
String? labelFont(ArcadeTokens t) => t.look.label.family;

/// The pack's style for [place]; null where it leaves it to Material.
TextStyle? packStyle(ArcadeTokens t, TextPlace place) {
  final look = t.look.styles[place];
  if (look == null) return null;
  final face = t.look.faces[look.face]!;
  final spacing = face.spacing + face.spacingEm * look.size;
  return TextStyle(
    fontFamily: face.family,
    fontFamilyFallback: face.fallback,
    fontSize: look.size,
    height: face.height,
    letterSpacing: spacing == 0 ? null : spacing,
    color: t.ink(look.ink),
    fontWeight: look.weight,
    fontVariations: face.variable
        ? [
            FontVariation(
              'wght',
              (look.weight ?? FontWeight.w400).value.toDouble(),
            ),
          ]
        : null,
  );
}

/// [style] for a list row, which animates from the default row's when the theme
/// changes: the two must both inherit nothing.
TextStyle _row(TextStyle style) =>
    style.copyWith(inherit: false, textBaseline: TextBaseline.alphabetic);

/// The text theme: each style as the pack sets it.
TextTheme textThemeFor(ArcadeTokens t) => TextTheme(
  displayLarge: packStyle(t, TextPlace.displayLarge),
  displayMedium: packStyle(t, TextPlace.displayMedium),
  displaySmall: packStyle(t, TextPlace.displaySmall),
  headlineLarge: packStyle(t, TextPlace.headlineLarge),
  headlineMedium: packStyle(t, TextPlace.headlineMedium),
  headlineSmall: packStyle(t, TextPlace.headlineSmall),
  titleLarge: packStyle(t, TextPlace.titleLarge),
  titleMedium: packStyle(t, TextPlace.titleMedium),
  titleSmall: packStyle(t, TextPlace.titleSmall),
  labelLarge: packStyle(t, TextPlace.labelLarge),
  labelMedium: packStyle(t, TextPlace.labelMedium),
  labelSmall: packStyle(t, TextPlace.labelSmall),
  bodyLarge: packStyle(t, TextPlace.bodyLarge),
  bodyMedium: packStyle(t, TextPlace.bodyMedium),
  bodySmall: packStyle(t, TextPlace.bodySmall),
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

/// A radius that makes any button fully round at its ends.
const double _pill = 100;

/// The shape of a control with no line of its own.
OutlinedBorder _plainShape(ArcadeTokens t) =>
    t.look.boxes.drawsLines
    ? const RoundedRectangleBorder()
    : const StadiumBorder();

/// Whether a button swaps its fill and its label's colour: of filled boxes, with
/// no line to draw round them, that is how keyboard focus shows (app-ui: Calm
/// states without lines).
bool _swapped(ArcadeTokens t, Set<WidgetState> states) =>
    t.fills != null && states.contains(WidgetState.focused);

/// The colours of a focused control with filled boxes that otherwise has the fill
/// [fill]. The dark fill is too near the accent to be seen to change, so what
/// is filled with the accent turns light and warm instead.
({Color fill, Color ink}) filledFocusColors(ArcadeTokens t, Color? fill) =>
    fill == t.button
    ? (fill: t.fills?.mention ?? t.card, ink: t.text)
    : (fill: t.text, ink: t.bg);

/// The colours of an icon button filled with [fill], or bare when it is null.
({WidgetStateProperty<Color?> fill, WidgetStateProperty<Color?> icon})
iconButtonColors(ArcadeTokens t, {Color? fill, required Color icon}) => (
  fill: WidgetStateProperty.resolveWith(
    (s) => _swapped(t, s)
        ? filledFocusColors(t, fill).fill
        : s.contains(WidgetState.disabled)
        ? fill?.withValues(alpha: 0.5)
        : fill,
  ),
  icon: WidgetStateProperty.resolveWith(
    (s) => _swapped(t, s)
        ? filledFocusColors(t, fill).ink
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
        ? filledFocusColors(t, fill).fill
        : fill,
  ),
  foregroundColor: WidgetStateProperty.resolveWith(
    (s) => s.contains(WidgetState.disabled)
        ? t.bg
        : _swapped(t, s)
        ? filledFocusColors(t, fill).ink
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
            radius: t.look.boxes.drawsLines ? null : _pill,
            shadow:
                s.contains(WidgetState.pressed) ||
                    s.contains(WidgetState.hovered) ||
                    s.contains(WidgetState.disabled)
                ? 0
                : buttonShadow,
          )
        : _plainShape(t),
  ),
  textStyle: WidgetStatePropertyAll(packStyle(t, TextPlace.button)),
  minimumSize: const WidgetStatePropertyAll(Size(64, 44)),
  padding: const WidgetStatePropertyAll(
    EdgeInsets.symmetric(horizontal: 14, vertical: 10),
  ),
  animationDuration: hoverDuration,
  foregroundBuilder: t.look.icons != IconLook.pop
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
  final look = t.look;
  final boxes = look.boxes;
  final lines = boxes.drawsLines;
  // Without lines nothing is ruled.
  final line = lines ? t.border : Colors.transparent;
  final seeThrough = look.seeThrough;
  final badge = packStyle(t, TextPlace.badge);
  final tileTitle = packStyle(t, TextPlace.tileTitle);
  final tileSubtitle = packStyle(t, TextPlace.tileSubtitle);
  final inputLabel = packStyle(t, TextPlace.inputLabel);
  final navLabel = packStyle(t, TextPlace.navLabel);
  return ThemeData(
    useMaterial3: true,
    brightness: t.brightness,
    colorScheme: scheme,
    extensions: [t],
    // See-through pages show what moves behind them (BackdropPageTransitions).
    scaffoldBackgroundColor: seeThrough ? Colors.transparent : t.bg,
    canvasColor: boxes == BoxLook.round ? t.card : t.bg,
    fontFamily: look.body.family,
    pageTransitionsTheme: seeThrough ? BackdropPageTransitions.theme : null,
    badgeTheme: badge == null
        ? null
        : BadgeThemeData(
            backgroundColor: t.button,
            textColor: t.onButton,
            largeSize: lines ? null : 22,
            padding: lines ? null : const EdgeInsets.symmetric(horizontal: 7),
            textStyle: badge,
          ),
    navigationRailTheme: lines
        ? null
        : NavigationRailThemeData(
            backgroundColor: t.fills?.row ?? Colors.transparent,
            indicatorColor: t.button,
            selectedIconTheme: IconThemeData(color: t.onButton),
            unselectedIconTheme: IconThemeData(color: t.text),
            selectedLabelTextStyle: packStyle(t, TextPlace.railLabelChosen),
            unselectedLabelTextStyle: packStyle(t, TextPlace.railLabel),
          ),
    bannerTheme: lines
        ? null
        : MaterialBannerThemeData(
            backgroundColor: t.glass,
            dividerColor: Colors.transparent,
            contentTextStyle: text.bodyMedium,
          ),
    chipTheme: lines
        ? ChipThemeData(backgroundColor: t.card, shape: _box(t, seed: 41))
        : null,
    checkboxTheme: lines ? CheckboxThemeData(shape: _box(t, seed: 43)) : null,
    textTheme: text,
    primaryTextTheme: text,
    splashFactory: NoSplash.splashFactory,
    highlightColor: t.focus.withValues(alpha: 0.2),
    focusColor: t.fills?.fieldFocus ?? t.focus.withValues(alpha: 0.35),
    hoverColor: Colors.transparent,
    dividerColor: line,
    dividerTheme: DividerThemeData(
      color: line,
      thickness: t.lineWidth,
      space: 2,
    ),
    iconTheme: IconThemeData(color: t.text),
    appBarTheme: AppBarTheme(
      toolbarHeight: look.barHeight,
      // A bar with a drawn edge, or none at all, has no colour to read light or
      // dark from.
      systemOverlayStyle: lines
          ? _systemBars(t.brightness)
          : !seeThrough
          ? null
          : t.brightness == Brightness.dark
          ? SystemUiOverlayStyle.light
          : SystemUiOverlayStyle.dark,
      backgroundColor: switch (boxes) {
        BoxLook.round => Colors.transparent,
        BoxLook.filled => t.bg,
        BoxLook.sketch || BoxLook.ruled => t.card,
      },
      foregroundColor: t.text,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: false,
      titleTextStyle: text.titleLarge,
      shape: look.barEdge == BarEdgeLook.chain
          ? cabinetBar(t)
          : SketchEdgeBorder(
              color: look.barEdge == BarEdgeLook.none
                  ? Colors.transparent
                  : t.border,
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
        onFill: boxes == BoxLook.round ? t.button : t.text,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      // Borderless text buttons read as sentences ("I already have an
      // account: link this device"), so they have a style of their own.
      style:
          _buttonStyle(
            t,
            fill: Colors.transparent,
            onFill: t.text,
            border: false,
          ).copyWith(
            textStyle: WidgetStatePropertyAll(
              packStyle(t, TextPlace.textButton),
            ),
          ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(_plainShape(t)),
        backgroundColor: iconButtonColors(t, icon: t.text).fill,
        foregroundColor: t.fills == null
            ? WidgetStatePropertyAll(t.text)
            : iconButtonColors(t, icon: t.text).icon,
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    floatingActionButtonTheme: FloatingActionButtonThemeData(
      backgroundColor: t.button,
      foregroundColor: t.fills == null
          ? t.onButton
          : WidgetStateColor.resolveWith(
              (s) => s.contains(WidgetState.focused) ? t.text : t.onButton,
            ),
      focusColor: t.fills?.mention,
      elevation: 0,
      focusElevation: 0,
      hoverElevation: 0,
      highlightElevation: 0,
      shape: _box(
        t,
        shadow: buttonShadow,
        seed: 5,
        radius: lines ? null : _pill,
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: switch (t.fills) {
        final Fills fills => WidgetStateColor.resolveWith(
          (s) => s.contains(WidgetState.focused) ? fills.fieldFocus : t.glass,
        ),
        null => t.glass,
      },
      border: _field(t, t.border),
      enabledBorder: _field(t, t.border),
      focusedBorder: _field(t, t.focus),
      errorBorder: _field(t, t.error),
      focusedErrorBorder: _field(t, t.error),
      disabledBorder: _field(t, t.disabled),
      labelStyle: inputLabel,
      floatingLabelStyle: t.fills == null
          ? null
          : WidgetStateTextStyle.resolveWith(
              (s) => inputLabel!.copyWith(
                color: s.contains(WidgetState.error) ? t.error : t.text,
                fontWeight: s.contains(WidgetState.focused)
                    ? FontWeight.w600
                    : FontWeight.w400,
              ),
            ),
      hintStyle: packStyle(t, TextPlace.inputHint),
      helperStyle: packStyle(t, TextPlace.inputHelper),
      // The core's errors may name a person.
      errorStyle: packStyle(t, TextPlace.inputError),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: t.focus,
      selectionColor: t.focus.withValues(alpha: 0.35),
      selectionHandleColor: t.focus,
    ),
    dialogTheme: DialogThemeData(
      insetPadding: const EdgeInsets.symmetric(horizontal: 20, vertical: 24),
      backgroundColor: boxes == BoxLook.filled ? t.bg : t.card,
      elevation: 0,
      surfaceTintColor: Colors.transparent,
      shape: _box(t, shadow: cardShadow, seed: 7),
      titleTextStyle: text.titleLarge,
      contentTextStyle: text.bodyMedium,
    ),
    bottomSheetTheme: BottomSheetThemeData(
      // Dimmed pages lie behind sheets and dialogs, so filled ones are
      // page-coloured and the fields in them keep a fill of their own.
      backgroundColor: boxes == BoxLook.filled ? t.bg : t.card,
      modalBackgroundColor: boxes == BoxLook.filled ? t.bg : t.card,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      shape: _box(t),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: boxes == BoxLook.round ? 6 : 0,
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
      titleTextStyle: tileTitle == null ? null : _row(tileTitle),
      subtitleTextStyle: tileSubtitle == null ? null : _row(tileSubtitle),
      minVerticalPadding: boxes == BoxLook.filled ? 8 : null,
      shape: lines
          ? const RoundedRectangleBorder()
          : RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(t.radius!),
            ),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: t.card,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      indicatorColor: t.button,
      indicatorShape: _box(t, seed: 17),
      labelTextStyle: WidgetStateProperty.resolveWith(
        // A push button lights its own name; the others fill a box.
        (s) =>
            look.tabs == TabsLook.pushButtons &&
                s.contains(WidgetState.selected)
            ? navLabel?.copyWith(color: t.button)
            : navLabel,
      ),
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
        width: t.lineWidth,
        seed: 13,
        rough: t.rough,
        radius: t.radius,
      ),
      textStyle: text.bodySmall?.copyWith(color: t.text),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(_box(t, radius: lines ? null : _pill)),
        side: WidgetStatePropertyAll(
          BorderSide(color: line, width: t.lineWidth),
        ),
        backgroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.button : t.glass,
        ),
        foregroundColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.onButton : t.text,
        ),
        textStyle: WidgetStatePropertyAll(packStyle(t, TextPlace.segment)),
        splashFactory: NoSplash.splashFactory,
      ),
    ),
    switchTheme: SwitchThemeData(
      // Only a ruled switch has a line; the others' tracks are filled.
      trackOutlineColor: WidgetStatePropertyAll(
        boxes == BoxLook.ruled ? line : Colors.transparent,
      ),
      // Never by colour alone: a tick, and the thumb's place.
      thumbIcon: boxes == BoxLook.sketch || boxes == BoxLook.filled
          ? WidgetStateProperty.resolveWith(
              (s) => s.contains(WidgetState.selected)
                  ? Icon(Icons.check, color: t.button)
                  : null,
            )
          : null,
      thumbColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected)
            ? t.onButton
            : switch (boxes) {
                BoxLook.sketch || BoxLook.filled => t.bg,
                BoxLook.ruled || BoxLook.round => t.heading,
              },
      ),
      trackColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected)
            ? t.button
            : switch (boxes) {
                BoxLook.sketch => t.disabled,
                BoxLook.ruled => t.card,
                BoxLook.filled => t.fills!.off,
                // Glass alone would vanish on the plain page.
                BoxLook.round => t.muted.withValues(alpha: 0.28),
              },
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
