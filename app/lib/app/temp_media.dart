// app-ui: No unencrypted copy is left behind. The camera and the pickers hand the
// app plain files in its temporary folders. Whoever takes one deletes it with
// [deleteTemp] as soon as its bytes are read, and [sweepTempMedia] removes at
// start what a crash or an earlier version left.
import 'dart:io';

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

/// The iPhone camera's own recording, which image_picker copies and leaves.
final _recording = RegExp(r'^(?!image_picker_).*\.mov$', caseSensitive: false);

/// The app's own temporary folders; none on a computer, where that folder is
/// shared. On Android Dart's is `code_cache`, while the plugins write to `cache`
/// beside it.
List<Directory> _folders() {
  if (!Platform.isAndroid && !Platform.isIOS) return const [];
  final temp = Directory.systemTemp;
  return [temp, if (Platform.isAndroid) Directory('${temp.parent.path}/cache')];
}

/// Deletes the plain copy at [path]. Does nothing on the Mac, where a picker
/// hands over the user's own file.
Future<void> deleteTemp(String path) async {
  if (isDesktop) return;
  try {
    await File(path).delete();
  } on FileSystemException {
    // Already gone.
  }
}

/// Deletes the plain media left in the temporary folders. Run it only at start,
/// when none of it is in use.
Future<void> sweepTempMedia({List<Directory>? folders}) => _sweep(
  folders,
  (name) => _media.hasMatch(name) || _recording.hasMatch(name),
);

/// Deletes the iPhone camera's own file once a recording is done with.
Future<void> deleteRecording({List<Directory>? folders}) =>
    _sweep(folders, _recording.hasMatch);

Future<void> _sweep(
  List<Directory>? folders,
  bool Function(String name) matches,
) async {
  for (final folder in folders ?? _folders()) {
    try {
      await for (final entry in folder.list(followLinks: false)) {
        if (matches(entry.uri.pathSegments.lastWhere((s) => s.isNotEmpty))) {
          await _remove(entry);
        }
      }
    } on FileSystemException {
      // No such folder, or it cannot be read now: the next start tries again.
    }
  }
}

Future<void> _remove(FileSystemEntity entry) async {
  try {
    await entry.delete(recursive: true);
  } on FileSystemException {
    // Already gone, or in use: the next start tries again.
  }
}
