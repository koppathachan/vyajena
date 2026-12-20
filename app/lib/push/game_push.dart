// game-push: Android opens a game push without catching up. The referee's push
// is sealed to this device; Rust opens it with this device's game push key
// (`open_game_push`, the `push-open` crate) and Dart only passes on the words
// and the group id. No core opens, nothing catches up, nothing connects (game-push:
// A game push never makes the device fetch). iOS opens it in the Notification
// Service Extension instead.
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../src/rust/api/core.dart' as rust;
import '../src/rust/frb_generated.dart';

/// What a game push shows when it does not open on this device.
const kGameUpdateText = 'Game update';

/// Opens a game push to what the phone shows: `text`, and `groupId` (hex) when
/// it opened, for the tap.
typedef GamePushOpener =
    Future<Map<String, Object?>> Function(String kid, String sealed);

/// Opens the push's base64url key id [kid] and sealed body [sealed] in Rust.
Future<Map<String, Object?>> openGamePushForPhone(
  String kid,
  String sealed,
) async {
  try {
    final view = await rust.openGamePush(kid: kid, ciphertext: sealed);
    if (view == null) return {'text': kGameUpdateText};
    return {'text': view.text, 'groupId': groupIdHex(view.groupId)};
  } on Object {
    return {'text': kGameUpdateText};
  }
}

/// A wire group id as the lowercase hex a notification carries.
String groupIdHex(List<int> groupId) =>
    groupId.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

/// The bytes of a [groupIdHex] string, or null if it is not hex.
Uint8List? groupIdBytes(String hex) {
  if (hex.isEmpty || hex.length.isOdd) return null;
  final bytes = Uint8List(hex.length ~/ 2);
  for (var i = 0; i < bytes.length; i++) {
    final byte = int.tryParse(hex.substring(i * 2, i * 2 + 2), radix: 16);
    if (byte == null) return null;
    bytes[i] = byte;
  }
  return bytes;
}

/// Run by `main.dart`'s `gamePush`, the headless entry point the phone starts
/// for a game push while the app is not running.
Future<void> gamePushEntry() async {
  WidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('vyajena/push');
  var shown = <String, Object?>{'text': kGameUpdateText};
  try {
    await RustLib.init();
    final args = await channel.invokeMapMethod<String, String>('gamePushArgs');
    if (args != null) {
      shown = await openGamePushForPhone(args['k'] ?? '', args['g'] ?? '');
    }
  } on Object {
    // The phone shows "Game update".
  } finally {
    await channel.invokeMethod<void>('gamePushDone', shown);
  }
}
