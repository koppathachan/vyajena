// A fake [PhoneGallery] for widget tests: remembers what was saved.
import 'dart:typed_data';

import 'package:vyajena/chat/gallery.dart';

class FakeGallery extends PhoneGallery {
  FakeGallery({this.allowed = true, this.camera = false, this.failure});

  /// What the user answers when the phone asks.
  bool allowed;

  /// The setting "Save camera photos and videos".
  bool camera;

  /// Thrown by every save when set.
  Exception? failure;

  final List<({Uint8List bytes, bool png})> images = [];
  final List<String> videos = [];

  /// How many times the phone asked, by itself or before a save.
  int asked = 0;
  int settingsOpened = 0;

  @override
  Future<bool> ask() async {
    asked++;
    return allowed;
  }

  Future<void> _check() async {
    if (!await ask()) throw const GalleryDenied();
    if (failure case final failure?) throw failure;
  }

  @override
  Future<void> saveImage(Uint8List bytes, {required bool png}) async {
    await _check();
    images.add((bytes: bytes, png: png));
  }

  @override
  Future<void> saveVideo(String path) async {
    await _check();
    videos.add(path);
  }

  @override
  Future<void> openSettings() async => settingsOpened++;

  @override
  Future<bool> savesCamera() async => camera;

  @override
  Future<void> setSavesCamera(bool on) async => camera = on;
}
