// app-ui: Other members' pets show in lists (change
// `activity-pet-visible-to-others`). A member's pet is a small indicator in
// Contacts and on DM rows, larger in the member profile; none for a member
// with no pet; never a live animation.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/pet/member_pet_indicator.dart';

import '../chat/chat_list_redesign_test.dart' show dm;
import '../chat/dms_test.dart' show aliceInGroup;
import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

FakeCoreService group() => aliceInGroup()
  ..memberDevices = const [
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: carol, device: '04'),
  ]
  ..displayNames = {
    'alice@chat': 'Ali (alice)',
    'bob@chat': 'Bobby (bob)',
    'carol@chat': 'carol',
  }
  ..profiles = {
    'bob@chat': const ProfileInfo(
      displayName: 'Bobby',
      pet: MemberPetView(
        species: PetSpecies.canary,
        name: 'Tweety',
        band: PetBand.hungry,
      ),
    ),
    // Carol has not picked a pet.
    'carol@chat': const ProfileInfo(displayName: 'Carol'),
  };

void main() {
  // spec: app-ui/other-members-pets-show-in-lists
  testWidgets(
    "Bob's hungry canary shows in Contacts as a still resting frame",
    (tester) async {
      final core = group();
      await openHome(tester, core);
      await tap(tester, find.byKey(const Key('tab-contacts')));

      expect(find.byKey(const ValueKey('contact-pet-bob')), findsOneWidget);
      // The resting hungry sprite, not a live animation.
      expect(
        core.petSprites,
        contains((PetSpecies.canary, PetAnimation.hungry)),
      );
      final indicator = tester.widget<MemberPetIndicator>(
        find.byKey(const ValueKey('contact-pet-bob')),
      );
      expect(indicator.pet.band, PetBand.hungry);
    },
  );

  // spec: app-ui/other-members-pets-show-in-lists
  testWidgets('a member with no pet shows no indicator', (tester) async {
    final core = group();
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));

    expect(find.byKey(const ValueKey('contact-pet-carol')), findsNothing);
    expect(find.byKey(const ValueKey('contact-pet-bob')), findsOneWidget);
  });

  // spec: app-ui/other-members-pets-show-in-lists
  testWidgets("a DM row shows the counterpart's pet in the weak state", (
    tester,
  ) async {
    final core = group()
      ..profiles = {
        'bob@chat': const ProfileInfo(
          displayName: 'Bobby',
          pet: MemberPetView(
            species: PetSpecies.raccoon,
            name: 'Pip',
            band: PetBand.weak,
          ),
        ),
        'carol@chat': const ProfileInfo(displayName: 'Carol'),
      }
      ..dmChats = [dm(1, bob), dm(2, carol)];
    await openHome(tester, core);

    final pet = find.byKey(const ValueKey('chat-pet-1'));
    expect(pet, findsOneWidget);
    expect(tester.widget<MemberPetIndicator>(pet).pet.band, PetBand.weak);
    expect(find.byKey(const ValueKey('chat-pet-2')), findsNothing);
  });

  // spec: app-shell/a-chats-row-ends-with-the-pet
  testWidgets('a DM row shows its time, then the pet at the end', (
    tester,
  ) async {
    final at = DateTime.now().millisecondsSinceEpoch;
    final core = group()..dmChats = [dm(1, bob, at: at, unread: 2)];
    await openHome(tester, core);

    final pet = tester.getRect(find.byKey(const ValueKey('chat-pet-1')));
    final time = tester.getRect(find.byKey(const ValueKey('chat-time-1')));
    final unread = tester.getRect(find.byKey(const ValueKey('chat-unread-1')));
    expect(pet.left, greaterThanOrEqualTo(time.right));
    expect(pet.left, greaterThanOrEqualTo(unread.right));
  });

  // spec: app-ui/other-members-pets-show-in-lists
  testWidgets("the member profile shows the pet larger with its state", (
    tester,
  ) async {
    final core = group();
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    await tap(tester, find.byKey(const Key('contact-bob')));

    expect(find.byKey(const Key('member-pet')), findsOneWidget);
    expect(find.text('Tweety is hungry'), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('member-pet'))).width, 72);
  });

  // spec: app-ui/no-line-around-a-pet
  testWidgets("a shared pet's state is a tint without a line", (tester) async {
    await openHome(tester, group());
    await tap(tester, find.byKey(const Key('tab-contacts')));
    final box = tester.widget<Container>(
      find.descendant(
        of: find.byKey(const ValueKey('contact-pet-bob')),
        matching: find.byType(Container),
      ),
    );
    final look = box.decoration! as BoxDecoration;
    expect(look.border, isNull);
    expect(look.color, petBandColor(PetBand.hungry).withValues(alpha: 0.18));
  });

  // spec: app-ui/pet-sharing-is-opt-in
  testWidgets(
    'a member who does not share shows the species at rest, no ring, no mood',
    (tester) async {
      final core = group()
        ..profiles = {
          'bob@chat': const ProfileInfo(
            displayName: 'Bobby',
            pet: MemberPetView(species: PetSpecies.canary, name: 'Tweety'),
          ),
        };
      await openHome(tester, core);
      await tap(tester, find.byKey(const Key('tab-contacts')));
      expect(core.petSprites, contains((PetSpecies.canary, PetAnimation.idle)));
      expect(
        core.petSprites,
        isNot(contains((PetSpecies.canary, PetAnimation.hungry))),
      );
      await tap(tester, find.byKey(const Key('contact-bob')));
      expect(find.text('Tweety'), findsOneWidget);
      expect(find.textContaining('Tweety is'), findsNothing);
    },
  );
}
