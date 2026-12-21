// app-ui: In-app sounds mix with other audio.
import 'package:audio_session/audio_session.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/audio_focus.dart';

void main() {
  late List<AudioSessionConfiguration> applied;

  setUp(() {
    resetAudioFocus();
    applied = [];
    configureSession = (config) async => applied.add(config);
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
  });

  tearDown(() => debugDefaultTargetPlatformOverride = null);

  // spec: app-ui/in-app-sounds-mix-with-other-audio
  test(
    'a blip plays in the ambient category, mixed with other audio',
    () async {
      await prepareEffectSession();
      expect(
        applied.single.avAudioSessionCategory,
        AVAudioSessionCategory.ambient,
      );
      expect(
        applied.single.avAudioSessionCategoryOptions,
        AVAudioSessionCategoryOptions.mixWithOthers,
      );
      // Already ambient: the next blip changes nothing.
      await prepareEffectSession();
      expect(applied, hasLength(1));
    },
  );

  // spec: app-ui/in-app-sounds-mix-with-other-audio
  test(
    'a blip leaves the session alone while a video or recording holds it',
    () async {
      holdMediaSession();
      await prepareEffectSession();
      expect(applied, isEmpty);
      releaseMediaSession();
      await prepareEffectSession();
      expect(
        applied.single.avAudioSessionCategory,
        AVAudioSessionCategory.ambient,
      );
    },
  );

  // spec: app-ui/in-app-sounds-mix-with-other-audio
  test(
    'a voice message still plays in the default, non-mixing category',
    () async {
      await prepareEffectSession();
      await prepareVoicePlayback();
      expect(
        applied.last.avAudioSessionCategory,
        AVAudioSessionCategory.soloAmbient,
      );
      await prepareEffectSession();
      expect(
        applied.last.avAudioSessionCategory,
        AVAudioSessionCategory.ambient,
      );
    },
  );

  // spec: app-ui/in-app-sounds-mix-with-other-audio
  test('Android sets no session category', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    await prepareEffectSession();
    expect(applied, isEmpty);
  });
}
