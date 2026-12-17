// spec: arcade-sounds/outgoing-message-send-sound
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/send_sound.dart';

/// A voice that records loads and replays instead of touching the audio stack.
class FakeVoice implements SoundVoice {
  FakeVoice({this.failLoad = false});

  final bool failLoad;
  String? asset;
  int replays = 0;
  bool disposed = false;

  @override
  Future<void> load(String asset) async {
    if (failLoad) throw StateError('no audio');
    this.asset = asset;
  }

  @override
  Future<void> replay() async => replays++;

  @override
  Future<void> dispose() async => disposed = true;
}

void main() {
  test('quick sends in a row each replay a different voice', () async {
    final voices = <FakeVoice>[];
    final sound = DeviceSendSound(
      voice: () {
        final v = FakeVoice();
        voices.add(v);
        return v;
      },
    );
    await sound.loaded;
    expect(voices, hasLength(3));
    expect(voices.map((v) => v.asset).toSet(), {'assets/sounds/send.wav'});

    sound.playSend();
    sound.playSend();
    sound.playSend();
    await Future<void>.delayed(Duration.zero);
    expect(voices.map((v) => v.replays), [1, 1, 1]);

    sound.playSend();
    await Future<void>.delayed(Duration.zero);
    expect(voices.map((v) => v.replays), [2, 1, 1]);
  });

  test(
    'a voice that failed to load stays silent and the rest still play',
    () async {
      var made = 0;
      final voices = <FakeVoice>[];
      final sound = DeviceSendSound(
        asset: 'assets/sounds/recv.wav',
        voices: 2,
        voice: () {
          final v = FakeVoice(failLoad: made++ == 0);
          voices.add(v);
          return v;
        },
      );
      await sound.loaded;
      for (var i = 0; i < 4; i++) {
        sound.playSend();
      }
      await Future<void>.delayed(Duration.zero);
      expect(voices.map((v) => v.replays), [0, 2]);

      await sound.dispose();
      expect(voices.every((v) => v.disposed), isTrue);
    },
  );
}
