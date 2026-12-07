// app-ui: Update link is a client constant. The store URL the update nudge
// opens is a compile-time constant in the app — the App Store on iOS, the Play
// Store on Android — and is NEVER taken from `ServerInfo` or any other server
// field. A compromised or hostile server advertises version numbers only, so it
// cannot redirect users to a phishing "download our update" page (change
// `update-nudge`, design D4; the client enforces this).
import 'package:flutter/foundation.dart';
import 'package:url_launcher/url_launcher.dart';

/// The Android application id (`app/android/app/build.gradle.kts`). The Play
/// Store listing URL is derived from it, so it needs no separate id.
const _androidApplicationId = 'com.purplechaamba.vyajena';

/// The Play Store listing for this app, built from the application id.
const _playStoreUrl =
    'https://play.google.com/store/apps/details?id=$_androidApplicationId';

/// The App Store listing for this app.
///
// TODO(update-nudge, owner): set the real numeric App Store ID. An App Store
// product URL needs the app's numeric id (`https://apps.apple.com/app/id<ID>`),
// which is assigned by App Store Connect and is NOT derivable from the bundle id
// (`com.purplechaamba.vyajena`); it is not yet in the repo. Until the owner
// supplies it this falls back to an App Store search for the app, which still
// lands the user on the store rather than guessing a wrong product id.
const _appStoreId = String.fromEnvironment('APP_STORE_ID');
const _appStoreSearchUrl =
    'https://apps.apple.com/search?term=vyajena';

/// The store URL to open from the update nudge on the current platform.
///
/// iOS/macOS -> App Store, everything else (Android) -> Play Store. The value
/// is a constant chosen by platform; no part of it comes from the server.
String storeUrl({TargetPlatform? platform}) {
  final target = platform ?? defaultTargetPlatform;
  switch (target) {
    case TargetPlatform.iOS:
    case TargetPlatform.macOS:
      return _appStoreId.isEmpty
          ? _appStoreSearchUrl
          : 'https://apps.apple.com/app/id$_appStoreId';
    default:
      return _playStoreUrl;
  }
}

/// Hands [url] to the OS so the store page opens (app-ui: Update nudge). Like
/// the link sheet, this opens no connection in Dart — it asks the platform to
/// open an external app. The only `url_launcher` user besides the link sheet,
/// so the store link stays a single, auditable client constant.
Future<bool> launchStoreUrl(String url) async {
  final uri = Uri.tryParse(url);
  if (uri == null) return false;
  try {
    return await launchUrl(uri, mode: LaunchMode.externalApplication);
  } on Object {
    return false;
  }
}
