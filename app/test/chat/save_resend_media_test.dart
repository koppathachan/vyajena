// app-ui: Forward a message (photos, stickers and videos); Save a photo or
// video; Save camera photos and videos (change `save-resend-media`).
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/gallery.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/chat/picture_picker.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_gallery.dart';
import '../support/fake_video.dart';
import '../support/fake_voice.dart';
import 'sticker_sound_test.dart' show animated;

final image = find.byKey(const Key('image-bubble'));
final video = find.byKey(const Key('video-bubble'));
final save = find.byKey(const Key('save-to-gallery'));
final forward = find.byKey(const Key('forward'));
final viewerSave = find.byKey(const Key('viewer-save'));
final viewerForward = find.byKey(const Key('viewer-forward'));
final setting = find.byKey(const Key('save-camera-media'));

/// Alice's phone, in the lobby and a DM with Bob, landed on the chat list.
Future<FakeCoreService> open(
  WidgetTester tester,
  FakeGallery gallery, {
  PicturePicker? pictures,
  FakeVoicePlugins? voice,
}) async {
  final core = FakeCoreService(storedUser: alice)
    ..memberDevices = const [
      MemberDevice(user: akira, device: '01'),
      MemberDevice(user: alice, device: '02'),
      MemberDevice(user: bob, device: '03'),
    ]
    ..dmChats = const [
      ChatSummary(
        chatId: 1,
        kind: ChatKindInfo.dm(peer: bob, waiting: false, closed: false),
        unread: 0,
        countsInTotal: true,
        unseenMentions: 0,
        muted: false,
        historyFloor: false,
      ),
    ];
  reduceMotion(tester);
  await tester.pumpWidget(
    VyajenaApp(
      core: core,
      themeStore: MemoryThemeModeStore(),
      gallery: gallery,
      pictures: pictures ?? FakePicker(),
      video: FakeVideoSource(),
      voice: voice ?? FakeVoicePlugins(),
    ),
  );
  await core.open();
  await settle(tester);
  return core;
}

/// [open], then into the lobby.
Future<FakeCoreService> openLobby(
  WidgetTester tester,
  FakeGallery gallery, {
  PicturePicker? pictures,
  FakeVoicePlugins? voice,
}) async {
  final core = await open(tester, gallery, pictures: pictures, voice: voice);
  await enterGroup(tester);
  return core;
}

Future<void> longPress(WidgetTester tester, Finder finder) async {
  await tester.longPress(finder);
  await settle(tester);
}

void main() {
  // spec: app-ui/forward-a-message
  testWidgets('a photo is forwarded from its menu, whoever sent it', (
    tester,
  ) async {
    final core = await openLobby(tester, FakeGallery());
    final message = core.receiveImage(bob, caption: 'on the roof');
    await settle(tester);

    await longPress(tester, image);
    await tap(tester, forward);
    expect(find.byKey(const Key('forward-to-0')), findsNothing);
    await tap(tester, find.byKey(const Key('forward-to-1')));

    expect(core.args['forwardMedia'], (id: message.id, chatId: 1));
    expect(find.text('Forwarded to bob'), findsOneWidget);
    expect(core.sentPictures, isEmpty, reason: 'the core sends it, not Dart');
  });

  // spec: app-ui/forward-a-message
  testWidgets('a photo is forwarded from the full-screen viewer', (
    tester,
  ) async {
    final core = await openLobby(tester, FakeGallery());
    final message = core.receiveImage(bob);
    await settle(tester);
    await tap(tester, image);
    await tap(tester, image);

    await tap(tester, viewerForward);
    await tap(tester, find.byKey(const Key('forward-to-1')));

    expect(core.args['forwardMedia'], (id: message.id, chatId: 1));
  });

  // spec: app-ui/forward-a-message
  testWidgets('a video is forwarded; a voice message, a card and expired media '
      'are not', (tester) async {
    final core = await openLobby(tester, FakeGallery());
    final clip = core.receiveVideo(bob);
    await settle(tester);
    await longPress(tester, video);
    await tap(tester, forward);
    await tap(tester, find.byKey(const Key('forward-to-1')));
    expect(core.args['forwardMedia'], (id: clip.id, chatId: 1));

    core.messages.clear();
    core.receiveImage(bob, expired: true);
    await settle(tester);
    await longPress(tester, image);
    expect(find.text(replyLabel), findsOneWidget);
    expect(forward, findsNothing);
    expect(save, findsNothing);
  });

  // spec: app-ui/forward-a-message
  // spec: app-ui/save-a-photo-or-video
  // spec: app-ui/hear-a-video-sticker
  testWidgets('a video sticker with sound is forwarded and saved from its menu, '
      'and a tap still plays it', (tester) async {
    final gallery = FakeGallery();
    final voice = FakeVoicePlugins();
    final core = await openLobby(tester, gallery, voice: voice);
    final sticker = core.receiveImage(
      bob,
      width: 384,
      height: 384,
      thumbhash: FakeCoreService.stickerThumbhash,
    );
    core.piPictures[sticker.id] = animated;
    core.soundFiles[sticker.id] = 'sound.opus';
    await settle(tester);
    await tap(tester, image);
    final heard = find.byKey(const Key('sticker-sound'));
    expect(heard, findsOneWidget);

    await longPress(tester, heard);
    await tap(tester, forward);
    await tap(tester, find.byKey(const Key('forward-to-1')));
    expect(core.args['forwardMedia'], (id: sticker.id, chatId: 1));
    await longPress(tester, heard);
    expect(find.text(saveStillLabel), findsOneWidget);
    expect(find.text(saveToGalleryLabel), findsNothing);
    await tap(tester, save);
    expect(gallery.images, hasLength(1));
    expect(find.text(savedStillText), findsOneWidget);
    expect(voice.mixing, isEmpty, reason: 'the menu does not play it');

    await tester.tap(heard);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump();
    expect(voice.mixing.single.isPlaying, isTrue);
    expect(find.byType(ImageViewer), findsNothing);
    voice.mixing.single.finish();
    await tester.pump();
    await tester.pump();
  });

  // spec: app-ui/forward-a-message
  testWidgets('media that turns out to be expired says so and loses its '
      'entries', (tester) async {
    final gallery = FakeGallery();
    final core = await openLobby(tester, gallery);
    final message = core.receiveImage(bob);
    core.piPictures.remove(message.id);
    await settle(tester);

    await longPress(tester, image);
    await tap(tester, save);

    expect(gallery.images, isEmpty);
    expect(find.text(savedToGalleryText), findsNothing);
    expect(find.byType(SnackBar), findsOneWidget);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a photo that is not downloaded yet is downloaded and saved', (
    tester,
  ) async {
    final gallery = FakeGallery();
    final core = await openLobby(tester, gallery);
    final message = core.receiveImage(bob);
    await settle(tester);
    expect(gallery.asked, 0, reason: 'nothing is asked before Save');

    await longPress(tester, image);
    expect(find.text(saveToGalleryLabel), findsOneWidget);
    await tap(tester, save);

    expect(core.args['galleryImage'], message.id);
    expect(gallery.images.single.bytes, FakeCoreService.blurPng);
    expect(gallery.images.single.png, isFalse);
    expect(find.text(savedToGalleryText), findsOneWidget);
    expect(
      find.byKey(const Key('image-picture')),
      findsOneWidget,
      reason: 'the chat shows what was just downloaded',
    );
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a photo that was just saved opens with one tap', (tester) async {
    final core = await openLobby(tester, FakeGallery());
    core.receiveImage(bob);
    await settle(tester);
    await longPress(tester, image);
    await tap(tester, save);

    await tap(tester, image);

    expect(find.byKey(const Key('image-viewer')), findsOneWidget);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('the viewer saves the photo it shows', (tester) async {
    final gallery = FakeGallery();
    final core = await openLobby(tester, gallery);
    core.receiveImage(bob);
    await settle(tester);
    await tap(tester, image);
    await tap(tester, image);

    await tap(tester, viewerSave);

    expect(gallery.images, hasLength(1));
    expect(find.text(savedToGalleryText), findsOneWidget);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a video is saved from the file the core keeps', (tester) async {
    final gallery = FakeGallery();
    final core = await openLobby(tester, gallery);
    final clip = core.receiveVideo(bob);
    core.serverVideoClips[clip.id] = '/media/clip.mp4';
    await settle(tester);

    await longPress(tester, video);
    await tap(tester, save);

    expect(gallery.videos, ['/media/clip.mp4']);
    expect(find.text(savedToGalleryText), findsOneWidget);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a viewer shows only the buttons it was given', (tester) async {
    final pressed = <String>[];
    Future<void> show({required bool saves}) => tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            appBar: AppBar(
              actions: mediaActions(
                context,
                onForward: (_) => pressed.add('forward'),
                onSave: saves ? (_) => pressed.add('save') : null,
              ),
            ),
          ),
        ),
      ),
    );
    await show(saves: true);
    await tester.tap(viewerForward);
    await tester.tap(viewerSave);
    expect(pressed, ['forward', 'save']);

    await show(saves: false);
    expect(viewerForward, findsOneWidget);
    expect(viewerSave, findsNothing);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a refusal saves nothing and leads to the settings', (
    tester,
  ) async {
    final gallery = FakeGallery(allowed: false);
    final core = await openLobby(tester, gallery);
    core.receiveImage(bob);
    await settle(tester);

    await longPress(tester, image);
    await tap(tester, save);

    expect(gallery.images, isEmpty);
    expect(find.text(galleryDeniedText), findsOneWidget);
    await tap(tester, find.text('Settings'));
    expect(gallery.settingsOpened, 1);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a failed save says so', (tester) async {
    final gallery = FakeGallery(failure: PlatformException(code: 'failed'));
    final core = await openLobby(tester, gallery);
    core.receiveImage(bob);
    await settle(tester);

    await longPress(tester, image);
    await tap(tester, save);

    expect(find.text(galleryFailedText), findsOneWidget);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('a deleted photo offers neither Save nor Forward', (
    tester,
  ) async {
    final core = await openLobby(tester, FakeGallery());
    final message = core.receiveImage(bob);
    await core.deleteMessage(0, message.id);
    core.receive(bob, 'gone');
    await settle(tester);

    await longPress(tester, find.text(deletedText));
    expect(save, findsNothing);
    expect(forward, findsNothing);
  });

  // spec: app-ui/save-a-photo-or-video
  testWidgets('the Mac has Forward but no Save and no setting', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    BuildContext? context;
    await tester.pumpWidget(
      GalleryScope(
        gallery: FakeGallery(),
        child: Builder(
          builder: (c) {
            context = c;
            return const SizedBox();
          },
        ),
      ),
    );
    expect(GalleryScope.of(context!), isNull);
    debugDefaultTargetPlatformOverride = null;
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('off at first: a photo Alice takes is not saved', (tester) async {
    final gallery = FakeGallery();
    await openLobby(
      tester,
      gallery,
      pictures: FakePicker(FakeCoreService.blurPng),
    );
    await takePhoto(tester);

    expect(find.byKey(const Key('staged-0')), findsOneWidget);
    expect(gallery.images, isEmpty);
    expect(gallery.asked, 0);
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('on: a photo and a video are saved when they are taken', (
    tester,
  ) async {
    final gallery = FakeGallery(camera: true);
    await openLobby(
      tester,
      gallery,
      pictures: FakePicker(FakeCoreService.blurPng),
    );
    await takePhoto(tester);
    expect(gallery.images.single.bytes, FakeCoreService.blurPng);
    expect(gallery.images.single.png, isTrue);

    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-video')));
    await tap(tester, find.byKey(const Key('video-record')));
    expect(gallery.videos, ['/camera/clip.mov']);
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('on: a gallery pick is not saved again', (tester) async {
    final gallery = FakeGallery(camera: true);
    await openLobby(
      tester,
      gallery,
      pictures: FakePicker(FakeCoreService.blurPng),
    );
    await tap(tester, find.byKey(const Key('attach-image')));
    await tap(tester, find.byKey(const Key('attach-photo')));
    await tap(tester, find.byKey(const Key('photo-gallery')));

    expect(find.byKey(const Key('staged-0')), findsOneWidget);
    expect(gallery.images, isEmpty);
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('on: a failed save is said and the photo can still be sent', (
    tester,
  ) async {
    await openLobby(
      tester,
      FakeGallery(camera: true, failure: PlatformException(code: 'failed')),
      pictures: FakePicker(FakeCoreService.blurPng),
    );
    await takePhoto(tester);

    expect(find.text(galleryFailedText), findsOneWidget);
    expect(find.byKey(const Key('staged-0')), findsOneWidget);
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('turning the setting on asks for the permission and keeps it', (
    tester,
  ) async {
    tall(tester);
    final gallery = FakeGallery();
    await open(tester, gallery);
    await openProfileTab(tester);
    expect(tester.widget<SwitchListTile>(setting).value, isFalse);
    expect(find.textContaining('outside the encrypted app'), findsOneWidget);

    await tap(tester, setting);
    expect(gallery.asked, 1);
    expect(gallery.camera, isTrue);
    expect(tester.widget<SwitchListTile>(setting).value, isTrue);

    await tap(tester, setting);
    expect(gallery.asked, 1, reason: 'turning it off asks nothing');
    expect(gallery.camera, isFalse);
  });

  // spec: app-ui/save-camera-photos-and-videos
  testWidgets('a refusal leaves the setting off', (tester) async {
    tall(tester);
    final gallery = FakeGallery(allowed: false);
    await open(tester, gallery);
    await openProfileTab(tester);

    await tap(tester, setting);
    expect(gallery.camera, isFalse);
    expect(tester.widget<SwitchListTile>(setting).value, isFalse);
    expect(find.text(galleryDeniedText), findsOneWidget);
  });
}

/// Takes a photo with the chat's camera into the compose tray.
Future<void> takePhoto(WidgetTester tester) async {
  await tap(tester, find.byKey(const Key('attach-image')));
  await tap(tester, find.byKey(const Key('attach-photo')));
  await tap(tester, find.byKey(const Key('photo-camera')));
}
