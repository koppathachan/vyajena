// app-ui: Save a photo or video; Save camera photos and videos (change
// `save-resend-media`). The phone's gallery, which the app only ever adds to:
// the native side (PhotoKit on iOS, MediaStore on Android) asks for the narrowest permission, and only when something is saved.
//
// This is the one file that hands decrypted media out of the app, and only when
// the user taps Save or, for what the camera just took, has turned the setting
// on. Widget tests give the screens a fake through [GalleryScope].
import 'package:flutter/services.dart';
import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../app/platform.dart';

/// What the long-press sheet and the full-screen viewer call saving.
const saveToGalleryLabel = 'Save to gallery';

/// What saving a video sticker is called: the gallery gets its first frame.
const saveStillLabel = 'Save as a still picture';

/// Confirms a saved photo or video.
const savedToGalleryText = 'Saved to gallery';

/// Confirms a saved video sticker.
const savedStillText = 'Saved to gallery as a still picture';

/// Says the user refused, next to a button that opens the phone's settings.
const galleryDeniedText = 'Allow photo access in Settings to save';

/// Says saving failed for any other reason.
const galleryFailedText = 'Could not save to the gallery';

/// The user refused to let the app add to the gallery.
class GalleryDenied implements Exception {
  const GalleryDenied();
}

/// The phone's gallery, write only, replaceable in tests.
abstract class PhoneGallery {
  const PhoneGallery();

  /// Asks to add to the gallery, if the phone has not asked yet; whether the
  /// app may.
  Future<bool> ask();

  /// Adds a picture file ([png], else a JPEG), asking first when needed.
  /// Throws [GalleryDenied] when the user refused.
  Future<void> saveImage(Uint8List bytes, {required bool png});

  /// Adds the clip in the file at [path], which stays where it is. Throws like
  /// [saveImage].
  Future<void> saveVideo(String path);

  /// Opens the app's page in the phone's settings.
  Future<void> openSettings();

  /// Whether what the chat's camera takes is saved too.
  Future<bool> savesCamera();

  /// Keeps the user's choice for [savesCamera], on this device only.
  Future<void> setSavesCamera(bool on);
}

/// The iOS and Android galleries.
class DevicePhoneGallery extends PhoneGallery {
  const DevicePhoneGallery();

  static const _channel = MethodChannel('chat.vyajena/gallery');
  static const _cameraKey = 'save-camera-media';

  @override
  Future<bool> ask() async => await _channel.invokeMethod<bool>('ask') ?? false;

  @override
  Future<void> saveImage(Uint8List bytes, {required bool png}) =>
      _save('saveImage', {'bytes': bytes, 'png': png});

  @override
  Future<void> saveVideo(String path) => _save('saveVideo', {'path': path});

  Future<void> _save(String method, Map<String, Object> args) async {
    try {
      await _channel.invokeMethod<void>(method, args);
    } on PlatformException catch (error) {
      if (error.code == 'denied') throw const GalleryDenied();
      rethrow;
    }
  }

  @override
  Future<void> openSettings() => _channel.invokeMethod<void>('openSettings');

  @override
  Future<bool> savesCamera() async {
    try {
      return (await SharedPreferences.getInstance()).getBool(_cameraKey) ??
          false;
    } catch (_) {
      return false;
    }
  }

  @override
  Future<void> setSavesCamera(bool on) async =>
      (await SharedPreferences.getInstance()).setBool(_cameraKey, on);
}

/// Runs [save] and says how it went over [messenger].
Future<void> saveAndTell(
  ScaffoldMessengerState messenger,
  PhoneGallery gallery,
  Future<void> Function() save, {
  String saved = savedToGalleryText,
}) async {
  try {
    await save();
    messenger
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(saved)));
  } on GalleryDenied {
    tellDenied(messenger, gallery);
  } on PlatformException {
    messenger
      ..hideCurrentSnackBar()
      ..showSnackBar(const SnackBar(content: Text(galleryFailedText)));
  }
}

/// Says the permission is missing, with a button to the phone's settings.
void tellDenied(ScaffoldMessengerState messenger, PhoneGallery gallery) =>
    messenger
      ..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(
          content: const Text(galleryDeniedText),
          action: SnackBarAction(
            label: 'Settings',
            onPressed: gallery.openSettings,
          ),
        ),
      );

/// The Forward and Save buttons at the top of a full-screen viewer; a missing
/// callback leaves its button out.
List<Widget> mediaActions(
  BuildContext context, {
  void Function(BuildContext context)? onForward,
  void Function(BuildContext context)? onSave,
}) => [
  if (onForward != null)
    IconButton(
      key: const Key('viewer-forward'),
      tooltip: 'Forward',
      icon: const Icon(Icons.forward),
      onPressed: () => onForward(context),
    ),
  if (onSave != null)
    IconButton(
      key: const Key('viewer-save'),
      tooltip: saveToGalleryLabel,
      icon: const Icon(Icons.save_alt),
      onPressed: () => onSave(context),
    ),
];

/// Offers a [PhoneGallery] to every screen below it.
class GalleryScope extends InheritedWidget {
  const GalleryScope({super.key, required this.gallery, required super.child});

  final PhoneGallery gallery;

  /// The gallery in scope, or null where there is none: the Mac.
  static PhoneGallery? of(BuildContext context) => isDesktop
      ? null
      : context.dependOnInheritedWidgetOfExactType<GalleryScope>()?.gallery;

  @override
  bool updateShouldNotify(GalleryScope old) => gallery != old.gallery;
}

/// The profile's "Save camera photos and videos" switch (app-ui: Save camera
/// photos and videos). Draws nothing where there is no gallery.
class SaveCameraSetting extends StatefulWidget {
  const SaveCameraSetting({super.key});

  @override
  State<SaveCameraSetting> createState() => _SaveCameraSettingState();
}

class _SaveCameraSettingState extends State<SaveCameraSetting> {
  PhoneGallery? _gallery;
  bool _on = false;
  bool _busy = true;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final gallery = GalleryScope.of(context);
    if (gallery == _gallery) return;
    _gallery = gallery;
    if (gallery != null) _load(gallery);
  }

  Future<void> _load(PhoneGallery gallery) async {
    final on = await gallery.savesCamera();
    if (mounted) {
      setState(() {
        _on = on;
        _busy = false;
      });
    }
  }

  Future<void> _set(PhoneGallery gallery, bool on) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _busy = true);
    try {
      if (on && !await gallery.ask()) {
        tellDenied(messenger, gallery);
      } else {
        await gallery.setSavesCamera(on);
      }
    } on PlatformException {
      messenger.showSnackBar(const SnackBar(content: Text(galleryFailedText)));
    } finally {
      await _load(gallery);
    }
  }

  @override
  Widget build(BuildContext context) {
    final gallery = _gallery;
    if (gallery == null) return const SizedBox.shrink();
    return SwitchListTile(
      key: const Key('save-camera-media'),
      contentPadding: EdgeInsets.zero,
      secondary: const Icon(Icons.save_alt),
      title: const Text('Save camera photos and videos'),
      subtitle: const Text(
        'What you take in a chat also goes to your gallery, outside the '
        'encrypted app. Your phone may back it up.',
      ),
      value: _on,
      onChanged: _busy ? null : (on) => _set(gallery, on),
    );
  }
}
