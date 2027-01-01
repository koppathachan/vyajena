// desktop-macos-shell: the macOS two-pane shell, the withheld video-send
// affordance, the launch-at-login toggle, and the view-only invariant. These
// pump the real app over the fake core (test/support) with the platform forced
// to macOS, so group_gate takes the desktop path.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:vyajena/app/arcade/sketch.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/dm_screen.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/member_profile_screen.dart';
import 'package:vyajena/profile/profile_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';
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
        .setMockMethodCallHandler(const MethodChannel('vyajena/desktop'), null);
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

  // spec: app-shell/channels-tab
  desktopTest('the rail has Channels; a channel opens in the detail pane', (
    tester,
  ) async {
    final core = aliceWithEverything()
      ..channelList = const [
        ChannelInfo(
          chatId: -1,
          channelId: 'channel-1',
          name: 'music',
          joined: false,
          archived: false,
          unread: 0,
        ),
      ];
    await openHome(tester, core);
    await tap(
      tester,
      find.descendant(
        of: find.byKey(const Key('desktop-rail')),
        matching: find.text('Channels'),
      ),
    );
    final row = find.byKey(const ValueKey('channel--1'));
    await tap(tester, row);

    expect(find.byKey(const Key('channel-not-joined')), findsOneWidget);
    expect(row, findsOneWidget);
    expect(core.seenChannels, {-1});
  });

  // spec: desktop-macos-shell/video-send-affordance-withheld-on-desktop
  desktopTest('the desktop composer offers photo and saved stickers, no video or New', (
    tester,
  ) async {
    await openHome(tester, aliceWithEverything());
    await tap(tester, find.byKey(const ValueKey('chat-main')));

    // Open the attachment sheet from the composer.
    await tap(tester, find.byKey(const Key('attach-image')));

    // Text + image send stay; the capture-only affordances are withheld.
    expect(find.byKey(const Key('attach-photo')), findsOneWidget);
    expect(find.byKey(const Key('attach-video')), findsNothing);
    await tap(tester, find.byKey(const Key('attach-saved-sticker')));
    expect(find.byKey(const Key('sticker-tray')), findsOneWidget);
    expect(find.byKey(const Key('new-sticker')), findsNothing);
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

  // spec: desktop-macos-shell/contacts-open-in-the-detail-pane
  desktopTest('a contact opens in the detail pane, and Message opens the DM '
      'there too', (tester) async {
    await openHome(tester, aliceWithEverything());
    await tap(
      tester,
      find.descendant(
        of: find.byKey(const Key('desktop-rail')),
        matching: find.text('Contacts'),
      ),
    );
    await tap(tester, find.byKey(const ValueKey('contact-bob')));

    // The profile is in the detail pane, not a full-window route: the rail and
    // the contacts list stay, and the profile keeps a readable width.
    expect(find.byType(MemberProfileScreen), findsOneWidget);
    expect(find.byKey(const Key('desktop-rail')), findsOneWidget);
    expect(find.byKey(const ValueKey('contact-bob')), findsOneWidget);
    expect(
      tester.getSize(find.byType(MemberProfileScreen)).width,
      lessThanOrEqualTo(560),
    );

    await tap(tester, find.byKey(const ValueKey('message-bob')));
    expect(find.byType(DmScreen), findsOneWidget);
    expect(find.byType(MemberProfileScreen), findsNothing);
    expect(find.byKey(const Key('desktop-rail')), findsOneWidget);
    expect(find.byKey(const ValueKey('contact-bob')), findsOneWidget);
  });

  // spec: desktop-macos-shell/enter-sends-on-desktop
  desktopTest('Enter sends; Shift+Enter does not', (tester) async {
    final core = aliceWithEverything();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-main')));
    final composer = find.byKey(const Key('composer'));

    await tester.enterText(composer, 'two');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await settle(tester);
    expect(core.sent, isEmpty);

    await tester.enterText(composer, 'hi');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(core.sent, ['hi']);
    expect(tester.widget<TextField>(composer).controller?.text, isEmpty);
  });

  // spec: desktop-macos-shell/enter-sends-on-desktop
  testWidgets('on a phone Enter does not send', (tester) async {
    final core = FakeCoreService(storedUser: alice);
    await openApp(tester, core);
    await tester.enterText(find.byKey(const Key('composer')), 'hi');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(core.sent, isEmpty);
  });

  // spec: desktop-macos-shell/desktop-notifications
  desktopTest('a clicked notification opens its chat in the detail pane', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)
      ..groupChats = [
        const ChatSummary(
          chatId: 100,
          kind: ChatKindInfo.group(name: 'Work', closed: false),
          unread: 3,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ]
      ..groupMemberDevices = {100: []};
    final push = FakePush();
    await tester.pumpWidget(VyajenaApp(core: core, push: push));
    await core.open();
    await settle(tester);
    expect(find.byKey(const Key('desktop-detail-empty')), findsOneWidget);

    push.tap(100);
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsOneWidget);
    expect(find.byKey(const Key('desktop-rail')), findsOneWidget);
    expect(find.byKey(const ValueKey('chat-100')), findsOneWidget);
  });

  // spec: app-ui/calm-look
  desktopTest('under Calm the panes stand apart without a line', (
    tester,
  ) async {
    final core = aliceWithEverything();
    await tester.pumpWidget(
      VyajenaApp(
        core: core,
        themeStore: MemoryThemeModeStore(ThemeMode.light, AppTheme.calm),
      ),
    );
    await core.open();
    await settle(tester);
    final rail = tester.element(find.byKey(const Key('desktop-rail')));
    expect(
      NavigationRailTheme.of(rail).backgroundColor,
      ArcadeTokens.calmLight.calm!.row,
    );
    expect(DividerTheme.of(rail).color!.a, 0);
    expect(
      tester
          .widgetList<SketchVerticalDivider>(find.byType(SketchVerticalDivider))
          .last
          .width,
      24,
    );
  });
}
