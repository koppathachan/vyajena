// The bundled theme packs, for tests: read from the app's own files.
import 'dart:io';

import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/theme_pack.dart';

/// Offers the packs the app ships, without an asset bundle or a wait.
void offerBundledThemes() => AppTheme.offer(
  File(packListFile).readAsStringSync(),
  (id) => File(packFile(id)).readAsStringSync(),
);

/// The four bundled themes.
abstract final class Themes {
  static AppTheme get lavender => AppTheme.kept('lavender');
  static AppTheme get arcadeMax => AppTheme.kept('arcadeMax');
  static AppTheme get calm => AppTheme.kept('calm');
  static AppTheme get bouncy => AppTheme.kept('bouncy');
}
