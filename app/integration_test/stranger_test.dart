// A stranger on a simulator or emulator against a real temp server (change
// `invite-proof`). Run it with `integration_test/run.sh <device> stranger`: the
// admin's device on the host (`bridge/tests/app_peer_stranger.rs`) passes in an
// invite without its secret, which is all a host can read in its database.
//
// End to end: the app registers as Bob with it, nobody lets it in, it can show
// its safety number, and the admin's refusal removes it.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/chat/group_gate.dart';
import 'package:vyajena/core/rust_core_service.dart';
import 'package:vyajena/src/rust/frb_generated.dart';

/// The invite text the admin's device made for `bob`.
const invite = String.fromEnvironment('VYAJENA_INVITE');

/// Pumps until [finder] finds something, in real time.
Future<void> waitFor(
  WidgetTester tester,
  Finder finder, {
  Duration timeout = const Duration(seconds: 90),
}) async {
  final end = DateTime.now().add(timeout);
  while (DateTime.now().isBefore(end)) {
    await tester.pump(const Duration(milliseconds: 50));
    if (finder.evaluate().isNotEmpty) return;
    await Future<void>.delayed(const Duration(milliseconds: 100));
  }
  fail('timed out waiting for $finder');
}

Future<void> tap(WidgetTester tester, Finder finder) async {
  await waitFor(tester, finder);
  await tester.tap(finder);
  await tester.pump(const Duration(milliseconds: 100));
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  // spec: invite-proof/safety-numbers-can-be-compared
  testWidgets('somebody without a real invite stays outside', (tester) async {
    expect(invite, isNotEmpty, reason: 'run integration_test/run.sh');
    final dataDir = await platformChannel.invokeMethod<String>('dataDir');
    for (final entry in Directory(dataDir!).listSync()) {
      entry.deleteSync(recursive: true);
    }

    await RustLib.init();
    await AppTheme.load();
    final core = RustCoreService();
    await tester.pumpWidget(VyajenaApp(core: core));
    await core.open();

    await waitFor(tester, find.text('Join with your invite'));
    await tester.enterText(find.byKey(const Key('invite')), invite);
    await tap(tester, find.text('Check invite'));
    await waitFor(tester, find.text('bob@chat'));
    await tap(tester, find.text('Join'));

    await waitFor(tester, find.text(waitingText));
    await tap(tester, find.byKey(const Key('own-safety-number')));
    await waitFor(tester, find.text('Safety number'));
    final own = await core.safetyNumber((await core.userId())!);
    expect(own, hasLength(12));
    await waitFor(tester, find.text(own!.first));
    await tester.pageBack();
    await tester.pump(const Duration(seconds: 1));

    await waitFor(tester, find.byKey(const Key('removed-screen')));
    expect(await core.epoch(), isNull);
    expect(find.text('#lobby'), findsNothing);
    await core.stop();
  });
}
