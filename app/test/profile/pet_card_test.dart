// activity-pet: Pet card.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/pet/pet_sprite_view.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

Future<void> scrollToPet(WidgetTester tester) async {
  await tester.scrollUntilVisible(
    find.byKey(const Key('pet-sprite')),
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
  // spec: activity-pet/pet-card
  testWidgets('the Profile tab shows the raccoon idling, drawn by the core', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    await scrollToPet(tester);
    expect(find.byKey(const Key('pet-card')), findsOneWidget);
    expect(find.byKey(const Key('pet-sprite')), findsOneWidget);
    expect(core.petSprites.last, (PetSpecies.raccoon, PetAnimation.idle));
  });

  // spec: activity-pet/pet-card
  testWidgets('Alice picks the axolotl asleep: the core draws that sprite', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    await scrollToPet(tester);
    await tester.ensureVisible(find.byKey(const Key('pet-species-axolotl')));
    await tap(tester, find.byKey(const Key('pet-species-axolotl')));
    await tester.ensureVisible(find.byKey(const Key('pet-animation-sleeping')));
    await tap(tester, find.byKey(const Key('pet-animation-sleeping')));
    expect(core.petSprites.last, (PetSpecies.axolotl, PetAnimation.sleeping));
  });

  // spec: activity-pet/pet-card
  testWidgets('with reduced motion the pet holds its first frame', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    await scrollToPet(tester);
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
