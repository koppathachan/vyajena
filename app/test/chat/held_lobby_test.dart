// admin-recovery: Admin re-key forces peer re-trust, and invite-proof: Safety
// numbers can be compared (change `invite-proof`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/chat_model.dart';
import 'package:vyajena/chat/group_gate.dart';
import 'package:vyajena/chat/held_lobby.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final card = find.byKey(const Key('held-lobby'));

void main() {
  // spec: admin-recovery/admin-re-key-forces-peer-re-trust
  testWidgets('a newcomer compares the changed admin before joining', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)
      ..epochValue = null
      ..held = akira;
    await openApp(tester, core);
    expect(find.text(heldLobbyText('akira@chat')), findsOneWidget);
    expect(find.text(waitingText), findsNothing);
    await tap(tester, find.byKey(const Key('held-compare')));
    const digits = FakeCoreService.safetyDigits;
    for (final (i, group) in [1, 4, 7, 10].indexed) {
      await tester.enterText(find.byKey(ValueKey('compare-$i')), digits[group]);
    }
    await tester.pump();
    await tap(tester, find.byKey(const Key('compare-confirm')));
    expect(card, findsNothing);
    expect(find.text(waitingText), findsOneWidget);
  });

  // spec: admin-recovery/admin-re-key-forces-peer-re-trust
  testWidgets('a member sees it over the chats and can stay out', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob);
    await openHome(tester, core);
    expect(card, findsNothing);
    core
      ..held = akira
      ..emit(const CoreEvent.lobbyHeld(user: akira));
    await settle(tester);
    expect(card, findsOneWidget);
    await tap(tester, find.byKey(const Key('held-refuse')));
    expect(core.args['refuseHeldAdmin'], akira);
    expect(card, findsNothing);
  });

  // spec: invite-proof/a-new-device-checks-who-let-it-in
  testWidgets('a refused false lobby is explained', (tester) async {
    final core = FakeCoreService(storedUser: bob)..epochValue = null;
    await openApp(tester, core);
    core.emit(const CoreEvent.falseLobby());
    await settle(tester);
    expect(find.textContaining(falseLobbyReason), findsOneWidget);
  });

  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  // spec: invite-proof/safety-numbers-can-be-compared
  testWidgets('somebody who waits can read out their number', (tester) async {
    final core = FakeCoreService(storedUser: bob)..epochValue = null;
    await openApp(tester, core);
    await tap(tester, find.byKey(const Key('own-safety-number')));
    for (final group in FakeCoreService.safetyDigits) {
      expect(find.text(group), findsOneWidget);
    }
  });

  // spec: invite-proof/safety-numbers-can-be-compared
  testWidgets("a profile shows this user's own number in groups", (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: bob);
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-profile')));
    await tap(tester, find.byKey(const Key('safety-number')));
    for (final group in FakeCoreService.safetyDigits) {
      expect(find.text(group), findsOneWidget);
    }
    expect(find.byKey(const Key('safety-number-compare')), findsNothing);
  });
}
