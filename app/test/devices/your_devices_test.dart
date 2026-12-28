// app-ui: Your devices.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/time_text.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

/// Opens Alice's Your devices screen from the Profile tab. The fake's
/// [FakeCoreService.deviceId] returns `ab12` for a registered device, so the
/// device in use is `ab12`.
Future<FakeCoreService> openYourDevices(
  WidgetTester tester, [
  List<OwnDeviceView>? devices,
  void Function(FakeCoreService phone)? prepare,
]) async {
  final phone = FakeCoreService(storedUser: alice)
    ..memberDevices = const [
      MemberDevice(user: alice, device: 'ab12'),
      MemberDevice(user: alice, device: 'cd34ef5678'),
      MemberDevice(user: bob, device: 'bb00ff11'),
    ]
    ..ownDeviceList =
        devices ??
        const [
          OwnDeviceView(device: 'ab12', thisDevice: true, paused: false),
          OwnDeviceView(device: 'cd34ef5678', thisDevice: false, paused: false),
        ];
  prepare?.call(phone);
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

  // spec: app-ui/your-devices
  testWidgets('names, the day last seen and "Paused"; a device this one does '
      'not know the name of shows its short id', (tester) async {
    final year = DateTime.now().year;
    final phone = await openYourDevices(tester, [
      const OwnDeviceView(
        device: 'ab12',
        name: 'iPhone',
        thisDevice: true,
        paused: false,
      ),
      OwnDeviceView(
        device: 'cd34ef5678',
        name: 'iPad',
        thisDevice: false,
        paused: true,
        lastSeenAtMs: DateTime(year - 1, 12, 2, 9).millisecondsSinceEpoch,
      ),
      OwnDeviceView(
        device: 'ee99887766',
        thisDevice: false,
        paused: false,
        lastSeenAtMs: DateTime.now().millisecondsSinceEpoch,
      ),
    ]);
    expect(phone.calls, contains('refreshOwnDevices'));
    Finder inRow(String device, String text) => find.descendant(
      of: find.byKey(Key('device-$device')),
      matching: find.text(text),
    );
    expect(inRow('ab12', 'iPhone'), findsOneWidget);
    expect(inRow('ab12', 'This device'), findsOneWidget);
    expect(
      inRow('cd34ef5678', 'Last seen 2 December ${year - 1}'),
      findsOneWidget,
    );
    expect(inRow('cd34ef5678', 'Paused'), findsOneWidget);
    expect(inRow('ee99887766', 'ee998877'), findsOneWidget);
    expect(inRow('ee99887766', 'Last seen today'), findsOneWidget);
    expect(inRow('ee99887766', 'Paused'), findsNothing);
  });

  // spec: app-ui/your-devices
  test(
    'the day a device was last seen names its year only in another year',
    () {
      final now = DateTime(2026, 12, 29);
      int at(int year, int month, int day) =>
          DateTime(year, month, day, 12).millisecondsSinceEpoch;
      expect(seenDayText(at(2026, 12, 2), now: now), '2 December');
      expect(seenDayText(at(2025, 12, 2), now: now), '2 December 2025');
      expect(seenDayText(at(2026, 12, 28), now: now), 'yesterday');
      expect(seenDayText(null, now: now), isNull);
    },
  );

  // spec: app-ui/your-devices
  testWidgets('Offline: the last list shows, and renaming the device in use '
      'works at once', (tester) async {
    final phone = await openYourDevices(tester, null, (phone) {
      phone.fails['refreshOwnDevices'] = const CoreError(
        kind: CoreErrorKind.offline,
        message: 'offline',
      );
    });
    expect(find.byKey(const Key('device-ab12')), findsOneWidget);
    expect(find.byKey(const Key('device-cd34ef5678')), findsOneWidget);
    expect(find.byType(SnackBar), findsNothing);
    expect(find.byKey(const Key('rename-cd34ef5678')), findsNothing);

    await tap(tester, find.byKey(const Key('rename-ab12')));
    await tester.enterText(
      find.byKey(const Key('rename-device-field')),
      ' Work phone ',
    );
    await settle(tester);
    await tap(tester, find.byKey(const Key('rename-device-save')));
    expect(phone.args['renameDevice'], ['ab12', 'Work phone']);
    expect(find.text('Work phone'), findsOneWidget);
  });

  // spec: app-ui/your-devices
  testWidgets('a name the core refuses is said, and the old one stays', (
    tester,
  ) async {
    final phone = await openYourDevices(tester);
    phone.fails['renameDevice'] = const CoreError(
      kind: CoreErrorKind.invalidDeviceName,
      message: 'too long',
    );
    await tap(tester, find.byKey(const Key('rename-ab12')));
    await tester.enterText(
      find.byKey(const Key('rename-device-field')),
      'x' * 80,
    );
    await settle(tester);
    await tap(tester, find.byKey(const Key('rename-device-save')));
    expect(
      find.text('That name cannot be used. Try a shorter one.'),
      findsOneWidget,
    );
    expect(find.text('ab12'), findsOneWidget);
  });

  // spec: read-state-sync/device-names-stay-between-a-user-s-own-devices
  testWidgets('a name another own device passed on shows without reopening', (
    tester,
  ) async {
    final phone = await openYourDevices(tester);
    phone.ownDeviceList = const [
      OwnDeviceView(device: 'ab12', thisDevice: true, paused: false),
      OwnDeviceView(
        device: 'cd34ef5678',
        name: 'Kitchen',
        thisDevice: false,
        paused: false,
      ),
    ];
    phone.emit(const CoreEvent.deviceNamesChanged());
    await settle(tester);
    expect(find.text('Kitchen'), findsOneWidget);
  });
}
