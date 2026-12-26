// app-ui: A sticker does not open on a tap; pet-reactions: Double tap to react.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import 'double_tap_test.dart' show ReactingCore, doubleTap;

void main() {
  late ReactingCore core;
  final bubble = find.byKey(const Key('image-bubble'));

  Future<void> receive(WidgetTester tester) async {
    core = ReactingCore();
    await openApp(tester, core);
    core.receiveSticker(akira);
    await settle(tester);
    // The first tap downloads it.
    await tester.tap(bubble);
    await tester.pump(const Duration(seconds: 1));
    await settle(tester);
  }

  // spec: app-ui/a-sticker-does-not-open-on-a-tap
  testWidgets('a tap on a downloaded sticker opens nothing', (tester) async {
    await receive(tester);
    await tester.tap(bubble, warnIfMissed: false);
    await settle(tester);
    expect(find.byType(ImageViewer), findsNothing);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('a double tap on a sticker adds the heart', (tester) async {
    await receive(tester);
    await tester.pump(const Duration(seconds: 1));
    await doubleTap(tester, bubble);
    expect(core.reacted, [ReactionPose.heart]);
    expect(find.byType(ImageViewer), findsNothing);
  });

  // spec: app-ui/a-sticker-does-not-open-on-a-tap
  testWidgets('full screen is in the long-press menu', (tester) async {
    await receive(tester);
    await tester.longPress(bubble);
    await settle(tester);
    await tester.tap(find.byKey(const Key('view-sticker')));
    await settle(tester);
    expect(find.byType(ImageViewer), findsOneWidget);
  });
}
