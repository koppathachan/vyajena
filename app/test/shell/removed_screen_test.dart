// app-ui: This device was removed — set up again. On the core's `Removed`
// event the app swaps the chat for a notice with a single Set up again action
// that logs out (wipes locally) and returns to onboarding.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final removedScreen = find.byKey(const Key('removed-screen'));
final setUpAgain = find.byKey(const Key('removed-set-up-again'));
final onboarding = find.text('Join with your invite');

void main() {
  // spec: app-ui/this-device-was-removed-set-up-again
  testWidgets('a Removed event replaces the chat with the set-up-again screen', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: bob);
    await openHome(tester, core);
    expect(removedScreen, findsNothing, reason: 'the chat is up before removal');

    core.emit(const CoreEvent.removed());
    await settle(tester);

    expect(removedScreen, findsOneWidget);
    expect(setUpAgain, findsOneWidget);
    // No wipe happened just from the event: the user must tap Set up again.
    expect(core.calls, isNot(contains('logout')));
    expect(core.state.value, CoreState.ready);
  });

  // spec: app-ui/this-device-was-removed-set-up-again
  testWidgets('Set up again logs out and lands on onboarding', (tester) async {
    tall(tester);
    final core = FakeCoreService(storedUser: bob);
    await openHome(tester, core);
    core.emit(const CoreEvent.removed());
    await settle(tester);

    await tap(tester, setUpAgain);

    expect(core.calls, contains('logout'));
    // logout() returns the core to the unregistered state → onboarding.
    expect(core.state.value, CoreState.unregistered);
    expect(onboarding, findsOneWidget);
  });
}
