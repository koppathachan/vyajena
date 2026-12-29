// device-pause: Quiet devices list; Nudge a quiet device; Evict a device (change
// `quiet-devices-self-rejoin`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/admin/quiet_devices_screen.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final _lastYear = DateTime.now().year - 1;
final _december = DateTime(_lastYear, 12, 2, 9).millisecondsSinceEpoch;
final _november = DateTime(_lastYear, 11, 20, 9).millisecondsSinceEpoch;

QuietUserView quiet(
  UserRef user, {
  int devices = 3,
  List<QuietDeviceView>? list,
}) {
  final quiet =
      list ??
      [
        QuietDeviceView(
          device: '${user.username}-1',
          lastSeenAtMs: _december,
          holdsGroupsBack: false,
        ),
      ];
  return QuietUserView(
    user: user,
    deviceCount: devices,
    quietCount: quiet.length,
    devices: quiet,
  );
}

FakeCoreService admin(List<QuietUserView> users) =>
    FakeCoreService(storedUser: akira)
      ..admin = true
      ..profiles = {'bob@chat': const ProfileInfo(displayName: 'Bob')}
      ..quietUsers = users;

final entry = find.byKey(const Key('contacts-quiet-devices'));

Future<void> openList(WidgetTester tester, FakeCoreService core) async {
  tall(tester);
  await openHome(tester, core);
  await tap(tester, find.byKey(const Key('tab-contacts')));
  await tap(tester, entry);
}

void main() {
  // spec: device-pause/quiet-devices-list
  testWidgets('Contacts counts only the devices still in the list', (
    tester,
  ) async {
    final core = admin([
      QuietUserView(
        user: bob,
        deviceCount: 3,
        quietCount: 2,
        devices: quiet(bob).devices,
      ),
    ]);
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(
      find.descendant(of: entry, matching: find.text('1 device is quiet')),
      findsOneWidget,
    );
  });

  // spec: device-pause/quiet-devices-list
  testWidgets(
    'Admin sees a count: by user, with the day, and no device name or '
    'id',
    (tester) async {
      final core = admin([quiet(bob)]);
      await openList(tester, core);
      expect(
        find.text('Bob: 1 of 3 devices quiet, last seen 2 December $_lastYear'),
        findsOneWidget,
      );
      expect(find.textContaining('bob-1'), findsNothing);
      expect(core.calls, contains('quietDevicesAnnounced'));
    },
  );

  // spec: device-pause/quiet-devices-list
  testWidgets('several quiet devices of one user each show their day, and an '
      'old app that holds its groups back is said', (tester) async {
    await openList(
      tester,
      admin([
        quiet(
          bob,
          list: [
            QuietDeviceView(
              device: 'b1',
              lastSeenAtMs: _november,
              holdsGroupsBack: true,
            ),
            QuietDeviceView(
              device: 'b2',
              lastSeenAtMs: _december,
              holdsGroupsBack: false,
            ),
          ],
        ),
      ]),
    );
    expect(
      find.text('Bob: 2 of 3 devices quiet, last seen 2 December $_lastYear'),
      findsOneWidget,
    );
    expect(find.text('Last seen 20 November $_lastYear'), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const Key('quiet-b1')),
        matching: find.text('Its app is too old, which holds its groups back.'),
      ),
      findsOneWidget,
    );
    expect(
      find.text('Its app is too old, which holds its groups back.'),
      findsOneWidget,
    );
  });

  // spec: device-pause/quiet-devices-list
  testWidgets('the entry counts them for a server admin and is not there for '
      'anyone else', (tester) async {
    final core = admin([quiet(bob), quiet(alice, devices: 1)])
      ..admin = false
      ..serverAdmin = true;
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(
      find.descendant(of: entry, matching: find.text('2 devices are quiet')),
      findsOneWidget,
    );
  });

  // spec: device-pause/quiet-devices-list
  testWidgets('Not an admin: no quiet devices entry', (tester) async {
    await openHome(tester, FakeCoreService(storedUser: bob));
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(entry, findsNothing);
  });

  // spec: device-pause/quiet-devices-list
  testWidgets('new quiet devices raise no dialog', (tester) async {
    final core = admin([]);
    await openHome(tester, core);
    core
      ..quietUsers = [quiet(bob)]
      ..unannouncedQuiet = 1;
    core.emit(const CoreEvent.quietDevicesChanged());
    await settle(tester);
    expect(find.byType(AlertDialog), findsNothing);
    expect(find.byType(SnackBar), findsNothing);
  });

  // spec: device-pause/quiet-devices-list
  testWidgets('Dismissed offline: it leaves the list at once', (tester) async {
    final core = admin([quiet(bob)]);
    await openList(tester, core);
    core.emit(
      const CoreEvent.connection(status: ConnectionStatus.disconnected),
    );
    await settle(tester);
    await tap(tester, find.byKey(const Key('quiet-dismiss-bob-1')));
    expect(core.args['dismissQuietDevice'], 'bob-1');
    expect(find.byKey(const Key('quiet-bob-1')), findsNothing);
    expect(find.text('No device is quiet.'), findsOneWidget);
  });

  // spec: device-pause/nudge-a-quiet-device
  for (final (answer, text) in [
    (NudgeResult.sent, "Sent. Bob's device is asked to open the app."),
    (
      NudgeResult.noPushToken,
      "Bob's device can't be reached: it takes no notifications.",
    ),
    (
      NudgeResult.limitReached,
      'This device was already nudged in the last 24 hours.',
    ),
  ]) {
    testWidgets('Nudge says what came of it: ${answer.name}', (tester) async {
      final core = admin([quiet(bob)])..nudgeAnswer = answer;
      await openList(tester, core);
      await tap(tester, find.byKey(const Key('quiet-nudge-bob-1')));
      expect(core.args['nudgeDevice'], [bob, 'bob-1']);
      expect(find.text(text), findsOneWidget);
    });
  }

  // spec: device-pause/nudge-a-quiet-device
  testWidgets('a nudge without a connection says so', (tester) async {
    final core = admin([quiet(bob)])
      ..fails['nudgeDevice'] = const CoreError(
        kind: CoreErrorKind.offline,
        message: 'offline',
      );
    await openList(tester, core);
    await tap(tester, find.byKey(const Key('quiet-nudge-bob-1')));
    expect(find.text('Not connected to the server right now.'), findsOneWidget);
  });

  // spec: device-pause/evict-a-device
  testWidgets('Evict asks first, naming the user, the day, what they keep and '
      'the invite they may need', (tester) async {
    final core = admin([quiet(bob)]);
    await openList(tester, core);
    await tap(tester, find.byKey(const Key('quiet-evict-bob-1')));
    expect(find.text('Evict a device of Bob?'), findsOneWidget);
    expect(
      find.text(
        'It was last seen 2 December $_lastYear. Bob keeps 2 devices.\n\n'
        'The device is signed out and leaves every group for good. If it is '
        'the device Bob signed up with, Bob needs a new invite.',
      ),
      findsOneWidget,
    );
    await tap(tester, find.byKey(const Key('evict-cancel')));
    expect(core.calls, isNot(contains('evictDevice')));

    await tap(tester, find.byKey(const Key('quiet-evict-bob-1')));
    await tap(tester, find.byKey(const Key('evict-confirm')));
    expect(core.args['evictDevice'], [bob, 'bob-1']);
    expect(find.byKey(const Key('quiet-bob-1')), findsNothing);
  });

  // spec: device-pause/evict-a-device
  test('the confirmation always speaks of the invite', () {
    for (final keeps in [0, 1, 2]) {
      expect(
        evictText('Bob', lastSeenAtMs: null, keeps: keeps),
        contains('needs a new invite'),
      );
    }
    expect(
      evictText('Bob', lastSeenAtMs: _december, keeps: 0),
      contains('Bob has no other device.'),
    );
    expect(
      evictText('Bob', lastSeenAtMs: _december, keeps: 1),
      contains('Bob keeps 1 device.'),
    );
  });

  // spec: device-pause/evict-a-device
  testWidgets("Owner is protected: the owner's device offers no Evict", (
    tester,
  ) async {
    final core = admin([quiet(akira), quiet(bob)])..serverAdmin = true;
    await openList(tester, core);
    expect(find.byKey(const Key('quiet-nudge-akira-1')), findsOneWidget);
    expect(find.byKey(const Key('quiet-evict-akira-1')), findsNothing);
    expect(find.byKey(const Key('quiet-evict-bob-1')), findsOneWidget);
  });
}
