// app-ui: Appearance choice and Theme choice. The Auto/Light/Dark choice and the
// theme: where they are kept and how the screens reach them. Auto and A Lavender
// dream are the defaults.
import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'arcade/app_theme.dart';

/// arcade-sounds: the notification sound to play now, read from the
/// phone's store. The headless Android wake, which has no live controller,
/// reaches the theme only this way, so `shared_preferences` stays confined to
/// this file (see the view-only allowlist in test/app/goes_through_core_test.dart).
Future<ThemeSounds> notificationSounds([
  ThemeModeStore store = const DeviceThemeModeStore(),
]) async {
  try {
    await AppTheme.load();
    return (await store.loadTheme()).sounds;
  } catch (_) {
    return ThemeSounds.none;
  }
}

/// The Auto/Light/Dark and theme choices, and whether the background moves.
typedef KeptLook = ({ThemeMode mode, AppTheme theme, bool movingBackground});

/// Keeps the appearance and theme choices between runs.
abstract class ThemeModeStore {
  const ThemeModeStore();

  Future<ThemeMode> load();

  Future<void> save(ThemeMode mode);

  Future<AppTheme> loadTheme();

  Future<void> saveTheme(AppTheme theme);

  Future<bool> loadMovingBackground();

  Future<void> saveMovingBackground(bool on);

  /// The choices, read before the first frame so the app never starts in a
  /// theme the user did not pick.
  Future<KeptLook> kept() async => (
    mode: await load(),
    theme: await loadTheme(),
    movingBackground: await loadMovingBackground(),
  );
}

/// The phone's own small key-value store (the choice only, never content).
class DeviceThemeModeStore extends ThemeModeStore {
  const DeviceThemeModeStore();

  static const _key = 'theme-mode';
  static const _themeKey = 'app-theme';
  static const _movingKey = 'moving-background';

  @override
  Future<bool> loadMovingBackground() async {
    try {
      return (await SharedPreferences.getInstance()).getBool(_movingKey) ??
          true;
    } catch (_) {
      return true;
    }
  }

  @override
  Future<void> saveMovingBackground(bool on) async {
    try {
      await (await SharedPreferences.getInstance()).setBool(_movingKey, on);
    } catch (_) {
      // Not kept this time; the choice still applies until the app closes.
    }
  }

  @override
  Future<AppTheme> loadTheme() async {
    try {
      final saved = (await SharedPreferences.getInstance()).getString(
        _themeKey,
      );
      return AppTheme.kept(saved);
    } catch (_) {
      return AppTheme.standard;
    }
  }

  @override
  Future<void> saveTheme(AppTheme theme) async {
    try {
      await (await SharedPreferences.getInstance()).setString(
        _themeKey,
        theme.name,
      );
    } catch (_) {
      // Not kept this time; the choice still applies until the app closes.
    }
  }

  @override
  Future<ThemeMode> load() async {
    try {
      final saved = (await SharedPreferences.getInstance()).getString(_key);
      return ThemeMode.values.asNameMap()[saved] ?? ThemeMode.system;
    } catch (_) {
      return ThemeMode.system;
    }
  }

  @override
  Future<void> save(ThemeMode mode) async {
    try {
      await (await SharedPreferences.getInstance()).setString(_key, mode.name);
    } catch (_) {
      // Not kept this time; the choice still applies until the app closes.
    }
  }
}

/// Holds the choice in memory only (widget tests).
class MemoryThemeModeStore extends ThemeModeStore {
  MemoryThemeModeStore([
    this.mode = ThemeMode.system,
    AppTheme? theme,
  ]) : theme = theme ?? AppTheme.standard;

  ThemeMode mode;
  AppTheme theme;
  bool movingBackground = true;

  @override
  Future<bool> loadMovingBackground() async => movingBackground;

  @override
  Future<void> saveMovingBackground(bool on) async => movingBackground = on;

  @override
  Future<AppTheme> loadTheme() async => theme;

  @override
  Future<void> saveTheme(AppTheme theme) async => this.theme = theme;

  @override
  Future<ThemeMode> load() async => mode;

  @override
  Future<void> save(ThemeMode mode) async => this.mode = mode;
}

/// The live theme choice, shared with the screens through [ThemeModeScope].
class ThemeModeController extends ValueNotifier<ThemeMode> {
  ThemeModeController(this._store, [KeptLook? kept])
    : theme = ValueNotifier(kept?.theme ?? AppTheme.standard),
      movingBackground = ValueNotifier(kept?.movingBackground ?? true),
      super(kept?.mode ?? ThemeMode.system);

  final ThemeModeStore _store;

  /// The chosen theme (app-ui: Theme choice).
  final ValueNotifier<AppTheme> theme;

  /// Whether the fire and the chain move (app-ui: Arcade fire).
  final ValueNotifier<bool> movingBackground;

  /// arcade-sounds: the sounds that play right now (the theme's).
  ThemeSounds get sounds => theme.value.sounds;

  Future<void> restore() async {
    value = await _store.load();
    theme.value = await _store.loadTheme();
    movingBackground.value = await _store.loadMovingBackground();
  }

  Future<void> moveBackground(bool on) async {
    movingBackground.value = on;
    await _store.saveMovingBackground(on);
  }

  Future<void> choose(ThemeMode mode) async {
    value = mode;
    await _store.save(mode);
  }

  Future<void> chooseTheme(AppTheme chosen) async {
    theme.value = chosen;
    await _store.saveTheme(chosen);
  }

  @override
  void dispose() {
    theme.dispose();
    movingBackground.dispose();
    super.dispose();
  }
}

class ThemeModeScope extends InheritedWidget {
  const ThemeModeScope({
    super.key,
    required this.controller,
    required super.child,
  });

  final ThemeModeController controller;

  /// The controller, or null outside the app (a screen built alone in a test).
  static ThemeModeController? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<ThemeModeScope>()?.controller;

  @override
  bool updateShouldNotify(ThemeModeScope old) => controller != old.controller;
}
