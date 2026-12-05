// desktop-macos-shell: the macOS two-pane shell, the withheld video-send
// affordance, the launch-at-login toggle, and the view-only invariant. These
// pump the real app over the fake core (test/support) with the platform forced
// to macOS, so group_gate takes the desktop path.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:vyajena/profile/profile_screen.dart';

import '../support/app.dart';
import 'app_shell_test.dart' show aliceWithEverything;

/// A widget test that runs with the platform forced to macOS. The override must
/// be cleared before the body returns (the framework's end-of-test invariant
/// check runs before `tearDown`), so it is reset in a `finally`.
void desktopTest(String name, Future<void> Function(WidgetTester) body) {
  testWidgets(name, (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await body(tester);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });
}

void main() {
  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
          const MethodChannel('vyajena/desktop'),
          null,
        );
  });

  // spec: desktop-macos-shell/two-pane-desktop-layout
  desktopTest('the desktop shows a two-pane shell, not the 3-tab bottom nav', (
    tester,
  ) async {
    await openHome(tester, aliceWithEverything());

    // The desktop rail replaces the phone's bottom navigation.
    expect(find.byKey(const Key('desktop-rail')), findsOneWidget);
    expect(find.byKey(const Key('bottom-nav')), findsNothing);
    // The detail pane starts empty until a chat is picked.
    expect(find.byKey(const Key('desktop-detail-empty')), findsOneWidget);
  });

  // spec: desktop-macos-shell/two-pane-desktop-layout
  desktopTest('selecting a chat opens it in the detail pane while the list '
      'stays visible', (tester) async {
    await openHome(tester, aliceWithEverything());

    // Click the lobby row in the list pane.
    await tap(tester, find.byKey(const ValueKey('chat-main')));

    // The conversation opens in the detail pane (its composer is present)…
    expect(find.byKey(const Key('composer')), findsOneWidget);
    // …and the list pane stays visible (the row and rail are still there) — no
    // full-screen push.
    expect(find.byKey(const ValueKey('chat-main')), findsOneWidget);
    expect(find.byKey(const Key('desktop-rail')), findsOneWidget);
    expect(find.byKey(const Key('desktop-detail-empty')), findsNothing);
  });

  // spec: desktop-macos-shell/video-send-affordance-withheld-on-desktop
  desktopTest('the desktop composer offers photo but no video or sticker', (
    tester,
  ) async {
    await openHome(tester, aliceWithEverything());
    await tap(tester, find.byKey(const ValueKey('chat-main')));

    // Open the attachment sheet from the composer.
    await tap(tester, find.byKey(const Key('attach-image')));

    // Text + image send stay; the capture-only affordances are withheld.
    expect(find.byKey(const Key('attach-photo')), findsOneWidget);
    expect(find.byKey(const Key('attach-video')), findsNothing);
    expect(find.byKey(const Key('attach-sticker')), findsNothing);
  });

  // spec: desktop-macos-shell/menu-bar-presence-and-launch-at-login
  desktopTest('the Profile settings offer a launch-at-login toggle', (
    tester,
  ) async {
    // The native side (SMAppService) stands in for a supported, off state.
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(const MethodChannel('vyajena/desktop'), (
          call,
        ) async {
          switch (call.method) {
            case 'launchAtLoginSupported':
              return true;
            case 'launchAtLogin':
              return false;
            case 'setLaunchAtLogin':
              return true;
          }
          return null;
        });

    await openHome(tester, aliceWithEverything());
    // The Profile rail destination is the desktop settings surface.
    await tap(
      tester,
      find.descendant(
        of: find.byKey(const Key('desktop-rail')),
        matching: find.text('Profile'),
      ),
    );
    expect(find.byType(ProfileScreen), findsOneWidget);

    // The settings list is lazy and the toggle sits below the fold in the
    // 340-wide list pane, so scroll the Profile list until it is laid out.
    final toggle = find.byKey(const Key('launch-at-login'));
    await tester.scrollUntilVisible(
      toggle,
      200,
      scrollable: find
          .descendant(
            of: find.byType(ProfileScreen),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await settle(tester);
    expect(toggle, findsOneWidget);
    // It is enabled (the native side reported support).
    expect(tester.widget<SwitchListTile>(toggle).onChanged, isNotNull);
  });
}
