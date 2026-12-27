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

enum AppTheme {
  /// Pixel headings, hand-drawn crooked boxes, bobbing icons; yellow and
  /// purple on navy and cream.
  arcade('Arcade', ArcadeTokens.light, ArcadeTokens.dark, ThemeSounds.arcade),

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

  final String label;
  final ArcadeTokens light;
  final ArcadeTokens dark;
  final ThemeSounds sounds;

  ArcadeTokens tokens(Brightness brightness) =>
      brightness == Brightness.dark ? dark : light;
}
