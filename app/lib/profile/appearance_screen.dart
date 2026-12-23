// app-ui: Appearance choice, Theme choice. The screen behind the Profile tab's
// "Appearance" row: Auto, Light or Dark, and the theme.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/app_theme.dart';
import '../app/theme_mode.dart';

/// What the app calls [mode].
String themeModeLabel(ThemeMode mode) => switch (mode) {
  ThemeMode.system => 'Auto',
  ThemeMode.light => 'Light',
  ThemeMode.dark => 'Dark',
};

/// Picks the theme and Auto, Light or Dark; each applies at once.
class AppearanceScreen extends StatelessWidget {
  const AppearanceScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = ThemeModeScope.maybeOf(context);
    final heading = Theme.of(context).textTheme.titleSmall;
    return Scaffold(
      appBar: AppBar(
        key: const Key('appearance-screen'),
        title: const Text('Appearance'),
      ),
      body: controller == null
          ? null
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                Text('Theme', style: heading),
                const SizedBox(height: 8),
                ValueListenableBuilder<AppTheme>(
                  valueListenable: controller.theme,
                  builder: (context, chosen, _) => SegmentedButton<AppTheme>(
                    key: const Key('app-theme'),
                    showSelectedIcon: false,
                    segments: [
                      for (final t in AppTheme.values)
                        ButtonSegment(
                          value: t,
                          label: Text(t.label, key: Key('app-theme-${t.name}')),
                        ),
                    ],
                    selected: {chosen},
                    onSelectionChanged: (picked) =>
                        unawaited(controller.chooseTheme(picked.first)),
                  ),
                ),
                const SizedBox(height: 24),
                Text('Light or dark', style: heading),
                const SizedBox(height: 8),
                ValueListenableBuilder<ThemeMode>(
                  valueListenable: controller,
                  builder: (context, mode, _) => SegmentedButton<ThemeMode>(
                    key: const Key('theme-mode'),
                    showSelectedIcon: false,
                    segments: [
                      for (final m in ThemeMode.values)
                        ButtonSegment(value: m, label: Text(themeModeLabel(m))),
                    ],
                    selected: {mode},
                    onSelectionChanged: (chosen) =>
                        unawaited(controller.choose(chosen.first)),
                  ),
                ),
              ],
            ),
    );
  }
}
