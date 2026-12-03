// activity-pet: Pet card.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/pet/pet_sprite_view.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

Future<void> scrollToPet(WidgetTester tester) async {
  await tester.scrollUntilVisible(
    find.byKey(const Key('pet-card')),
    200,
    scrollable: find
        .descendant(
          of: find.byKey(const Key('profile-list')),
          matching: find.byType(Scrollable),
        )
        .first,
  );
}

void main() {
  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets('Alice sees her pet\'s name and mood, with no picker', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = const PetView(
        status: PetStatus.alive,
        species: PetSpecies.axolotl,
        name: 'Noodle',
        animation: PetAnimation.idle,
        fullness: 0.5,
      );
    await openHome(tester, core);
    await openProfileTab(tester);
    // The big picture at the top is the pet; the card beneath names it.
    expect(find.byKey(const Key('pet-sprite')), findsOneWidget);
    expect(core.petSprites.last, (PetSpecies.axolotl, PetAnimation.idle));
    await scrollToPet(tester);
    expect(find.byKey(const Key('pet-card')), findsOneWidget);
    expect(find.text('Noodle'), findsOneWidget);
    expect(find.byKey(const Key('pet-species')), findsNothing);
    expect(find.byKey(const Key('pet-animation-sleeping')), findsNothing);
    // No heading and no "pet" wording on the toggle (design D12).
    expect(find.text('Activity pet'), findsNothing);
    expect(find.text('Pet notifications'), findsNothing);
    expect(find.text('Nudges'), findsOneWidget);
  });

  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets(
    'the big picture at the top of Profile is the pet, not the avatar',
    (tester) async {
      final core = FakeCoreService(storedUser: alice)
        ..pet = const PetView(
          status: PetStatus.alive,
          species: PetSpecies.axolotl,
          name: 'Noodle',
          animation: PetAnimation.idle,
          fullness: 0.5,
        );
      await openHome(tester, core);
      await openProfileTab(tester);
      expect(find.byKey(const Key('pet-sprite')), findsOneWidget);
      expect(find.byKey(const Key('profile-header-avatar')), findsNothing);
      // The card beneath carries the name and mood, not a second sprite.
      expect(
        find.descendant(
          of: find.byKey(const Key('pet-card')),
          matching: find.byKey(const Key('pet-sprite')),
        ),
        findsNothing,
      );
    },
  );

  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets('the card paints the animation the core derives', (tester) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = const PetView(
        status: PetStatus.alive,
        species: PetSpecies.canary,
        name: 'Tweety',
        animation: PetAnimation.hungry,
        fullness: 0.1,
      );
    await openHome(tester, core);
    await openProfileTab(tester);
    await scrollToPet(tester);
    expect(core.petSprites.last, (PetSpecies.canary, PetAnimation.hungry));
    expect(find.textContaining('Hungry'), findsOneWidget);
  });

  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets('a dead pet shows its death and a way to choose again', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = const PetView(
        status: PetStatus.dead,
        species: PetSpecies.axolotl,
        name: 'Noodle',
        fullness: 0,
        deathCause: PetDeathCause.hunger,
      );
    await openHome(tester, core);
    // The death screen offers "Later"; the card then shows the death.
    await tap(tester, find.byKey(const Key('pick-pet-later')));
    await openProfileTab(tester);
    await scrollToPet(tester);
    expect(find.text('Noodle died of hunger.'), findsOneWidget);
    await tap(tester, find.byKey(const Key('pet-pick-again')));
    expect(find.byKey(const Key('pick-pet-screen')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('pick-pet-name')), 'Pip');
    await tap(tester, find.byKey(const Key('pick-species-raccoon')));
    await tap(tester, find.byKey(const Key('pick-pet-confirm')));
    expect(core.pickedPets, [(PetSpecies.raccoon, 'Pip')]);
    expect(find.byKey(const Key('pick-pet-screen')), findsNothing);
  });

  // spec: activity-pet/pet-card
  testWidgets('with reduced motion the pet holds its first frame', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    final painter = find.descendant(
      of: find.byKey(const Key('pet-sprite')),
      matching: find.byType(CustomPaint),
    );
    final first = tester.widget<CustomPaint>(painter).painter;
    await tester.pump(const Duration(seconds: 1));
    expect(tester.widget<CustomPaint>(painter).painter, same(first));
  });

  // spec: activity-pet/pet-card
  testWidgets('the sprite steps through its frames on the core frame time', (
    tester,
  ) async {
    final sprite = FakeCoreService().petSprite(
      PetSpecies.raccoon,
      PetAnimation.idle,
    );
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(disableAnimations: false),
        child: Directionality(
          textDirection: TextDirection.ltr,
          child: PetSpriteView(sprite: sprite),
        ),
      ),
    );
    CustomPainter? painted() =>
        tester.widget<CustomPaint>(find.byType(CustomPaint)).painter;
    final first = painted();
    await tester.pump(const Duration(milliseconds: 249));
    expect(painted(), same(first));
    await tester.pump(const Duration(milliseconds: 1));
    expect(painted(), isNot(same(first)));
  });
}
