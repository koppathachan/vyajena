// The app's entry point: load the Rust bridge, open the core, show the app
// (with the phone's network changes from connectivity_plus and its push
// service).
import 'dart:async';

import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter/material.dart';

import 'app/app.dart';
import 'app/arcade/app_theme.dart';
import 'app/theme_mode.dart';
import 'app/background_task.dart';
import 'app/temp_media.dart';
import 'core/rust_core_service.dart';
import 'push/game_push.dart' as game_push;
import 'push/push_platform.dart';
import 'push/wake_entry.dart' as wake;
import 'src/rust/frb_generated.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  unawaited(sweepTempMedia());
  await RustLib.init();
  final core = RustCoreService();
  final network = Connectivity().onConnectivityChanged.map(
    (results) => results.any((r) => r != ConnectivityResult.none),
  );
  await AppTheme.load();
  final keptLook = await const DeviceThemeModeStore().kept();
  runApp(
    VyajenaApp(
      core: core,
      keptLook: keptLook,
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

/// The headless engine's entry point for the referee's game push on Android
/// while the app is not running (`WakeRunner.onGamePush`; game-push: Android
/// opens a game push without catching up). In the main library for the same
/// AOT reason as [notificationWake].
@pragma('vm:entry-point')
Future<void> gamePush() => game_push.gamePushEntry();
