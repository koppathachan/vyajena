// spec: arcade-sounds/outgoing-message-send-sound
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/app_theme.dart';

/// The mono 16-bit samples and rate of a plain PCM WAV.
(Int16List, int) _pcm(Uint8List bytes) {
  final data = ByteData.sublistView(bytes);
  var at = 12;
  var rate = 0;
  while (at + 8 <= bytes.length) {
    final id = String.fromCharCodes(bytes.sublist(at, at + 4));
    final size = data.getUint32(at + 4, Endian.little);
    if (id == 'fmt ') {
      expect(data.getUint16(at + 10, Endian.little), 1, reason: 'mono');
      rate = data.getUint32(at + 12, Endian.little);
      expect(data.getUint16(at + 22, Endian.little), 16, reason: '16-bit');
    } else if (id == 'data') {
      final samples = Int16List(size ~/ 2);
      for (var i = 0; i < samples.length; i++) {
        samples[i] = data.getInt16(at + 8 + i * 2, Endian.little);
      }
      return (samples, rate);
    }
    at += 8 + size + (size & 1);
  }
  fail('no data chunk');
}

void main() {
  for (final MapEntry(key: theme, value: (:peak, :pitch)) in {
    'lavender': (peak: -30.0, pitch: 450.0),
    'arcadeMax': (peak: -30.0, pitch: 450.0),
    'bouncy': (peak: -26.0, pitch: 1200.0),
  }.entries) {
    _soft(ThemeSounds(theme).send!, peak: peak, pitch: pitch);
  }

  // spec: arcade-sounds/incoming-message-notification-sound
  test('iOS and Android take each receive sound from the theme\'s folder', () {
    String read(String path) => File(path).readAsStringSync();
    expect(
      read('ios/Runner/AppDelegate.swift'),
      contains(r'forAsset: "assets/themes/\($0)/receive.wav"'),
    );
    // Compiled into the app and its notification extension.
    expect(
      'ThemeSound.swift in Sources */,'.allMatches(
        read('ios/Runner.xcodeproj/project.pbxproj'),
      ),
      hasLength(2),
    );
    final gradle = read('android/app/build.gradle.kts');
    expect(gradle, contains('fileTree("../../assets/themes")'));
    expect(gradle, contains('include("*/receive.wav")'));
    expect(gradle, contains(r'theme_${sound.parentFile.name.lowercase()}.wav'));
    for (final theme in AppTheme.values) {
      final receive = theme.sounds.receive;
      if (receive != null) expect(File(receive).existsSync(), isTrue);
    }
  });
}

void _soft(String asset, {required double peak, required double pitch}) {
  test('$asset is soft (peak <= $peak dBFS) and low (<= $pitch Hz)', () {
    final (samples, rate) = _pcm(File(asset).readAsBytesSync());
    final loudest = samples.fold<int>(0, (m, s) => max(m, s.abs()));
    final dbfs = 20 * log(loudest / 32768) / ln10;
    expect(dbfs, lessThanOrEqualTo(peak));

    var crossings = 0;
    for (var i = 1; i < samples.length; i++) {
      if ((samples[i - 1] < 0) != (samples[i] < 0)) crossings++;
    }
    final hz = crossings / 2 / (samples.length / rate);
    expect(hz, lessThanOrEqualTo(pitch));
  });
}
