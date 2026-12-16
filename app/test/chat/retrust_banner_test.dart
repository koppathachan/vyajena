// app-ui: Pending re-trust stays visible (change `retrust-visible`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/chat_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'dms_test.dart' show aliceInGroup, dmWithBob;

FakeCoreService pendingCore() => aliceInGroup()
  ..dmChats = [dmWithBob(waiting: true)]
  ..retrustPending = [bob];

void main() {
  // spec: app-ui/pending-re-trust-stays-visible
  testWidgets('the DM shows the banner and the waiting hint from pending '
      'state, with no event ever fired', (tester) async {
    final core = pendingCore();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    expect(find.byKey(const Key('retrust-banner-bob')), findsOneWidget);
    expect(find.text(retrustBannerText('Bobby')), findsOneWidget);
    expect(find.text(dmRetrustHintText('Bobby')), findsOneWidget);
    expect(find.text(dmWaitingText('Bobby')), findsNothing);
  });

  // spec: app-ui/pending-re-trust-stays-visible
  testWidgets('the banner survives leaving and reopening the chat', (
    tester,
  ) async {
    final core = pendingCore();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await tester.pageBack();
    await settle(tester);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    expect(find.byKey(const Key('retrust-banner-bob')), findsOneWidget);
  });

  // spec: app-ui/pending-re-trust-stays-visible
  testWidgets('Re-trust acknowledges the key and clears the banner', (
    tester,
  ) async {
    final core = pendingCore();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await tap(tester, find.byKey(const Key('retrust-bob')));
    expect(core.args['acknowledgeIdentityKey'], bob);
    expect(find.byKey(const Key('retrust-banner-bob')), findsNothing);
    expect(find.text(dmWaitingText('Bobby')), findsOneWidget);
  });

  // spec: app-ui/pending-re-trust-stays-visible
  testWidgets("the member's profile shows the banner and Re-trust clears it", (
    tester,
  ) async {
    final core = pendingCore();
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    await tap(tester, find.byKey(const Key('contact-bob')));
    expect(find.byKey(const Key('profile-retrust-banner')), findsOneWidget);
    await tap(tester, find.byKey(const Key('profile-retrust')));
    expect(core.args['acknowledgeIdentityKey'], bob);
    expect(find.byKey(const Key('profile-retrust-banner')), findsNothing);
  });
}
