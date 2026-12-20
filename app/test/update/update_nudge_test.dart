// spec: app-ui/update-nudge
// The two update-nudge UI states on the fake core: a blocking "please update"
// screen below the minimum (and no connect), a dismissible banner below the
// latest, and nothing when up to date. Plus the store link is a client
// constant, never a server URL.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/chat_screen.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/update/must_update_screen.dart';
import 'package:vyajena/update/store_links.dart';
import 'package:vyajena/update/update_banner.dart';

import '../chat/dms_test.dart' show aliceInGroup;
import '../support/app.dart';
import '../support/fake_core_service.dart';

final mustUpdate = find.byKey(const Key('must-update-screen'));
final banner = find.byKey(const Key('update-banner'));

void main() {
  // spec: app-ui/update-nudge
  testWidgets('below the minimum shows the blocking screen and does not connect', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.3.0'
      ..advisory = const UpdateAdvisory(
        latestAppVersion: '1.6.0',
        minAppVersion: '1.4.0',
        displayName: '',
      );
    await openHome(tester, core);

    expect(mustUpdate, findsOneWidget);
    expect(core.updateStatus.value, UpdateStatus.mustUpdate);
    // Short-circuits Connect: the advisory was read, but the engine was never
    // started on this server.
    expect(core.advisoryChecks, greaterThan(0));
    expect(core.calls, isNot(contains('start')));
    expect(core.running, isFalse);
  });

  // spec: app-ui/update-nudge
  // spec: wire-transport/minimum-app-version-is-enforced
  testWidgets('the server refusing the app mid-session shows the blocking '
      'screen and stops the core', (tester) async {
    final core = aliceInGroup()..appVersion = '1.5.0';
    await openHome(tester, core);
    expect(mustUpdate, findsNothing);
    expect(core.running, isTrue);

    core.emit(const CoreEvent.updateRequired(minAppVersion: '1.6.0'));
    await tester.pumpAndSettle();

    expect(mustUpdate, findsOneWidget);
    expect(core.updateStatus.value, UpdateStatus.mustUpdate);
    expect(core.running, isFalse);
  });

  // spec: app-ui/update-nudge
  testWidgets('the refusal covers an open chat, and Retry returns to it', (
    tester,
  ) async {
    final core = aliceInGroup()..appVersion = '1.5.0';
    await openHome(tester, core);
    await enterGroup(tester);
    expect(find.byType(ChatScreen), findsOneWidget);

    core.emit(const CoreEvent.updateRequired(minAppVersion: '1.6.0'));
    await tester.pumpAndSettle();

    expect(mustUpdate, findsOneWidget);
    expect(find.byType(ChatScreen), findsNothing);
    expect(core.running, isFalse);

    core.advisory = const UpdateAdvisory(
      latestAppVersion: '1.5.0',
      minAppVersion: '1.0.0',
      displayName: '',
    );
    await tap(tester, find.byKey(const Key('must-update-retry')));

    expect(mustUpdate, findsNothing);
    expect(find.byType(ChatScreen), findsOneWidget);
  });

  // spec: app-ui/update-nudge
  testWidgets('below the latest shows a dismissible banner and connects', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.5.0'
      ..advisory = const UpdateAdvisory(
        latestAppVersion: '1.6.0',
        minAppVersion: '1.4.0',
        displayName: '',
      );
    await openHome(tester, core);

    expect(banner, findsOneWidget);
    expect(mustUpdate, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.updateAvailable);
    // The banner is soft: the app still connects.
    expect(core.calls, contains('start'));

    // Dismiss hides it for the session.
    await tap(tester, find.byKey(const Key('update-banner-dismiss')));
    expect(banner, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.none);
  });

  // spec: app-ui/update-nudge
  testWidgets('up to date shows no nudge and connects', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.6.0'
      ..advisory = const UpdateAdvisory(
        latestAppVersion: '1.6.0',
        minAppVersion: '1.4.0',
        displayName: '',
      );
    await openHome(tester, core);

    expect(banner, findsNothing);
    expect(mustUpdate, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.none);
    expect(core.calls, contains('start'));
  });

  // spec: app-ui/update-nudge
  testWidgets('an unparseable advisory is ignored (fail-open) and connects', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.0.0'
      ..advisory = const UpdateAdvisory(
        latestAppVersion: '',
        minAppVersion: 'newest',
        displayName: '',
      );
    await openHome(tester, core);

    expect(mustUpdate, findsNothing);
    expect(banner, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.none);
    expect(core.calls, contains('start'));
  });

  // spec: app-ui/update-nudge
  testWidgets('a GetServerInfo failure is treated as no advisory (fail-open)', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.0.0'
      ..advisoryFails = Exception('offline');
    await openHome(tester, core);

    expect(mustUpdate, findsNothing);
    expect(banner, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.none);
    // Fail-open must not keep the chat offline: the engine still starts.
    expect(core.calls, contains('start'));
  });

  // spec: app-ui/update-nudge
  testWidgets('the blocking screen Retry re-reads the advisory and connects', (tester) async {
    final core = aliceInGroup()
      ..appVersion = '1.3.0'
      ..advisory = const UpdateAdvisory(
        latestAppVersion: '1.6.0',
        minAppVersion: '1.4.0',
        displayName: '',
      );
    await openHome(tester, core);
    expect(mustUpdate, findsOneWidget);
    expect(core.calls, isNot(contains('start')));

    // The operator lowered the minimum (or the user is now above it): retry.
    core.advisory = const UpdateAdvisory(
      latestAppVersion: '1.6.0',
      minAppVersion: '1.0.0',
      displayName: '',
    );
    await tap(tester, find.byKey(const Key('must-update-retry')));

    expect(mustUpdate, findsNothing);
    expect(core.updateStatus.value, UpdateStatus.updateAvailable);
    expect(core.calls, contains('start'));
  });

  // spec: app-ui/update-link-is-a-client-constant
  testWidgets('the banner Update opens the client store constant, not a server URL', (
    tester,
  ) async {
    final opened = <String>[];
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: UpdateBanner(
            onDismiss: () {},
            opener: (url) async {
              opened.add(url);
              return true;
            },
          ),
        ),
      ),
    );
    await tester.tap(find.text('Update'));
    await tester.pump();

    expect(opened, [storeUrl()]);
    // The Play Store URL is built from the app's own application id.
    expect(opened.single, contains('com.purplechaamba.vyajena'));
  });

  // spec: app-ui/update-link-is-a-client-constant
  testWidgets('the blocking screen Update opens the client store constant', (tester) async {
    final opened = <String>[];
    final core = FakeCoreService(
      storedUser: const UserRef(username: 'alice', serverId: 'chat'),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: MustUpdateScreen(
          core: core,
          opener: (url) async {
            opened.add(url);
            return true;
          },
        ),
      ),
    );
    await tester.tap(find.byKey(const Key('must-update-open-store')));
    await tester.pump();

    expect(opened, [storeUrl()]);
  });

  // spec: app-ui/update-link-is-a-client-constant
  test('the store URL is platform-selected and derived, never from the server', () {
    expect(
      storeUrl(platform: TargetPlatform.android),
      'https://play.google.com/store/apps/details?id=com.purplechaamba.vyajena',
    );
    // iOS lands on the App Store (a product id, or a search until the owner
    // supplies the numeric id); it is an apple.com URL, never a server field.
    expect(storeUrl(platform: TargetPlatform.iOS), startsWith('https://apps.apple.com/'));
  });
}
