// video-sticker: Frames are read on the device (change `sticker-text-sound`): the
// private copy of a clip and its sound are gone when the user is done.
import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/video_plugins.dart';

void main() {
  // spec: video-sticker/frames-are-read-on-the-device
  test(
    'the clip and its sound are deleted, also while it is written',
    () async {
      final folder = Directory.systemTemp.createTempSync('sticker-clip');
      addTearDown(() => folder.deleteSync(recursive: true));
      final clip = File('${folder.path}/clip.mp4')..writeAsBytesSync([1]);
      const clips = DeviceStickerClips();
      final sound = await clips.soundFile(clip.path, Uint8List(8));
      expect(File(sound).existsSync(), isTrue);

      unawaited(clips.soundFile(clip.path, Uint8List(4 << 20)));
      await clips.discard(clip.path);
      expect(folder.listSync(), isEmpty);
      await clips.discard(clip.path);
    },
  );
}
