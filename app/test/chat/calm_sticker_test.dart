// app-ui: Calm stillness. A video sticker under Calm: still until tapped, played once,
// and a double tap that still reacts.
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/sticker_preview.dart';
import 'package:vyajena/chat/sticker_sound.dart';
import 'package:vyajena/chat/voice_playback.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_voice.dart';
import 'sticker_sound_test.dart' show animated;

final _play = find.byIcon(Icons.play_arrow);
final _bubble = find.byType(ImageBubble);

class _Chat {
  final voices = FakeVoicePlugins();
  late final playback = VoicePlayback(voices.newPlayer);
  late final sounds = StickerSound(voices.newMixingPlayer, voice: playback);
  final core = FakeCoreService(storedUser: bob);
  var doubleTaps = 0;

  Future<void> show(WidgetTester tester, {bool sound = false}) async {
    addTearDown(() {
      sounds.dispose();
      playback.dispose();
    });
    core.cachedPictures[1] = animated;
    if (sound) core.soundFiles[1] = 'sound-1.opus';
    await tester.pumpWidget(
      MaterialApp(
        theme: themeFor(AppTheme.calm, Brightness.light),
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context).copyWith(disableAnimations: true),
          child: child!,
        ),
        home: Scaffold(
          body: Center(
            child: ImageBubble(
              core: core,
              messageId: 1,
              sounds: sounds,
              onDoubleTap: () => doubleTaps++,
              image: ImageView(
                width: 384,
                height: 384,
                thumbhash: FakeCoreService.stickerThumbhash,
                size: BigInt.from(animated.length),
                state: MediaStatus.available,
              ),
            ),
          ),
        ),
      ),
    );
    await _decode(tester);
  }
}

/// Lets the engine decode, and the pictures' time pass.
Future<void> _decode(WidgetTester tester, [int times = 3]) async {
  for (var i = 0; i < times; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 20)),
    );
    await tester.pump(const Duration(milliseconds: 100));
  }
}

StickerPass _pass(WidgetTester tester) =>
    tester.widget<StickerOnce>(find.byType(StickerOnce)).pass;

void main() {
  // spec: app-ui/calm-stillness
  testWidgets('still with a play mark; a tap plays it once at once', (
    tester,
  ) async {
    final chat = _Chat();
    await chat.show(tester);
    expect(_play, findsOneWidget);
    expect(_pass(tester), StickerPass.first);

    await tester.tap(_bubble);
    await tester.pump();
    expect(_pass(tester), StickerPass.once, reason: 'no wait for a second tap');
    expect(_play, findsNothing);
    expect(find.byType(ImageViewer), findsNothing);

    await _decode(tester, 40);
    expect(_pass(tester), StickerPass.first);
    expect(_play, findsOneWidget);
    expect(chat.voices.mixing, isEmpty);
  });

  // spec: app-ui/calm-stillness
  testWidgets('the first picture stays while nothing is tapped', (
    tester,
  ) async {
    await _Chat().show(tester);
    final drawn = find.descendant(
      of: find.byType(StickerOnce),
      matching: find.byType(RawImage),
    );
    final first = tester.widget<RawImage>(drawn).image!.clone();
    addTearDown(first.dispose);
    await _decode(tester, 10);
    expect(tester.widget<RawImage>(drawn).image!.isCloneOf(first), isTrue);
  });

  // spec: app-ui/calm-stillness
  // spec: app-ui/hear-a-video-sticker
  testWidgets('one with sound is heard with its pictures, and a tap stops it', (
    tester,
  ) async {
    final chat = _Chat();
    await chat.show(tester, sound: true);
    expect(find.byIcon(Icons.volume_off), findsOneWidget);
    expect(_play, findsOneWidget);

    await tester.tap(_bubble);
    await tester.pump();
    await tester.pump();
    expect(chat.voices.mixing.single.isPlaying, isTrue);
    expect(find.byIcon(Icons.volume_up), findsOneWidget);
    expect(_pass(tester), StickerPass.once);

    await tester.pump(kDoubleTapTimeout);
    await tester.tap(_bubble);
    await tester.pump();
    await tester.pump();
    expect(chat.voices.mixing.single.isPlaying, isFalse);
    expect(_pass(tester), StickerPass.first);
    expect(chat.doubleTaps, 0);
    await tester.pump(kDoubleTapTimeout);
    await _decode(tester, 10);
  });

  // spec: app-ui/calm-stillness
  // spec: pet-reactions/double-tap-to-react
  testWidgets('a double tap reacts and leaves it still', (tester) async {
    final chat = _Chat();
    await chat.show(tester, sound: true);
    await tester.tap(_bubble);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(_bubble);
    await tester.pump();
    await tester.pump();
    expect(chat.doubleTaps, 1);
    expect(_pass(tester), StickerPass.first);
    expect(chat.voices.mixing.single.isPlaying, isFalse);
    await tester.pump(kDoubleTapTimeout);
    await _decode(tester, 10);
  });

  // spec: app-ui/calm-stillness
  testWidgets('under the phone\'s reduce-motion setting only the sound plays', (
    tester,
  ) async {
    reduceMotion(tester);
    final chat = _Chat();
    await chat.show(tester, sound: true);
    await tester.tap(_bubble);
    await tester.pump();
    await tester.pump();
    expect(chat.voices.mixing.single.isPlaying, isTrue);
    expect(_pass(tester), StickerPass.first);
    chat.voices.mixing.single.finish();
    await tester.pump();
    await tester.pump();
    expect(_play, findsOneWidget);
    await tester.pump(kDoubleTapTimeout);
  });

  // spec: app-ui/calm-stillness
  testWidgets('a silent one has no play mark under that setting', (
    tester,
  ) async {
    reduceMotion(tester);
    await _Chat().show(tester);
    expect(_play, findsNothing);
    expect(_pass(tester), StickerPass.first);
  });

  // spec: app-ui/calm-stillness
  testWidgets('a screen reader hears that it can be played', (tester) async {
    await _Chat().show(tester);
    expect(
      tester.getSemantics(find.bySemanticsLabel('Video sticker')),
      isSemantics(isButton: true, hasTapAction: true, onTapHint: 'play it'),
    );
  });
}
