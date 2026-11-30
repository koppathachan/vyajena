// The app's entry point: load the Rust bridge, open the core, show the app
// (with the phone's network changes from connectivity_plus and its push
// service).
import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter/material.dart';

import 'app/app.dart';
import 'app/background_task.dart';
import 'core/rust_core_service.dart';
import 'push/push_platform.dart';
import 'push/wake_entry.dart' as wake;
import 'src/rust/frb_generated.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  final core = RustCoreService();
  final network = Connectivity().onConnectivityChanged.map(
    (results) => results.any((r) => r != ConnectivityResult.none),
  );
  runApp(
    VyajenaApp(
      core: core,
      networkChanges: network,
      push: MethodChannelPush(),
      background: MethodChannelBackgroundTask(),
    ),
  );
  await core.open();
}

/// The headless engine's entry point for an Android data wake while the app is
/// not running (`WakeRunner`). It lives in the main library because a release
/// (AOT) build only keeps entry points of libraries the app imports; one in an
/// unimported file is missing and the wake fails silently (change
/// `android-wake-fallback`).
@pragma('vm:entry-point')
Future<void> notificationWake() => wake.notificationWake();
