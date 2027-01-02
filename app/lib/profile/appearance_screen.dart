// app-ui: Appearance choice, Theme choice. The screen behind the Profile tab's
// "Appearance" row: Auto, Light or Dark, and the theme.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/app_theme.dart';
import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/tokens.dart';
import '../app/page_bar.dart';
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
      appBar: pageBar(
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
                  builder: (context, chosen, _) => _Choices<AppTheme>(
                    key: const Key('app-theme'),
                    values: AppTheme.values,
                    chosen: chosen,
                    name: (t) => t.name,
                    label: (t) => t.label,
                    detail: (t) => t.description,
                    picture: (t) =>
                        _ThemeSwatch(t.tokens(Theme.of(context).brightness)),
                    onChosen: (t) => unawaited(controller.chooseTheme(t)),
                  ),
                ),
                const SizedBox(height: 24),
                Text('Light or dark', style: heading),
                const SizedBox(height: 8),
                ValueListenableBuilder<AppTheme>(
                  valueListenable: controller.theme,
                  builder: (context, theme, _) => Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (theme.oneBrightness)
                        Text(
                          '${theme.label} is always '
                          '${theme.alwaysDark ? 'dark' : 'light'}.',
                          key: const Key('always-dark'),
                        )
                      else
                        ValueListenableBuilder<ThemeMode>(
                          valueListenable: controller,
                          builder: (context, mode, _) => _Choices<ThemeMode>(
                            key: const Key('theme-mode'),
                            values: ThemeMode.values,
                            chosen: mode,
                            name: (m) => m.name,
                            label: themeModeLabel,
                            picture: (m) => Icon(switch (m) {
                              ThemeMode.system =>
                                Icons.brightness_auto_outlined,
                              ThemeMode.light => Icons.light_mode_outlined,
                              ThemeMode.dark => Icons.dark_mode_outlined,
                            }),
                            onChosen: (m) => unawaited(controller.choose(m)),
                          ),
                        ),
                      if (_hasMovingBackground(theme.dark.look)) ...[
                        const SizedBox(height: 24),
                        ValueListenableBuilder<bool>(
                          valueListenable: controller.movingBackground,
                          builder: (context, on, _) => SwitchListTile(
                            key: const Key('moving-background'),
                            contentPadding: EdgeInsets.zero,
                            title: const Text('Moving fire and chain'),
                            value: on,
                            onChanged: (on) =>
                                unawaited(controller.moveBackground(on)),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ),
    );
  }
}

bool _hasMovingBackground(Look look) =>
    look.backdrop == BackdropLook.fire || look.barEdge == BarEdgeLook.chain;

/// One choice of [values], a row each, the [chosen] one ticked.
class _Choices<T> extends StatelessWidget {
  const _Choices({
    super.key,
    required this.values,
    required this.chosen,
    required this.name,
    required this.label,
    required this.picture,
    required this.onChosen,
    this.detail,
  });

  final List<T> values;
  final T chosen;

  /// What the row of a value is found by.
  final String Function(T) name;
  final String Function(T) label;
  final String Function(T)? detail;
  final Widget Function(T) picture;
  final ValueChanged<T> onChosen;

  @override
  Widget build(BuildContext context) => Column(
    children: [
      for (final (i, value) in values.indexed)
        BallRow(
          index: i,
          child: Semantics(
            inMutuallyExclusiveGroup: true,
            checked: value == chosen,
            child: ListTile(
              key: Key('${(key! as ValueKey<String>).value}-${name(value)}'),
              leading: BallPop(of: value == chosen, child: picture(value)),
              title: Text(label(value)),
              subtitle: switch (detail) {
                final of? => Text(of(value)),
                null => null,
              },
              trailing: value == chosen
                  ? Icon(
                      Icons.check,
                      color: Theme.of(context).colorScheme.primary,
                    )
                  : null,
              onTap: () => onChosen(value),
            ),
          ),
        ),
    ],
  );
}

/// A theme's page, bubble and accent colours, in its own box shape.
class _ThemeSwatch extends StatelessWidget {
  const _ThemeSwatch(this.tokens);

  final ArcadeTokens tokens;

  @override
  Widget build(BuildContext context) => Container(
    width: 44,
    height: 44,
    padding: const EdgeInsets.all(9),
    decoration: sketchBox(
      fill: tokens.bg,
      border: tokens.border,
      width: tokens.lineWidth,
      rough: tokens.rough,
      radius: tokens.look.boxes.drawsLines ? null : 22,
      seed: 31,
    ),
    child: DecoratedBox(
      decoration: tokens.look.boxes == BoxLook.round
          ? ballDecoration(ballColors.first)
          : sketchBox(
              fill: tokens.button,
              border: tokens.border,
              rough: tokens.rough,
              radius: tokens.radius,
              seed: 32,
            ),
    ),
  );
}
