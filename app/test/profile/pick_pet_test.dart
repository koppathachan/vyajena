// app-ui: Pick-a-pet screen; Pet nudges are opt-in (change
// `activity-pet-health`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

const _none = PetView(status: PetStatus.none, fullness: 0);

PetView _alive(PetAnimation a) => PetView(
  status: PetStatus.alive,
  species: PetSpecies.raccoon,
  name: 'Pip',
  animation: a,
  fullness: 0.5,
);

Future<(FakeCoreService, FakePush)> openWithPush(
  WidgetTester tester,
  FakeCoreService core,
) async {
  final push = FakePush();
  reduceMotion(tester);
  await tester.pumpWidget(
    VyajenaApp(core: core, themeStore: MemoryThemeModeStore(), push: push),
  );
  await core.open();
  await settle(tester);
  return (core, push);
}

void main() {
  // spec: app-ui/pick-a-pet-screen
  testWidgets(
    'Bob upgrades with no pet: the chats stay closed until he picks',
    (tester) async {
      final core = FakeCoreService(storedUser: bob)..pet = _none;
      await openHome(tester, core);
      expect(find.byKey(const Key('pick-pet-screen')), findsOneWidget);
      expect(find.byKey(const Key('pick-pet-later')), findsNothing);
      expect(find.byKey(const Key('tab-profile')).hitTestable(), findsNothing);

      await tap(tester, find.byKey(const Key('pick-species-canary')));
      await tester.enterText(find.byKey(const Key('pick-pet-name')), 'Tweety');
      await tap(tester, find.byKey(const Key('pick-pet-confirm')));
      expect(core.pickedPets, [(PetSpecies.canary, 'Tweety')]);
      expect(find.byKey(const Key('pick-pet-screen')), findsNothing);
      expect(find.byKey(const Key('tab-profile')), findsOneWidget);
    },
  );

  // spec: app-ui/pick-a-pet-screen
  testWidgets('the name is required: confirm stays off until one is typed', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)..pet = _none;
    await openHome(tester, core);
    FilledButton button() =>
        tester.widget<FilledButton>(find.byKey(const Key('pick-pet-confirm')));
    expect(button().onPressed, isNull);
    await tester.enterText(find.byKey(const Key('pick-pet-name')), '   ');
    await tester.pump();
    expect(button().onPressed, isNull);
    await tester.enterText(find.byKey(const Key('pick-pet-name')), 'Pip');
    await tester.pump();
    expect(button().onPressed, isNotNull);
  });

  // spec: app-ui/pet-nudges-are-opt-in
  testWidgets('nudges are off by default: a hungry pet raises nothing', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = _alive(PetAnimation.idle);
    final (_, push) = await openWithPush(tester, core);
    core.pet = _alive(PetAnimation.hungry);
    await tester.pump(const Duration(seconds: 31));
    await settle(tester);
    expect(push.petNudges, isEmpty);
    expect(push.scheduledPetNudge, isNull);
  });

  // spec: app-ui/pet-nudges-are-opt-in
  testWidgets('opted in, a pet that turns hungry raises a local nudge', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = _alive(PetAnimation.idle)
      ..petNudgesOn = true;
    final (_, push) = await openWithPush(tester, core);
    core.pet = _alive(PetAnimation.hungry);
    await tester.pump(const Duration(seconds: 31));
    await settle(tester);
    expect(push.petNudges, ['Pip is getting hungry.']);
    // The same state again says nothing more.
    await tester.pump(const Duration(seconds: 31));
    await settle(tester);
    expect(push.petNudges, hasLength(1));
  });

  // spec: app-ui/pet-nudges-are-opt-in
  testWidgets('turning the toggle on asks the core and the phone', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice)
      ..pet = _alive(PetAnimation.idle);
    final (_, push) = await openWithPush(tester, core);
    await openProfileTab(tester);
    await tester.scrollUntilVisible(
      find.byKey(const Key('pet-nudges')),
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    expect(core.petNudgesOn, isFalse);
    await tap(tester, find.byKey(const Key('pet-nudges')));
    expect(core.petNudgesOn, isTrue);
    expect(push.asked, greaterThan(0));
  });

  // spec: app-ui/pet-sharing-is-opt-in
  testWidgets('sharing is off by default and the toggle tells the core', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice)
      ..pet = _alive(PetAnimation.idle);
    await openWithPush(tester, core);
    await openProfileTab(tester);
    await tester.scrollUntilVisible(
      find.byKey(const Key('pet-sharing')),
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    expect(core.petSharingOn, isFalse);
    await tap(tester, find.byKey(const Key('pet-sharing')));
    expect(core.petSharingOn, isTrue);
    await tap(tester, find.byKey(const Key('pet-sharing')));
    expect(core.petSharingOn, isFalse);
  });

  // spec: app-ui/pet-nudges-are-opt-in
  testWidgets(
    'leaving the app schedules the hungry nudge, returning cancels it',
    (tester) async {
      final core = FakeCoreService(storedUser: alice)
        ..pet = _alive(PetAnimation.idle)
        ..petNudgesOn = true
        ..petHungry = DateTime.now().add(const Duration(days: 2));
      final (_, push) = await openWithPush(tester, core);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await settle(tester);
      expect(push.scheduledPetNudge?.$2, 'Pip is getting hungry.');
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await settle(tester);
      expect(push.scheduledPetNudge, isNull);
    },
  );
}
