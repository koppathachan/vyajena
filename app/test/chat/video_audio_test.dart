// app-ui: Video bubble and player (change `video-audio-playback`). The
// playback-session configuration is applied on iOS only and never throws into
// playback.
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/video_audio.dart';

void main() {
  tearDown(() {
    debugDefaultTargetPlatformOverride = null;
    applyPlaybackSession = defaultApplyPlaybackSession;
  });

  // spec: app-ui/video-bubble-and-player
  test('configures the playback session on iOS', () async {
    var calls = 0;
    applyPlaybackSession = () async => calls++;
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;

    await configureVideoPlaybackSession();

    expect(calls, 1, reason: 'the playback session is set on iOS');
  });

  // spec: app-ui/video-bubble-and-player
  test('does not configure the session off iOS', () async {
    var calls = 0;
    applyPlaybackSession = () async => calls++;
    debugDefaultTargetPlatformOverride = TargetPlatform.android;

    await configureVideoPlaybackSession();

    expect(calls, 0, reason: 'Android does not gate media audio on a switch');
  });

  // spec: app-ui/video-bubble-and-player
  test('a failure configuring the session never throws into playback', () async {
    applyPlaybackSession = () async => throw StateError('session busy');
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;

    // Must complete normally — a session failure never blocks playback.
    await configureVideoPlaybackSession();
  });
}
