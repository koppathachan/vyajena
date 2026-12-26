import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/errors.dart';

void main() {
  // spec: video-messages/a-video-this-phone-cannot-read
  test('an unreadable video is said in words', () {
    const message = "This phone can't read this kind of video.";
    expect(
      errorText(PlatformException(code: 'unsupportedVideo', message: message)),
      message,
    );
  });
}
