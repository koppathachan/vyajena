// app-ui: Theme choice. The themes the Profile tab offers; each is a look and
// its colours together (never chosen separately), in a light and a dark
// palette that the Auto/Light/Dark choice picks between.
import 'package:flutter/material.dart';

import 'tokens.dart';

/// arcade-sounds: Sounds follow the theme. The sounds a theme plays; [name] is
/// what the phone keeps for a notification shown without the app.
enum ThemeSounds {
  /// Silent in the app; notifications use the phone's own sound.
  none,
  arcade(send: 'assets/sounds/send.wav', receive: 'assets/sounds/recv.wav'),
  bouncy(
    send: 'assets/sounds/bouncy_send.wav',
    receive: 'assets/sounds/bouncy_recv.wav',
  );

  const ThemeSounds({this.send, this.receive});

  final String? send;
  final String? receive;
}

/// The phone keeps a theme by its name here. `arcade` was the name of a former
/// theme and must not be used again: who has it kept sees the default.
enum AppTheme {
  /// The default: handwritten titles, every line drawn by hand, bobbing icons;
  /// lavender.
  lavender(
    'A Lavender dream',
    ArcadeTokens.lavenderLight,
    ArcadeTokens.lavenderDark,
    ThemeSounds.arcade,
  ),

  /// An arcade fighting game: pixel titles, ruled lines, bobbing icons, fire
  /// behind the pages; royal blue, orange and gold, always dark.
  arcadeMax(
    'Arcade Max',
    ArcadeTokens.arcadeMax,
    ArcadeTokens.arcadeMax,
    ThemeSounds.arcade,
  ),

  /// No lines, only fills; nothing moves by itself, silent; green.
  calm(
    'If you have ADHD',
    ArcadeTokens.calmLight,
    ArcadeTokens.calmDark,
    ThemeSounds.none,
  ),

  /// No lines, round see-through shapes, drifting balls, all capitals; pink.
  bouncy(
    'Bouncy Balls',
    ArcadeTokens.bouncyLight,
    ArcadeTokens.bouncyDark,
    ThemeSounds.bouncy,
  );

  const AppTheme(this.label, this.light, this.dark, this.sounds);

  /// The default, also in place of a kept theme this version does not know.
  static const AppTheme standard = lavender;

  /// The theme kept as [name].
  static AppTheme kept(String? name) => values.asNameMap()[name] ?? standard;

  final String label;
  final ArcadeTokens light;
  final ArcadeTokens dark;
  final ThemeSounds sounds;

  /// Whether this theme is dark whatever the Auto, Light or Dark choice is.
  bool get alwaysDark => identical(light, dark);

  ArcadeTokens tokens(Brightness brightness) =>
      brightness == Brightness.dark ? dark : light;
}
