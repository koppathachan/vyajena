// app-ui: No unencrypted copy is left behind (change `media-privacy-fixes`). The
// real pickers and video plugin over a fake platform that writes real files.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/temp_media.dart';
import 'package:vyajena/chat/picture_picker.dart';
import 'package:vyajena/chat/video_plugins.dart';

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
  const picker = MethodChannel('plugins.flutter.io/image_picker');
  const video = MethodChannel('chat.vyajena/video');
  late Directory folder;

  String file(String name) =>
      (File('${folder.path}/$name')..writeAsBytesSync([1, 2, 3])).path;
  List<String> left() =>
      [for (final entry in folder.listSync()) entry.path.split('/').last]
        ..sort();

  setUp(() {
    folder = Directory.systemTemp.createTempSync('temp-media');
    tempFoldersInTest = [folder, Directory('${folder.path}/missing')];
  });
  tearDown(() {
    tempFoldersInTest = null;
    folder.deleteSync(recursive: true);
    messenger
      ..setMockMethodCallHandler(picker, null)
      ..setMockMethodCallHandler(video, null);
  });

  /// The platform's picker answers with [taken].
  void picks(Object taken) =>
      messenger.setMockMethodCallHandler(picker, (_) async => taken);

  /// The camera writes [name], and the user backs out of it.
  void backsOutOf(String name) =>
      messenger.setMockMethodCallHandler(picker, (_) async {
        file(name);
        return null;
      });

  /// The native plugin makes a clip, or fails.
  void normalizes({bool fails = false}) =>
      messenger.setMockMethodCallHandler(video, (_) async {
        if (fails) throw PlatformException(code: 'normalize');
        return {
          'path': file('normalized.mp4'),
          'durationMs': 1000,
          'width': 640,
          'height': 360,
        };
      });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('a photo from the camera is gone once its bytes are read', () async {
    picks(file('photo.jpg'));
    expect(await const GalleryPicker().capture(), [1, 2, 3]);
    expect(left(), isEmpty);

    picks([file('a.jpg'), file('b.jpg')]);
    expect(await const GalleryPicker().pickMultiple(), hasLength(2));
    expect(left(), isEmpty);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('the full-size photo behind a scaled one is gone too', () async {
    const uuid = '0c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f';
    const other = '1c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f';
    for (final folderName in [uuid, other]) {
      Directory('${folder.path}/$folderName').createSync();
    }
    file('$uuid/holiday.jpg');
    file('$other/clip.mp4');
    file('scaled_holiday.jpg');
    final scaled = '${folder.path}/scaled_holiday.jpg';
    // Android gives two photos of the same name one path.
    picks([scaled, scaled]);
    expect(await const GalleryPicker().pickMultiple(), hasLength(2));
    expect(left(), [other]);
    expect(File('${folder.path}/$other/clip.mp4').existsSync(), isTrue);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('photos for several stickers can be read again until discarded', () async {
    picks([file('a.jpg'), file('b.jpg')]);
    final photos = await const GalleryPicker().pickPhotos(limit: 5);
    expect(await photos.readers.first(), [1, 2, 3]);
    expect(await photos.readers.first(), [1, 2, 3]);
    expect(left(), ['a.jpg', 'b.jpg']);
    await photos.discard();
    expect(left(), isEmpty);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('a photo that cannot be read is gone too', () async {
    final photo = file('photo.jpg');
    Process.runSync('chmod', ['000', photo]);
    picks(photo);
    await expectLater(
      const GalleryPicker().capture(),
      throwsA(isA<FileSystemException>()),
    );
    expect(left(), isEmpty);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('a recorded clip is gone once it is ready to send', () async {
    normalizes();
    picks(file('clip.mov'));
    String? taken;
    final clip = await const DeviceVideoSource().record(
      onTaken: (path) async {
        expect(File(path).existsSync(), isTrue);
        taken = path;
      },
    );
    expect(clip!.mp4, [1, 2, 3]);
    expect(taken, isNotNull);
    expect(left(), isEmpty);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('a recorded clip that fails is gone too', () async {
    normalizes(fails: true);
    picks(file('clip.mov'));
    await expectLater(
      const DeviceVideoSource().record(),
      throwsA(isA<PlatformException>()),
    );
    expect(left(), isEmpty);

    normalizes();
    picks(file('clip.mov'));
    await expectLater(
      const DeviceVideoSource().record(
        onTaken: (_) => throw PlatformException(code: 'gallery'),
      ),
      throwsA(isA<PlatformException>()),
    );
    expect(left(), isEmpty);

    normalizes(fails: true);
    picks([file('a.mp4'), file('b.mp4'), file('photo.jpg')]);
    await expectLater(
      const DeviceVideoSource().pickMultiple(),
      throwsA(isA<PlatformException>()),
    );
    expect(left(), isEmpty);
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test('backing out of the camera leaves nothing', () async {
    const uuid = '0c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f';
    backsOutOf('${uuid}123456789.jpg');
    expect(await const GalleryPicker().capture(), isNull);
    expect(left(), isEmpty);

    for (final name in ['${uuid}123456789.mp4', '0C1D2E3F-4A5B.MOV']) {
      backsOutOf(name);
      expect(await const DeviceVideoSource().record(), isNull);
      expect(left(), isEmpty);
    }
  });

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test(
    'the start removes what earlier versions left, and nothing else',
    () async {
      const uuid = '0c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f';
      for (final name in [
        // iPhone
        'image_picker_0C1D2E3F-1-2.jpg',
        'image_picker_0C1D2E3F-1-2trim.A1.MOV',
        '0C1D2E3F-4A5B.MOV',
        // Android
        '${uuid}123456789.jpg',
        '${uuid}123456789.mp4',
        'scaled_${uuid}123456789.jpg',
        'scaled_holiday.png',
        // Both
        'vyajena-video-0C1D2E3F.mp4',
        'voice-1700000000000000.wav',
      ]) {
        file(name);
      }
      Directory('${folder.path}/$uuid').createSync();
      file('$uuid/holiday.jpg');
      file('other.jpg');
      Directory('${folder.path}/WebView').createSync();
      file('WebView/image_picker_kept.jpg');

      await sweepTempMedia();

      expect(left(), ['WebView', 'other.jpg']);
      expect(
        File('${folder.path}/WebView/image_picker_kept.jpg').existsSync(),
        isTrue,
      );
    },
  );

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test(
    "the camera's own file goes, a clip in work stays",
    () async {
      file('0C1D2E3F-4A5B.MOV');
      file('image_picker_1.MOV');
      file('vyajena-video-1.mp4');
      await deleteCameraFiles();
      expect(left(), ['image_picker_1.MOV', 'vyajena-video-1.mp4']);
    },
  );

  // spec: app-ui/no-unencrypted-copy-is-left-behind
  test("on the Mac the user's own file stays", () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    picks(file('mine.jpg'));
    expect(await const GalleryPicker().pick(), [1, 2, 3]);
    expect(left(), ['mine.jpg']);
  });
}
