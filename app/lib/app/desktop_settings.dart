// desktop-macos-shell (Menu-bar presence and launch-at-login): the macOS
// launch-at-login setting, over the `vyajena/desktop` platform channel handled
// natively by MainFlutterWindow (SMAppService). The app persists nothing here —
// macOS owns the login-item state; this is only the thin Dart surface the
// settings toggle calls, mirroring platform.dart's share channel.
import 'package:flutter/services.dart';

/// The macOS desktop settings the app can read and set through the native side.
class DesktopSettings {
  const DesktopSettings();

  static const _channel = MethodChannel('vyajena/desktop');

  /// Whether this macOS version can register a login item at all (SMAppService,
  /// macOS 13+). Returns false where the native handler is absent (widget tests)
  /// or the OS is too old, so the UI can show the toggle disabled.
  Future<bool> launchAtLoginSupported() => _boolCall('launchAtLoginSupported');

  /// Whether the app is currently registered to launch at login.
  Future<bool> launchAtLogin() => _boolCall('launchAtLogin');

  /// Turns the login item on or off and returns the resulting state. On failure
  /// it falls back to reading the live state rather than assuming.
  Future<bool> setLaunchAtLogin(bool enabled) async {
    try {
      final ok =
          await _channel.invokeMethod<bool>('setLaunchAtLogin', {
            'enabled': enabled,
          }) ??
          false;
      return ok ? enabled : await launchAtLogin();
    } on PlatformException {
      return launchAtLogin();
    } on MissingPluginException {
      return false;
    }
  }

  Future<bool> _boolCall(String method) async {
    try {
      return await _channel.invokeMethod<bool>(method) ?? false;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }
}
