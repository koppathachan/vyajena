import 'dart:async';

import 'support/themes.dart';

/// Runs before each test file, as `main()` reads the packs before the app.
Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  offerBundledThemes();
  await testMain();
}
