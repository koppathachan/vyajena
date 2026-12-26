// app-ui: No unencrypted copy is left behind. The camera and the pickers hand the
// app plain files in its temporary folders. Whoever takes one deletes it with
// [deleteTemp] as soon as its bytes are read, and [sweepTempMedia] removes at
// start what a crash or an earlier version left.
import 'dart:io';

import 'package:flutter/foundation.dart' show visibleForTesting;

import 'platform.dart';

/// The names under which the pickers, the video plugin and the recorder keep
/// plain media in the temporary folders.
final _media = RegExp(
  // image_picker on iOS, and on Android a scaled picture.
  r'^image_picker_|^scaled_'
  // image_picker on Android: a camera file, and the folder of a picked one.
  r'|^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}(-?\d+\.(jpg|mp4))?$'
  // The normalized clip and a voice recording.
  r'|^vyajena-video-.*\.mp4$|^voice-\d+\.wav$',
);

/// What the camera itself writes. On the iPhone its own recording, which
/// image_picker copies and leaves; on Android the file the camera app fills,
/// which image_picker leaves when the user backs out.
final _camera = RegExp(
  r'^(?!image_picker_).*\.mov$'
  r'|^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}-?\d+\.(jpg|mp4)$',
  caseSensitive: false,
);

/// How image_picker names a picture it scaled on Android. The full-size one has
/// the rest of the name, in a folder of its own.
const _scaled = 'scaled_';
final _pickedFolder = RegExp(r'^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$');

/// Stands in for the app's temporary folders in a test.
@visibleForTesting
List<Directory>? tempFoldersInTest;

/// The app's own temporary folders; none on a computer, where that folder is
/// shared. On Android Dart's is `code_cache`, while the plugins write to `cache`
/// beside it.
List<Directory> _folders() {
  if (tempFoldersInTest case final folders?) return folders;
  if (!Platform.isAndroid && !Platform.isIOS) return const [];
  final temp = Directory.systemTemp;
  return [temp, if (Platform.isAndroid) Directory('${temp.parent.path}/cache')];
}

/// Deletes the plain copy at [path], and with a picture that image_picker scaled
/// on Android the full-size one it keeps. Does nothing on the Mac, where a picker
/// hands over the user's own file.
Future<void> deleteTemp(String path) async {
  if (isDesktop) return;
  await _remove(File(path));
  final name = path.split('/').last;
  if (!name.startsWith(_scaled)) return;
  final original = name.substring(_scaled.length);
  for (final folder in _folders()) {
    try {
      await for (final entry in folder.list(followLinks: false)) {
        if (entry is Directory &&
            _pickedFolder.hasMatch(_name(entry)) &&
            await File('${entry.path}/$original').exists()) {
          await _remove(entry);
        }
      }
    } on FileSystemException {
      // The next start tries again.
    }
  }
}

/// Deletes the plain media left in the temporary folders. Run it only at start,
/// when none of it is in use.
Future<void> sweepTempMedia() =>
    _sweep((name) => _media.hasMatch(name) || _camera.hasMatch(name));

/// Deletes what the camera itself left. Run it when the camera has closed and
/// its photo or clip is read, or the user backed out.
Future<void> deleteCameraFiles() => _sweep(_camera.hasMatch);

Future<void> _sweep(bool Function(String name) matches) async {
  for (final folder in _folders()) {
    try {
      await for (final entry in folder.list(followLinks: false)) {
        if (matches(_name(entry))) {
          await _remove(entry);
        }
      }
    } on FileSystemException {
      // No such folder, or it cannot be read now: the next start tries again.
    }
  }
}

String _name(FileSystemEntity entry) =>
    entry.uri.pathSegments.lastWhere((s) => s.isNotEmpty);

Future<void> _remove(FileSystemEntity entry) async {
  try {
    await entry.delete(recursive: true);
  } on FileSystemException {
    // Already gone, or in use: the next start tries again.
  }
}
