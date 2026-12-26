// app-ui: Hear a video sticker, Keep the sound of a clip (change
// `sticker-text-sound`): muted until tapped, heard once, one at a time, and kept only
// when the user chose to.
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/sticker_preview.dart';
import 'package:vyajena/chat/sticker_sound.dart';
import 'package:vyajena/chat/voice_playback.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_voice.dart';

/// Four frames of 100 ms, 16x16, looping.
final animated = base64Decode(
  'UklGRkwBAABXRUJQVlA4WAoAAAACAAAADwAADwAAQU5JTQYAAAAAAAAAAABBTk1GSAAAAAAAAAAA'
  'AA8AAA8AAGQAAAJWUDggMAAAANABAJ0BKhAAEAACADQloAJ0ugH4AAOwAP7tr9/+YJG6r+G3/3wJ'
  '9z5+58/7HgAAAEFOTUZEAAAAAAAAAAAADwAADwAAZAAAAFZQOCAsAAAA1AEAnQEqEAAQAAAANCWg'
  'AnS6AfgAA7AA/uN3f/Cr43IWt//MEjdV++AAAABBTk1GOgAAAAAAAAAAAA8AAA8AAGQAAABWUDgg'
  'IgAAAHQBAJ0BKhAAEAAAADQlmAJ0AUAAAJv+Lfg39CmOsneIAABBTk1GQgAAAAAAAAAAAA8AAA8A'
  'AGQAAABWUDggKgAAAJQBAJ0BKhAAEAAAADQloAJ0ugADmAD+5AF68p8Tbf/Qk/+CT/4JPxkAAA==',
);

/// A chat with two stickers with sound, and a voice message player beside them.
class Chat {
  final voices = FakeVoicePlugins();
  late final playback = VoicePlayback(voices.newPlayer);
  late final sounds = StickerSound(voices.newMixingPlayer, voice: playback);
  final core = FakeCoreService(storedUser: bob);
  final navigator = GlobalKey<NavigatorState>();
  var doubleTaps = 0;

  Future<void> show(
    WidgetTester tester, {
    bool sound = true,
    bool still = false,
    bool reacts = false,
    List<int> ids = const [1, 2],
  }) async {
    for (final id in ids) {
      core.cachedPictures[id] = animated;
      if (sound) core.soundFiles[id] = 'sound-$id.opus';
    }
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context).copyWith(disableAnimations: still),
          child: child!,
        ),
        home: Scaffold(
          body: Column(
            children: [
              for (final id in ids)
                ImageBubble(
                  key: Key('$id'),
                  core: core,
                  messageId: id,
                  sounds: sounds,
                  onDoubleTap: reacts ? () => doubleTaps++ : null,
                  image: ImageView(
                    width: 384,
                    height: 384,
                    thumbhash: FakeCoreService.stickerThumbhash,
                    size: BigInt.from(animated.length),
                    state: MediaStatus.available,
                  ),
                ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();
  }

  FakePlayer get player => voices.mixing.single;

  Future<void> tap(WidgetTester tester, int id) async {
    await tester.tap(find.byKey(Key('$id')));
    await tester.pump();
    await tester.pump();
  }

  void dispose() {
    sounds.dispose();
    playback.dispose();
  }
}

final on = find.byIcon(Icons.volume_up);
final off = find.byIcon(Icons.volume_off);

void main() {
  // spec: app-ui/hear-a-video-sticker
  testWidgets('muted until tapped, then heard once from its start', (
    tester,
  ) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    await chat.show(tester);
    expect(off, findsNWidgets(2));
    expect(chat.voices.mixing, isEmpty, reason: 'nothing plays by itself');

    await chat.tap(tester, 1);
    expect(chat.player.opened, ['sound-1.opus']);
    expect(chat.player.isPlaying, isTrue);
    expect(on, findsOneWidget);
    expect(find.byType(StickerOnce), findsOneWidget);
    expect(find.byType(ImageViewer), findsNothing);

    chat.player.finish();
    await tester.pump();
    await tester.pump();
    expect(off, findsNWidgets(2));
    expect(find.byType(StickerOnce), findsNothing);
    expect(chat.voices.plays, 1);

    await chat.tap(tester, 1);
    await chat.tap(tester, 1);
    expect(chat.player.isPlaying, isFalse, reason: 'the second tap mutes it');
    expect(off, findsNWidgets(2));
  });

  // spec: app-ui/hear-a-video-sticker
  testWidgets('one sticker or voice message at a time', (tester) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    await chat.show(tester);
    await chat.playback.toggle(9, () async => 'voice.opus');
    await tester.pump();
    final voice = chat.voices.players.single;

    await chat.tap(tester, 1);
    expect(voice.isPlaying, isFalse);
    expect(chat.playback.current, isNull);
    await chat.tap(tester, 2);
    expect(chat.player.opened, ['sound-1.opus', 'sound-2.opus']);
    expect(chat.sounds.current, 2);

    await chat.playback.toggle(9, () async => 'voice.opus');
    await tester.pump();
    expect(voice.isPlaying, isTrue);
    expect(chat.sounds.current, isNull);
    expect(chat.player.isPlaying, isFalse);
  });

  // spec: app-ui/hear-a-video-sticker
  testWidgets(
    'silent off the screen, under another one and in the background',
    (tester) async {
      final chat = Chat();
      addTearDown(chat.dispose);
      await chat.show(tester);
      await chat.tap(tester, 1);
      chat.navigator.currentState!.push(
        MaterialPageRoute<void>(builder: (_) => const Text('other')),
      );
      await tester.pumpAndSettle();
      expect(chat.player.isPlaying, isFalse, reason: 'under another screen');
      chat.navigator.currentState!.pop();
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));

      await chat.tap(tester, 1);
      expect(chat.player.isPlaying, isTrue);
      await chat.show(tester, ids: [2]);
      await tester.pump();
      expect(chat.player.isPlaying, isFalse, reason: 'scrolled away');

      await chat.tap(tester, 2);
      expect(chat.player.isPlaying, isTrue);
      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
      }
      await tester.pump();
      expect(chat.player.isPlaying, isFalse, reason: 'in the background');
      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
      }
    },
  );

  // spec: app-ui/hear-a-video-sticker
  testWidgets('without sound there is no mark and a tap does nothing', (
    tester,
  ) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    await chat.show(tester, sound: false);
    expect(off, findsNothing);
    await tester.tap(find.byKey(const Key('1')), warnIfMissed: false);
    await tester.pump();
    expect(chat.voices.mixing, isEmpty);
  });

  // spec: app-ui/hear-a-video-sticker
  // spec: app-ui/play-a-video-sticker
  testWidgets('with reduced motion it is heard and stands still', (
    tester,
  ) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    await chat.show(tester, still: true);
    await chat.tap(tester, 1);
    expect(chat.player.isPlaying, isTrue);
    expect(find.byType(StickerOnce), findsNothing);
  });

  // spec: app-ui/hear-a-video-sticker
  testWidgets('a double tap reacts and plays nothing', (tester) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    await chat.show(tester, reacts: true);
    final sticker = find.byKey(const Key('1'));
    await tester.tap(sticker);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(sticker);
    await tester.pump(const Duration(milliseconds: 400));
    expect(chat.doubleTaps, 1);
    expect(chat.voices.mixing, isEmpty);

    await tester.tap(sticker);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump();
    expect(chat.player.isPlaying, isTrue);
  });

  // spec: app-ui/hear-a-video-sticker
  testWidgets('a screen reader hears that it has sound', (tester) async {
    final chat = Chat();
    addTearDown(chat.dispose);
    chat.core.writtenOn[animated.first] = 'Good night';
    await chat.show(tester, ids: [1]);
    expect(
      find.bySemanticsLabel('Video sticker: Good night, with sound'),
      findsOneWidget,
    );
  });

  // spec: app-ui/hear-a-video-sticker
  testWidgets('its pictures start at the first and go on', (tester) async {
    await tester.pumpWidget(
      Directionality(
        textDirection: TextDirection.ltr,
        child: StickerOnce(webp: animated, placeholder: const Text('waiting')),
      ),
    );
    expect(find.text('waiting'), findsOneWidget);
    final drawn = <Object>[];
    for (var i = 0; i < 40 && drawn.length < 3; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 20)),
      );
      await tester.pump(const Duration(milliseconds: 100));
      final raw = find.byType(RawImage);
      if (raw.evaluate().isEmpty) continue;
      final picture = tester.widget<RawImage>(raw).image!;
      if (!drawn.any((d) => picture.isCloneOf(d as dynamic))) {
        drawn.add(picture.clone());
      }
    }
    expect(drawn.length, greaterThanOrEqualTo(3));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });
}
