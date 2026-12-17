// spec: arcade-sounds/outgoing-message-send-sound
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';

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
  test(
    'the send sound is soft (peak <= -15 dBFS), short and quieter than receive',
    () {
      final (samples, rate) = _pcm(
        File('assets/sounds/send.wav').readAsBytesSync(),
      );
      int peakOf(Int16List s) => s.fold<int>(0, (m, v) => max(m, v.abs()));
      final dbfs = 20 * log(peakOf(samples) / 32768) / ln10;
      expect(dbfs, lessThanOrEqualTo(-15));
      expect(samples.length / rate, lessThan(0.2));

      final (recv, _) = _pcm(File('assets/sounds/recv.wav').readAsBytesSync());
      expect(peakOf(samples), lessThan(peakOf(recv)));
    },
  );
}
