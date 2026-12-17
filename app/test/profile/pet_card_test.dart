// activity-pet: Pet card.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/pet/pet_sprite_view.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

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
    // The card is the top of the screen: sprite, name and mood inside it.
    expect(find.byKey(const Key('pet-card')), findsOneWidget);
    expect(find.byKey(const Key('pet-sprite')), findsOneWidget);
    expect(core.petSprites.last, (PetSpecies.axolotl, PetAnimation.idle));
    expect(find.text('Noodle'), findsOneWidget);
    // The "your pet" caption marks the name as the pet's, not the user's own.
    expect(find.byKey(const Key('pet-caption')), findsOneWidget);
    expect(find.text('your pet'), findsOneWidget);
    expect(find.text('Doing fine'), findsOneWidget);
    expect(find.byKey(const Key('pet-species')), findsNothing);
    expect(find.byKey(const Key('pet-animation-sleeping')), findsNothing);
    // No heading and no "pet" wording on the toggle (design D12).
    expect(find.text('Activity pet'), findsNothing);
    expect(find.text('Pet notifications'), findsNothing);
    expect(find.text('Nudges'), findsOneWidget);
  });

  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets('the whole Pet card is the top of Profile, above the fields', (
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
    tall(tester);
    await openHome(tester, core);
    await openProfileTab(tester);
    expect(find.byKey(const Key('profile-header-avatar')), findsNothing);
    final card = find.byKey(const Key('pet-card'));
    // The sprite, name and mood are inside the card.
    for (final key in ['pet-sprite', 'pet-name', 'pet-mood']) {
      expect(
        find.descendant(of: card, matching: find.byKey(Key(key))),
        findsOneWidget,
        reason: key,
      );
    }
    // The card sits above the username field.
    expect(
      tester.getTopLeft(card).dy,
      lessThan(tester.getTopLeft(find.byKey(const Key('username'))).dy),
    );
  });

  // spec: app-ui/pet-card-shows-the-live-state
  testWidgets('with no pet the card shows the avatar and a way to choose', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..pet = const PetView(status: PetStatus.none, fullness: 0);
    await openHome(tester, core);
    // The one-time pick screen covers the shell; the Profile tab underneath
    // already holds the card with the avatar in the picture's place.
    expect(find.byKey(const Key('pick-pet-screen')), findsOneWidget);
    final card = find.byKey(const Key('pet-card'), skipOffstage: false);
    Finder inCard(String key) => find.descendant(
      of: card,
      matching: find.byKey(Key(key), skipOffstage: false),
      skipOffstage: false,
    );
    expect(inCard('profile-header-avatar'), findsOneWidget);
    expect(inCard('pet-sprite'), findsNothing);
    expect(inCard('pet-empty'), findsOneWidget);
    expect(inCard('pet-pick'), findsOneWidget);
  });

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
