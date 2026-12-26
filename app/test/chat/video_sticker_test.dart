// app-ui: Make a video sticker, Play a video sticker (change `video-stickers`):
// pick a clip, choose where its 3 seconds start, send or keep it; it plays in
// the chat and stands still in the tray and with reduced motion.
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/sticker_preview.dart';
import 'package:vyajena/chat/sticker_screens.dart';
import 'package:vyajena/chat/video_plugins.dart';
import 'package:vyajena/chat/video_sticker_screen.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_sticker.dart';
import '../support/fake_sticker_library.dart';
import '../support/fake_voice.dart';

/// A clip of [length]; its frames carry the second they start at as their first
/// byte.
class FakeStickerClips extends StickerClips {
  FakeStickerClips(this.length, {this.backsOut = false});

  final Duration length;
  final bool backsOut;

  /// Makes [frames] fail, as for a clip the phone cannot decode.
  bool unreadable = false;

  final List<Duration> starts = [];
  final List<String> discarded = [];

  @override
  Future<String?> pick() async => backsOut ? null : 'clip.mp4';

  @override
  Future<ClipFrames> frames(String path, Duration start) async {
    starts.add(start);
    if (unreadable) throw StateError('no video track');
    const edge = 2;
    const count = 3;
    return ClipFrames(
      rgba: Uint8List(edge * edge * 4 * count)..[0] = start.inSeconds,
      edge: edge,
      count: count,
      clip: length,
      sound: sound,
    );
  }

  /// The sound of every part read, or null for a silent clip.
  Uint8List? sound;

  @override
  Future<String> soundFile(String path, Uint8List sound) async => '$path.wav';

  @override
  Future<void> discard(String path) async => discarded.add(path);
}

/// Four frames of 100 ms, 16x16, looping.
final animated = base64Decode(
  'UklGRkwBAABXRUJQVlA4WAoAAAACAAAADwAADwAAQU5JTQYAAAAAAAAAAABBTk1GSAAAAAAAAAAA'
  'AA8AAA8AAGQAAAJWUDggMAAAANABAJ0BKhAAEAACADQloAJ0ugH4AAOwAP7tr9/+YJG6r+G3/3wJ'
  '9z5+58/7HgAAAEFOTUZEAAAAAAAAAAAADwAADwAAZAAAAFZQOCAsAAAA1AEAnQEqEAAQAAAANCWg'
  'AnS6AfgAA7AA/uN3f/Cr43IWt//MEjdV++AAAABBTk1GOgAAAAAAAAAAAA8AAA8AAGQAAABWUDgg'
  'IgAAAHQBAJ0BKhAAEAAAADQlmAJ0AUAAAJv+Lfg39CmOsneIAABBTk1GQgAAAAAAAAAAAA8AAA8A'
  'AGQAAABWUDggKgAAAJQBAJ0BKhAAEAAAADQloAJ0ugADmAD+5AF68p8Tbf/Qk/+CT/4JPxkAAA==',
);

final fromVideo = find.byKey(const Key('new-video-sticker'));
final screen = find.byKey(const Key('video-sticker'));
final part = find.byKey(const Key('video-sticker-part'));
final slider = find.byKey(const Key('video-sticker-start'));
final send = find.byKey(const Key('send-video-sticker'));
final save = find.byKey(const Key('save-video-sticker'));

Future<FakeCoreService> open(
  WidgetTester tester,
  FakeStickerClips clips, {
  bool cutsOut = true,
  FakeVoicePlugins? voices,
}) async {
  final core = FakeCoreService(storedUser: bob)
    ..memberDevices = const [
      MemberDevice(user: akira, device: '01'),
      MemberDevice(user: bob, device: '03'),
    ];
  await openAppWithStickers(
    tester,
    core,
    FakePicker(),
    FakeSegmenter(supported: cutsOut),
    clips: clips,
    voice: voices,
  );
  await tap(tester, find.byKey(const Key('attach-image')));
  await tap(tester, find.byKey(const Key('attach-saved-sticker')));
  return core;
}

/// The different pictures [image] draws in over a second.
Future<int> picturesDrawn(WidgetTester tester, Finder image) async {
  final drawn = <Object>[];
  for (var i = 0; i < 12; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 20)),
    );
    await tester.pump(const Duration(milliseconds: 100));
    final raw = find.descendant(of: image, matching: find.byType(RawImage));
    final picture = tester.widget<RawImage>(raw).image;
    if (picture != null && !drawn.any((d) => picture.isCloneOf(d as dynamic))) {
      drawn.add(picture.clone());
    }
  }
  return drawn.length;
}

void main() {
  // spec: app-ui/make-a-video-sticker
  // spec: video-sticker/frames-are-read-on-the-device
  testWidgets('pick a clip, choose the part and send it', (tester) async {
    final clips = FakeStickerClips(const Duration(seconds: 20));
    final core = await open(tester, clips);

    await tap(tester, fromVideo);
    expect(screen, findsOneWidget);
    expect(
      tester.getSize(find.byType(StickerLoop)).width,
      384 / tester.view.devicePixelRatio,
    );
    expect(find.text('0:00 to 0:03'), findsOneWidget);
    expect(clips.starts, [Duration.zero]);

    final track = tester.getRect(slider);
    await tester.tapAt(track.center);
    await settle(tester);
    final start = clips.starts.last;
    expect(start.inSeconds, closeTo(8, 1));
    expect(clips.starts, hasLength(2));
    expect(core.sentVideoStickers, isEmpty);

    await tap(tester, send);
    final sent = core.sentVideoStickers.single;
    expect(sent.edge, 2);
    expect(sent.rgba.first, start.inSeconds, reason: 'the part shown is sent');
    expect(screen, findsNothing);
    expect(clips.discarded, ['clip.mp4']);
  });

  // spec: app-ui/make-a-video-sticker
  testWidgets('a short clip is used whole', (tester) async {
    final clips = FakeStickerClips(const Duration(seconds: 2));
    await open(tester, clips);
    await tap(tester, fromVideo);
    expect(slider, findsNothing);
    expect(part, findsNothing);
    expect(tester.widget<FilledButton>(send).onPressed, isNotNull);
  });

  // spec: app-ui/make-a-video-sticker
  testWidgets('an unreadable clip is reported and cannot be sent', (
    tester,
  ) async {
    final clips = FakeStickerClips(const Duration(seconds: 5))
      ..unreadable = true;
    final core = await open(tester, clips);
    await tap(tester, fromVideo);
    expect(find.text(unreadableClipText), findsOneWidget);
    expect(tester.widget<FilledButton>(send).onPressed, isNull);

    await tap(tester, find.byKey(const Key('video-sticker-close')));
    expect(core.sentVideoStickers, isEmpty);
    expect(clips.discarded, ['clip.mp4']);
  });

  // spec: app-ui/make-a-video-sticker
  testWidgets('keep it, then send it too', (tester) async {
    final clips = FakeStickerClips(const Duration(seconds: 3));
    final core = await open(tester, clips);
    await tap(tester, fromVideo);
    await tap(tester, save);
    expect(core.savedLibrary, hasLength(1));
    expect(find.text(savedStickerText), findsOneWidget);
    expect(tester.widget<OutlinedButton>(save).onPressed, isNull);
    await tap(tester, send);
    expect(core.sentVideoStickers, hasLength(1));
  });

  // spec: app-ui/add-text-to-a-sticker
  testWidgets('its text goes to the core as large as a frame', (tester) async {
    final core = await open(
      tester,
      FakeStickerClips(const Duration(seconds: 3)),
    );
    Future<void> sendWith(Finder button) async {
      await tester.tap(button);
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 200)),
      );
      await settle(tester);
    }

    await tap(tester, fromVideo);
    await tap(tester, save);
    await tap(tester, find.byKey(const Key('write-on-video-sticker')));
    await tester.enterText(
      find.byKey(const Key('sticker-text-field')),
      'Hello',
    );
    await tap(tester, find.byKey(const Key('sticker-text-done')));
    expect(find.text('Change text'), findsOneWidget);
    expect(find.text(savedStickerText), findsNothing);
    await sendWith(save);
    await sendWith(send);
    expect(core.stickerTexts.map((t) => t?.words), [null, 'Hello', 'Hello']);
    expect(core.stickerTexts.last!.edge, core.sentVideoStickers.single.edge);
  });

  // spec: app-ui/keep-the-sound-of-a-clip
  // spec: video-sticker/frames-are-read-on-the-device
  testWidgets('its sound is kept only when the user says so', (tester) async {
    final keep = find.byKey(const Key('video-sticker-sound'));
    final wav = Uint8List.fromList([5, 6]);
    final clips = FakeStickerClips(const Duration(seconds: 3))..sound = wav;
    final voices = FakeVoicePlugins();
    final core = await open(tester, clips, voices: voices);
    await tap(tester, fromVideo);
    expect(tester.widget<SwitchListTile>(keep).value, isFalse);
    expect(voices.mixing, isEmpty);
    await tap(tester, save);
    expect(core.stickerSounds, [null]);

    await tap(tester, keep);
    final player = voices.mixing.single;
    expect(player.opened, ['clip.mp4.wav'], reason: 'they hear the result');
    expect(player.isPlaying, isTrue);
    await tap(tester, save);
    expect(player.isPlaying, isFalse);
    await tap(tester, send);
    expect(core.stickerSounds, [null, wav, wav]);
  });

  // spec: app-ui/keep-the-sound-of-a-clip
  testWidgets('a silent clip offers no sound', (tester) async {
    await open(tester, FakeStickerClips(const Duration(seconds: 3)));
    await tap(tester, fromVideo);
    expect(find.byKey(const Key('video-sticker-sound')), findsNothing);
  });

  // spec: app-ui/make-a-video-sticker
  testWidgets('a full library is reported on the screen', (tester) async {
    final core = await open(
      tester,
      FakeStickerClips(const Duration(seconds: 3)),
    );
    core.fails['saveVideoSticker'] = const CoreError(
      kind: CoreErrorKind.stickerLibraryFull,
      message: 'full',
    );
    await tap(tester, fromVideo);
    await tap(tester, save);
    expect(find.text(fullLibraryText), findsOneWidget);
    expect(screen, findsOneWidget);
  });

  // spec: app-ui/make-a-video-sticker
  testWidgets('offered also where photos cannot be cut out', (tester) async {
    final clips = FakeStickerClips(const Duration(seconds: 3), backsOut: true);
    final core = await open(tester, clips, cutsOut: false);
    expect(find.byKey(const Key('new-sticker')), findsNothing);
    await tap(tester, fromVideo);
    expect(screen, findsNothing, reason: 'nothing was picked');
    expect(core.sentVideoStickers, isEmpty);
  });

  /// A bubble of a received video sticker of 320 pixels, already on the device.
  Widget bubble({bool still = false, int edge = 320}) {
    final core = FakeCoreService(storedUser: bob);
    core.cachedPictures[1] = animated;
    return MaterialApp(
      home: Builder(
        builder: (context) => MediaQuery(
          data: MediaQuery.of(context).copyWith(disableAnimations: still),
          child: Scaffold(
            body: Center(
              child: ImageBubble(
                core: core,
                messageId: 1,
                image: ImageView(
                  width: edge,
                  height: edge,
                  thumbhash: FakeCoreService.stickerThumbhash,
                  size: BigInt.from(animated.length),
                  state: MediaStatus.available,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  final picture = find.byKey(const Key('image-picture'));

  // spec: app-ui/play-a-video-sticker
  testWidgets('plays in the chat', (tester) async {
    await tester.pumpWidget(bubble());
    await tester.pump();
    expect(await picturesDrawn(tester, picture), greaterThan(3));
  });

  // spec: app-ui/play-a-video-sticker
  testWidgets('stands still with reduced motion', (tester) async {
    await tester.pumpWidget(bubble(still: true));
    await tester.pump();
    expect(await picturesDrawn(tester, picture), 1);
  });

  // spec: app-ui/play-a-video-sticker
  testWidgets('is never larger than its pixels and does not open', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 2;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(bubble());
    final box = find.byType(ImageBubble);
    expect(tester.getSize(box), const Size(160, 160), reason: 'while blurred');
    await tester.pump();
    expect(picture, findsOneWidget);
    expect(tester.getSize(box), const Size(160, 160));

    await tester.tap(box, warnIfMissed: false);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.byType(ImageViewer), findsNothing);
  });

  // spec: app-ui/play-a-video-sticker
  testWidgets('a larger animated picture stays within the bubble', (
    tester,
  ) async {
    await tester.pumpWidget(bubble(edge: 2048));
    await tester.pump();
    expect(tester.getSize(find.byType(ImageBubble)), const Size(180, 180));
  });

  // spec: app-ui/play-a-video-sticker
  testWidgets('stands still in the tray', (tester) async {
    await tester.pumpWidget(
      MaterialApp(home: SavedStickerImage(library: _AnimatedLibrary(), id: 1)),
    );
    await tester.pump();
    expect(await picturesDrawn(tester, find.byType(SavedStickerImage)), 1);
  });
}

class _AnimatedLibrary extends FakeStickerLibrary {
  @override
  Future<Uint8List> image(int id) async => animated;
}
