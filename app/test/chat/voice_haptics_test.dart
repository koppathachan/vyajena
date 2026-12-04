// audio-messages: Voice recording haptics (change `audio-record-haptics`): a
// firmer impact as a recording starts, a lighter tick as it ends (release,
// slide-to-cancel and the auto-stop at the limit), never gating the capture and
// never touching the recorded clip.

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/composer.dart';

import '../support/app.dart';
import '../support/fake_voice.dart';
import 'voice_test.dart'
    show groupAsBob, mic, record, recordingBar, sendVoice, voicePreview;

const _start = 'HapticFeedbackType.mediumImpact';
const _stop = 'HapticFeedbackType.lightImpact';

/// Records every haptic the app asks for ([fail]: and refuses each one).
List<String> captureHaptics(WidgetTester tester, {bool fail = false}) {
  final felt = <String>[];
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
    SystemChannels.platform,
    (call) async {
      if (call.method == 'HapticFeedback.vibrate') {
        felt.add(call.arguments as String);
        if (fail) throw PlatformException(code: 'no-haptics');
      }
      return null;
    },
  );
  addTearDown(
    () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      null,
    ),
  );
  return felt;
}

void main() {
  // spec: audio-messages/voice-recording-haptics
  testWidgets('a firmer impact as recording starts, a lighter tick when the '
      'mic is released', (tester) async {
    final felt = captureHaptics(tester);
    final voice = FakeVoicePlugins();
    await openAppWithVoice(tester, groupAsBob(), voice);

    final gesture = await tester.startGesture(tester.getCenter(mic));
    await tester.pump(const Duration(milliseconds: 50));
    // Capture began, and the start haptic did not hold it up.
    expect(voice.started, 1);
    expect(recordingBar, findsOneWidget);
    expect(felt, [_start]);

    await tester.pump(const Duration(seconds: 2));
    await gesture.up();
    await settle(tester);
    expect(voice.stopped, 1);
    expect(felt, [_start, _stop]);
  });

  // spec: audio-messages/voice-recording-haptics
  testWidgets('the auto-stop at the limit gives the same lighter tick', (
    tester,
  ) async {
    final felt = captureHaptics(tester);
    final voice = FakeVoicePlugins()..length = voiceLimit;
    await openAppWithVoice(tester, groupAsBob(), voice);

    final gesture = await tester.startGesture(tester.getCenter(mic));
    await tester.pump(const Duration(milliseconds: 50));
    await tester.pump(voiceLimit + const Duration(seconds: 1));
    await settle(tester);
    expect(voice.stopped, 1);
    expect(felt, [_start, _stop], reason: 'stopped by itself, still held');
    await gesture.up();
    await settle(tester);
    expect(felt, [_start, _stop], reason: 'letting go adds nothing');
  });

  // spec: audio-messages/voice-recording-haptics
  testWidgets('sliding to cancel is an ending too: the lighter tick', (
    tester,
  ) async {
    final felt = captureHaptics(tester);
    final voice = FakeVoicePlugins();
    await openAppWithVoice(tester, groupAsBob(), voice);
    await record(tester, slide: 120);
    expect(voice.cancelled, 1);
    expect(felt, [_start, _stop]);
  });

  for (final fail in [false, true]) {
    // spec: audio-messages/voice-recording-haptics
    testWidgets('the clip the core gets is the recorder\'s bytes '
        '(haptics ${fail ? 'refused' : 'working'})', (tester) async {
      final felt = captureHaptics(tester, fail: fail);
      final core = groupAsBob();
      final voice = FakeVoicePlugins()
        ..contents = Uint8List.fromList([9, 8, 7, 6, 5]);
      await openAppWithVoice(tester, core, voice);
      await record(tester);
      expect(felt, [_start, _stop], reason: 'asked either way');
      expect(voicePreview, findsOneWidget);
      await tap(tester, sendVoice);
      expect(core.sentRecordings.single, [9, 8, 7, 6, 5]);
      expect(voice.lastClip!.deleted, isTrue);
    });
  }
}
