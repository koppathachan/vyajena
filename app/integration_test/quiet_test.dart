// The app on a simulator or emulator against a real temp server where a device is
// quiet after seconds (change `quiet-devices-self-rejoin` task 7.7). Run it with
// `integration_test/run.sh <device> quiet`: the devices of the admin, Carol and
// Dan are on the host (`bridge/tests/app_peer_quiet.rs`). This app is Bob's phone.
//
// Bob renames his phone offline and stays away until it is paused; it comes back
// with nobody online, sends what it held and still shows the old messages. Then he
// sees that the admin turned the return setting off, and, made a server admin,
// nudges Carol's quiet phone and evicts it.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'support.dart';

/// Longer than the server's `inactivity_timeout` for this scenario (20 s) and the
/// members' time to pause the phone; the others are offline by then, for 17 s.
const away = Duration(seconds: 34);

Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 10; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> back(WidgetTester tester) async {
  await tester.pageBack();
  await settle(tester);
}

/// A tap whose screen or menu has finished sliding in before the next one.
Future<void> open(WidgetTester tester, Finder finder) async {
  await tap(tester, finder);
  await settle(tester);
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // spec: self-rejoin/a-device-returns-without-help
  // spec: app-ui/your-devices
  // spec: app-ui/return-setting-in-group-info
  // spec: device-pause/nudge-a-quiet-device
  // spec: device-pause/evict-a-device
  testWidgets('Bob\'s phone is paused while away, comes back with nobody\'s '
      'help, and evicts a quiet phone', (tester) async {
    final core = await joinFresh(tester);
    await waitFor(tester, find.text('before'));
    await core.stop();
    final leftAt = DateTime.now();

    await tester.enterText(find.byKey(const Key('composer')), 'I am back');
    await tap(tester, find.byTooltip('Send'));
    await waitFor(tester, statusOf('I am back', '⏳'));
    await back(tester);
    await tap(tester, find.byKey(const Key('tab-profile')));
    await waitFor(tester, find.byKey(const Key('profile-list')));
    final devices = find.byKey(const Key('settings-your-devices'));
    await tester.scrollUntilVisible(
      devices,
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await tester.ensureVisible(devices);
    await tester.pump(const Duration(milliseconds: 300));
    await open(tester, devices);
    final device = await core.deviceId();
    await open(tester, find.byKey(Key('rename-$device')));
    final field = find.byKey(const Key('rename-device-field'));
    await waitFor(tester, field);
    await tester.enterText(field, 'Kitchen phone');
    await tester.pump(const Duration(milliseconds: 300));
    await tap(tester, find.byKey(const Key('rename-device-save')));
    await waitFor(tester, find.text('Kitchen phone'));
    await settle(tester);
    await back(tester);
    final left = away - DateTime.now().difference(leftAt);
    if (left > Duration.zero) await Future<void>.delayed(left);

    await core.start();
    await tap(tester, find.byKey(const Key('tab-chats')));
    await open(tester, find.text('#lobby'));
    await waitFor(tester, statusOf('I am back', '✓'));
    expect(find.text('before'), findsOneWidget);
    expect(find.text('while away'), findsNothing);
    expect(find.byKey(const Key('out-of-sync')), findsNothing);
    await waitFor(tester, find.text('you are an admin now'));

    // The core reads its role and lists the quiet devices on each connect.
    await core.stop();
    await core.start();
    await waitFor(tester, find.byTooltip('Connected'));
    await open(tester, find.byTooltip('Menu'));
    await open(tester, find.byKey(const Key('group-info')));
    await waitFor(
      tester,
      find.text('Let paused devices return by themselves: Off'),
    );
    expect(find.byKey(const ValueKey('info-member-carol')), findsOneWidget);
    expect(find.text('Away'), findsOneWidget);
    await back(tester);
    await back(tester);

    await tap(tester, find.byKey(const Key('tab-contacts')));
    await waitFor(tester, find.text('1 device is quiet'));
    await open(tester, find.byKey(const Key('contacts-quiet-devices')));
    await waitFor(
      tester,
      find.text('carol: 1 of 1 device quiet, last seen today'),
    );
    await tap(tester, find.text('Nudge'));
    await waitFor(tester, find.textContaining('it takes no notifications'));
    await open(tester, find.text('Evict'));
    expect(find.textContaining('carol needs a new invite'), findsOneWidget);
    await tap(tester, find.byKey(const Key('evict-confirm')));
    await waitFor(tester, find.text('No device is quiet.'));

    await core.stop();
  });
}
