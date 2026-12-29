// device-pause: Quiet devices list, Nudge a quiet device; group-membership:
// Approved devices return without a person: their notifications (change
// `quiet-devices-self-rejoin`).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/admin/quiet_devices_screen.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/readd_questions.dart';
import 'package:vyajena/push/device_notice.dart';
import 'package:vyajena/push/notification_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

const nudge = 'Open the app to keep this device connected';

ChatSummary weekend() => const ChatSummary(
  chatId: 100,
  kind: ChatKindInfo.group(name: 'Weekend', closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

ReaddQuestionView question(String device, {bool agreed = false}) =>
    ReaddQuestionView(
      chatId: 100,
      user: bob,
      device: device,
      agreed: agreed,
      askedAtMs: 1,
    );

NotificationService serviceOf(
  FakeCoreService core,
  FakePush push, {
  bool foreground = true,
}) => NotificationService(
  core: core,
  api: push,
  isForeground: () => foreground,
  quiet: const Duration(milliseconds: 20),
  limit: const Duration(seconds: 2),
);

Future<void> pumpEvents() =>
    Future<void>.delayed(const Duration(milliseconds: 20));

const connected = CoreEvent.connection(status: ConnectionStatus.connected);
const disconnected = CoreEvent.connection(
  status: ConnectionStatus.disconnected,
);
const prompt = CoreEvent.readdPrompt(chatId: 100, user: bob, device: 'b1');

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  Future<(FakeCoreService, FakePush, NotificationService)> started() async {
    final core = FakeCoreService(storedUser: akira)
      ..admin = true
      ..groupChats = [weekend()];
    await core.open();
    final push = FakePush();
    final service = serviceOf(core, push)..start();
    addTearDown(service.dispose);
    return (core, push, service);
  }

  // spec: device-pause/quiet-devices-list
  test('Two quiet devices: one notification with the count, once', () async {
    final (core, push, service) = await started();
    core.unannouncedQuiet = 2;
    core.emit(const CoreEvent.quietDevicesChanged());
    core.emit(const CoreEvent.quietDevicesChanged());
    await pumpEvents();
    await service.idle;
    expect(push.deviceNotices, [(DeviceNotice.quiet, '2 devices are quiet')]);
    expect(core.unannouncedQuiet, 0);
    expect(quietNoticeText(1), '1 device is quiet');
  });

  // spec: group-membership/approved-devices-return-without-a-person
  test('a question is one notification that names the chat and no person; the '
      'last answer removes it', () async {
    final (core, push, service) = await started();
    core.readdQuestionList = [question('b1')];
    core.emit(prompt);
    await pumpEvents();
    expect(push.deviceNotices.single, (
      DeviceNotice.readd,
      'A device is asking to come back to Weekend',
    ));
    core.readdQuestionList = [question('b1'), question('b2')];
    core.emit(prompt);
    await pumpEvents();
    expect(push.deviceNotices.last.$2, '2 devices are asking to come back');
    expect(push.clearedDeviceNotices, isEmpty);

    core.readdQuestionList = [question('b1', agreed: true)];
    core.emit(const CoreEvent.readdQuestionsChanged());
    await pumpEvents();
    await service.idle;
    expect(push.clearedDeviceNotices, [DeviceNotice.readd]);
  });

  // spec: device-pause/quiet-devices-list
  test('with the whole app muted neither is posted, nor later', () async {
    final (core, push, _) = await started();
    core
      ..appMutedValue = true
      ..unannouncedQuiet = 1
      ..readdQuestionList = [question('b1')];
    core.emit(prompt);
    core.emit(const CoreEvent.quietDevicesChanged());
    await pumpEvents();
    core.appMutedValue = false;
    core.emit(const CoreEvent.quietDevicesChanged());
    await pumpEvents();
    expect(push.deviceNotices, isEmpty);
  });

  // spec: group-membership/approved-devices-return-without-a-person
  test('a headless wake, which has no app behind it, posts them too', () async {
    final core = FakeCoreService(storedUser: akira)
      ..groupChats = [weekend()]
      ..readdQuestionList = [question('b1')];
    core.onStart = () {
      core.emit(connected);
      core.emit(prompt);
    };
    final push = FakePush();
    final service = serviceOf(core, push, foreground: false);
    await service.handleWake();
    expect(push.deviceNotices, hasLength(1));
    expect(push.lastConnected.single, isNotNull);
  });

  // spec: group-membership/approved-devices-return-without-a-person
  testWidgets('a tap opens the screen that answers it', (tester) async {
    final core = FakeCoreService(storedUser: akira)..admin = true;
    final push = FakePush();
    await tester.pumpWidget(VyajenaApp(core: core, push: push));
    await core.open();
    await settle(tester);
    push.tapNotice(DeviceNotice.readd);
    await settle(tester);
    expect(find.byType(ReaddQuestionsScreen), findsOneWidget);
    push.tapNotice(DeviceNotice.quiet);
    await settle(tester);
    expect(find.byType(QuietDevicesScreen), findsOneWidget);
    expect(find.byType(ReaddQuestionsScreen), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  // spec: device-pause/nudge-a-quiet-device
  test('the phone learns only when it was last connected, and forgets it at '
      'logout', () async {
    final (core, push, _) = await started();
    core.emit(connected);
    core.emit(disconnected);
    core.emit(disconnected);
    await pumpEvents();
    expect(push.lastConnected, hasLength(2));
    expect(push.lastConnected, everyElement(isNotNull));
    await core.logout();
    await pumpEvents();
    expect(push.lastConnected.last, isNull);
  });

  // spec: device-pause/nudge-a-quiet-device
  test('both phones add the fixed text themselves, after 7 days', () {
    const android = 'android/app/src/main/kotlin/com/purplechaamba/vyajena';
    for (final file in [
      'ios/Runner/LastConnected.swift',
      '$android/LastConnected.kt',
    ]) {
      final source = File(file).readAsStringSync();
      expect(source, contains('"$nudge"'));
      expect(source, contains('7 * 24 * 60 * 60'));
    }
    expect(
      File(
        'ios/NotificationService/NotificationService.swift',
      ).readAsStringSync(),
      contains('LastConnected.reminder('),
    );
    expect(
      File('$android/WakeRunner.kt').readAsStringSync(),
      contains('LastConnected.isLongAgo('),
    );
  });

  // spec: app-ui/your-devices
  test(
    'the core is told the model by every platform, never the device name',
    () {
      for (final file in [
        'ios/Runner/AppDelegate.swift',
        'macos/Runner/MainFlutterWindow.swift',
        'android/app/src/main/kotlin/com/purplechaamba/vyajena/MainActivity.kt',
        'android/app/src/main/kotlin/com/purplechaamba/vyajena/WakeRunner.kt',
      ]) {
        final source = File(file).readAsStringSync();
        expect(source, contains('"deviceModel"'), reason: file);
        for (final personal in [
          'UIDevice.current.name',
          'Host.current().localizedName',
          'Settings.Global.DEVICE_NAME',
        ]) {
          expect(source, isNot(contains(personal)), reason: file);
        }
      }
    },
  );
}
