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
  for (final sounds in ThemeSounds.values) {
    if (sounds.send case final send?) {
      sounds == ThemeSounds.bouncy
          ? _soft(send, peak: -26, pitch: 1200)
          : _soft(send);
    }
  }

  // spec: arcade-sounds/incoming-message-notification-sound
  test('every theme sound ships for iOS (both targets) and Android', () {
    final project = File(
      'ios/Runner.xcodeproj/project.pbxproj',
    ).readAsStringSync();
    for (final sounds in ThemeSounds.values) {
      final receive = sounds.receive;
      if (receive == null) continue;
      final name = '${sounds.name}_recv';
      expect(
        File('android/app/src/main/res/raw/$name.wav').readAsBytesSync(),
        File(receive).readAsBytesSync(),
      );
      for (final target in ['Runner', 'NotificationService']) {
        expect(File('ios/$target/$name.caf').existsSync(), isTrue);
      }
      expect('$name.caf in Resources */,'.allMatches(project), hasLength(2));
    }
  });
}

void _soft(String asset, {double peak = -30, double pitch = 450}) {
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
