// app-ui: Your devices.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

/// Opens Alice's Your devices screen from the Profile tab. The fake's
/// [FakeCoreService.deviceId] returns `ab12` for a registered device, so the
/// device in use is `ab12`.
Future<FakeCoreService> openYourDevices(WidgetTester tester) async {
  final phone = FakeCoreService(storedUser: alice)
    ..memberDevices = const [
      MemberDevice(user: alice, device: 'ab12'),
      MemberDevice(user: alice, device: 'cd34ef5678'),
      MemberDevice(user: bob, device: 'bb00ff11'),
    ];
  tall(tester);
  await openHome(tester, phone);
  await openProfileTab(tester);
  await tap(tester, find.byKey(const Key('settings-your-devices')));
  return phone;
}

void main() {
  // spec: app-ui/your-devices
  testWidgets('lists only Alice\'s own devices and marks the one in use', (
    tester,
  ) async {
    await openYourDevices(tester);

    // Both of Alice's devices, by their short hex; not Bob's.
    expect(find.byKey(const Key('device-ab12')), findsOneWidget);
    expect(find.byKey(const Key('device-cd34ef5678')), findsOneWidget);
    expect(find.byKey(const Key('device-bb00ff11')), findsNothing);
    expect(find.text('cd34ef56'), findsOneWidget);

    // The device in use is marked.
    expect(find.text('This device'), findsOneWidget);
  });

  // spec: app-ui/your-devices
  testWidgets('the device in use offers no Revoke, the other does', (
    tester,
  ) async {
    await openYourDevices(tester);

    // No revoke for the current device; a revoke for the other.
    expect(find.byKey(const Key('revoke-ab12')), findsNothing);
    expect(find.byKey(const Key('revoke-cd34ef5678')), findsOneWidget);
  });

  // spec: app-ui/your-devices
  testWidgets('Revoke confirms, calls the core with the hex, and refreshes', (
    tester,
  ) async {
    final phone = await openYourDevices(tester);

    await tap(tester, find.byKey(const Key('revoke-cd34ef5678')));
    // The confirmation dialog, then confirm.
    expect(find.text('Revoke this device?'), findsOneWidget);
    await tap(tester, find.byKey(const Key('revoke-confirm')));

    // The core was asked to revoke that exact device.
    expect(phone.calls, contains('revokeDevice'));
    expect(phone.args['revokeDevice'], 'cd34ef5678');
    // The list reloaded: the revoked device is gone, the current one stays.
    expect(find.byKey(const Key('device-cd34ef5678')), findsNothing);
    expect(find.byKey(const Key('device-ab12')), findsOneWidget);
  });

  // spec: app-ui/your-devices
  testWidgets('Cancel leaves the device and never calls the core', (
    tester,
  ) async {
    final phone = await openYourDevices(tester);

    await tap(tester, find.byKey(const Key('revoke-cd34ef5678')));
    await tap(tester, find.byKey(const Key('revoke-cancel')));

    expect(phone.calls, isNot(contains('revokeDevice')));
    expect(find.byKey(const Key('device-cd34ef5678')), findsOneWidget);
  });

  // spec: app-ui/your-devices
  testWidgets('a failed revoke shows a snack bar and keeps the device', (
    tester,
  ) async {
    final phone = await openYourDevices(tester);
    phone.fails['revokeDevice'] = const CoreError(
      kind: CoreErrorKind.offline,
      message: 'offline',
    );

    await tap(tester, find.byKey(const Key('revoke-cd34ef5678')));
    await tap(tester, find.byKey(const Key('revoke-confirm')));

    expect(find.text('Not connected to the server right now.'), findsOneWidget);
    expect(find.byKey(const Key('device-cd34ef5678')), findsOneWidget);
  });
}
