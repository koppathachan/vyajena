// app-ui: Theme choice. The themes the Profile tab offers, each read from its
// pack (theme-packs): a look and its colours together (never chosen
// separately), in a light and a dark palette that the Auto/Light/Dark choice
// picks between.
import 'package:flutter/services.dart';

import 'theme_pack.dart';
import 'tokens.dart';

/// arcade-sounds: Sounds follow the theme. The sounds a theme plays; [name] is
/// what the phone keeps for a notification shown without the app, and what a
/// pack calls them.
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

/// The phone keeps a theme by its [name]. `arcade` was the name of a former
/// theme and must not be used again: who has it kept sees the default.
class AppTheme {
  const AppTheme({
    required this.name,
    required this.label,
    required this.description,
    required this.sounds,
    required this.light,
    required this.dark,
  });

  /// The pack's id.
  final String name;
  final String label;
  final String description;
  final ThemeSounds sounds;
  final ArcadeTokens light;
  final ArcadeTokens dark;

  /// The pack that is always on, and the default.
  static const String standardName = 'lavender';

  static List<AppTheme>? _offered;

  /// The themes offered, in order.
  static List<AppTheme> get values =>
      _offered ?? (throw StateError('The theme packs are not read yet.'));

  /// The default, also in place of a kept theme that is not offered.
  static AppTheme get standard => kept(standardName);

  /// The theme kept as [name].
  static AppTheme kept(String? name) {
    AppTheme? standard;
    for (final theme in values) {
      if (theme.name == name) return theme;
      if (theme.name == standardName) standard = theme;
    }
    return standard!;
  }

  /// Reads the app's packs, once in each run.
  static Future<void> load([AssetBundle? bundle]) async {
    if (_offered != null) return;
    final from = bundle ?? rootBundle;
    final list = await from.loadString(packListFile);
    final packs = {
      for (final id in packsOn(list)) id: await from.loadString(packFile(id)),
    };
    offer(list, (id) => packs[id]!);
  }

  /// Offers the packs of [list] that are on and pass their checks; [read] gives
  /// the text of one pack's file.
  static void offer(String list, String Function(String id) read) {
    final offered = <AppTheme>[];
    for (final id in packsOn(list)) {
      try {
        offered.add(readPack(id, read(id)));
      } on PackError {
        if (id == standardName) rethrow;
      }
    }
    _offered = List.unmodifiable(offered);
  }

  /// Whether it has one palette, whatever the Auto, Light or Dark choice is.
  bool get oneBrightness => identical(light, dark);

  /// Whether it is dark whatever that choice is.
  bool get alwaysDark => oneBrightness && dark.brightness == Brightness.dark;

  ArcadeTokens tokens(Brightness brightness) =>
      brightness == Brightness.dark ? dark : light;
}
