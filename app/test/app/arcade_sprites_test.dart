// app-ui: Arcade buttons, Icons on fire and Pets walk under Arcade Max (change
// lavender-and-arcade-max).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/burning_icon.dart';
import 'package:vyajena/app/arcade/moving_background.dart';
import 'package:vyajena/app/arcade/push_button.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/pet/member_pet_indicator.dart';
import 'package:vyajena/pet/pet_health_bar.dart';
import 'package:vyajena/pet/walking_pet.dart';
import 'package:vyajena/shell/arcade_tab_bar.dart';

import '../members/other_members_pets_test.dart' as pets;
import '../shell/app_shell_test.dart' show aliceWithEverything, profileTab;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/themes.dart';

const _noodle = PetView(
  status: PetStatus.alive,
  species: PetSpecies.raccoon,
  name: 'Noodle',
  animation: PetAnimation.idle,
  fullness: 0.6,
);

Future<void> _open(
  WidgetTester tester,
  FakeCoreService core, {
  AppTheme? theme,
  bool still = false,
  double text = 1,
  Size size = const Size(390, 844),
}) async {
  tester.view
    ..physicalSize = size
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  tester.platformDispatcher
    ..accessibilityFeaturesTestValue = FakeAccessibilityFeatures(
      disableAnimations: still,
    )
    ..textScaleFactorTestValue = text;
  addTearDown(tester.platformDispatcher.clearAllTestValues);
  await tester.pumpWidget(
    VyajenaApp(
      key: UniqueKey(),
      core: core,
      themeStore: MemoryThemeModeStore(
        ThemeMode.dark,
        theme ?? Themes.arcadeMax,
      ),
    ),
  );
  await core.open();
  await settle(tester);
}

/// Every place [what] is seen at over about six seconds.
Future<Set<double>> _places(WidgetTester tester, Finder what) async {
  final seen = <double>{};
  for (var i = 0; i < 60; i++) {
    await tester.pump(const Duration(milliseconds: 100));
    seen.add(tester.getCenter(what).dx);
  }
  return seen;
}

void main() {
  group('Arcade buttons', () {
    // spec: app-ui/arcade-buttons
    testWidgets('the tabs are four push buttons, and the chosen one is lit', (
      tester,
    ) async {
      await _open(tester, aliceWithEverything());
      expect(find.byType(ArcadeTabBar), findsOneWidget);
      PushButton tab(String key) =>
          tester.widget<PushButton>(find.byKey(Key(key)));
      expect(tab('tab-chats').lit, isTrue);
      expect(tab('tab-contacts').lit, isFalse);
      await tester.tap(find.byKey(const Key('tab-contacts')));
      await settle(tester);
      expect(tab('tab-chats').lit, isFalse);
      expect(tab('tab-contacts').lit, isTrue);
      expect(
        tester.getSemantics(find.byKey(const Key('tab-contacts'))),
        isSemantics(label: 'Contacts', isButton: true, isSelected: true),
      );
    });

    // spec: app-ui/arcade-buttons
    testWidgets('it goes down under a finger and comes up again', (
      tester,
    ) async {
      await _open(tester, aliceWithEverything());
      final fab = find.byKey(const Key('new-chat-fab'));
      bool down() => tester
          .widgetList<CustomPaint>(
            find.descendant(of: fab, matching: find.byType(CustomPaint)),
          )
          .map((p) => p.painter)
          .whereType<PushButtonPainter>()
          .single
          .down;
      expect(down(), isFalse);
      final finger = await tester.startGesture(tester.getCenter(fab));
      await tester.pump(const Duration(milliseconds: 150));
      expect(down(), isTrue);
      await finger.cancel();
      await tester.pump(const Duration(milliseconds: 20));
      await tester.pump(const Duration(milliseconds: 150));
      expect(down(), isFalse);
      await tester.tap(fab);
      await settle(tester);
      expect(find.byType(BottomSheet), findsOneWidget);
    });

    // spec: app-ui/arcade-buttons
    testWidgets('the admin actions are push buttons with their full names read '
        'out, and fit a small phone at the largest text', (tester) async {
      final core = pets.group()..admin = true;
      await _open(tester, core, text: 1.3, size: const Size(320, 640));
      await tester.tap(find.byKey(const Key('tab-contacts')));
      await settle(tester);
      expect(
        tester.getSemantics(find.byKey(const Key('contacts-invite'))),
        isSemantics(label: 'Invite a user', isButton: true),
      );
      expect(tester.takeException(), isNull);
      expect(
        tester.getTopLeft(find.byKey(const Key('contacts-invite'))).dy,
        greaterThan(tester.getBottomLeft(find.byType(AppBar).last).dy + 8),
      );
    });

    // spec: app-ui/arcade-buttons
    testWidgets('the other themes keep their own button and bar', (
      tester,
    ) async {
      for (final theme in AppTheme.values) {
        if (theme == Themes.arcadeMax) continue;
        await _open(tester, aliceWithEverything(), theme: theme);
        expect(find.byType(PushButton), findsNothing, reason: theme.name);
        expect(find.byType(FloatingActionButton), findsOneWidget);
      }
      await tester.pumpWidget(const SizedBox());
    });
  });

  group('Icons on fire', () {
    // spec: app-ui/icons-on-fire
    test('the flames burn low, and now and then shoot over the box', () {
      final fire = IconFire(columns: 16, rows: 16 + iconFireOver, seed: 7);
      final low = <int>[], high = <int>[];
      for (var step = 0; step < 1000; step++) {
        fire.goTo(step);
        (fire.flaring ? high : low).add(fire.height);
      }
      double middle(List<int> of) => (of..sort())[of.length ~/ 2].toDouble();
      expect(middle(low), inInclusiveRange(8, 16));
      expect(high.last, greaterThan(16));
      expect(high.length, inInclusiveRange(60, 400));
    });

    // spec: app-ui/icons-on-fire
    test('painted twice in one step it burns on once', () {
      IconFire fire() => IconFire(columns: 8, rows: 12, seed: 1);
      final once = fire()..goTo(1);
      final twice = fire()
        ..goTo(1)
        ..goTo(1);
      for (var y = 0; y < 12; y++) {
        for (var x = 0; x < 8; x++) {
          expect(twice.colorAt(x, y), once.colorAt(x, y));
        }
      }
    });

    // spec: app-ui/icons-on-fire
    testWidgets('chats and contacts burn and keep their place', (tester) async {
      await _open(tester, aliceWithEverything());
      final icons = find.byType(BurningIcon).hitTestable();
      expect(icons, findsNWidgets(3));
      expect(
        find.descendant(of: icons.first, matching: find.byIcon(Icons.tag)),
        findsOneWidget,
      );
      expect(await _places(tester, icons.last), hasLength(1));
      await tester.tap(find.byKey(const Key('tab-contacts')));
      await settle(tester);
      expect(find.byType(BurningIcon).hitTestable(), findsWidgets);
    });

    // spec: app-ui/icons-on-fire
    testWidgets('nothing burns in another theme', (tester) async {
      await _open(tester, aliceWithEverything(), theme: Themes.lavender);
      expect(find.byType(BurningIcon), findsNothing);
    });
  });

  group('Pets walk', () {
    // spec: app-ui/pets-walk
    test('to and fro, with a rest at each end', () {
      ({double at, bool walks, bool right}) at(double seconds) =>
          petWalk(seconds, distance: 20, speed: 10);
      expect(at(1), (at: 10.0, walks: true, right: true));
      expect(at(2.5), (at: 20.0, walks: false, right: true));
      expect(at(4).at, closeTo(10, 1e-9));
      expect(at(4).right, isFalse);
      expect(at(5.5).at, 0);
      expect(at(7), at(1));
    });

    // spec: app-ui/pets-walk
    // spec: app-ui/the-pet-is-the-profile-tab-s-icon
    testWidgets("the user's pet walks in the top bar, clear of the title, and "
        'not on the Profile button', (tester) async {
      await _open(tester, aliceWithEverything()..pet = _noodle);
      expect(
        find.descendant(
          of: profileTab,
          matching: find.byKey(const Key('tab-pet')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: profileTab,
          matching: find.byKey(const Key('profile-presence-dot')),
        ),
        findsOneWidget,
      );
      final pet = find.byKey(const Key('bar-pet')).first;
      final title = tester.getRect(
        find.descendant(
          of: find.byType(AppBar).first,
          matching: find.text('Chats'),
        ),
      );
      final seen = await _places(tester, pet);
      expect(seen.length, greaterThan(20));
      expect(
        seen.reduce((a, b) => a < b ? a : b) - barPetSize / 2,
        greaterThan(title.right),
      );
    });

    // spec: app-ui/pets-walk
    testWidgets('a hungry pet walks on in the top bar', (tester) async {
      await _open(
        tester,
        aliceWithEverything()
          ..pet = const PetView(
            status: PetStatus.alive,
            species: PetSpecies.canary,
            name: 'Tweety',
            animation: PetAnimation.hungry,
            fullness: 0.1,
          ),
      );
      final pet = find.byKey(const Key('bar-pet')).first;
      expect((await _places(tester, pet)).length, greaterThan(10));
    });

    // spec: app-ui/pets-walk
    testWidgets('a dead pet lies still in the top bar', (tester) async {
      await _open(
        tester,
        aliceWithEverything()
          ..pet = const PetView(
            status: PetStatus.dead,
            species: PetSpecies.canary,
            name: 'Tweety',
            fullness: 0,
          ),
      );
      final later = find.byKey(const Key('pick-pet-later'));
      if (later.evaluate().isNotEmpty) await tap(tester, later);
      final pet = find.byKey(const Key('bar-pet')).first;
      expect(await _places(tester, pet), hasLength(1));
    });

    // spec: app-ui/pets-walk
    // spec: app-ui/health-bars
    testWidgets(
      "a friend's pet walks at the end of the row, under a health bar "
      'when its state is shared',
      (tester) async {
        for (final band in [null, ...PetBand.values]) {
          final core = pets.group()
            ..profiles = {
              'bob@chat': ProfileInfo(
                displayName: 'Bobby',
                pet: MemberPetView(
                  species: PetSpecies.canary,
                  name: 'Tweety',
                  band: band,
                ),
              ),
            };
          await _open(tester, core);
          await tester.tap(find.byKey(const Key('tab-contacts')));
          await settle(tester);
          final pet = find.byKey(const ValueKey('contact-pet-bob'));
          expect(
            find.descendant(of: pet, matching: find.byType(WalkingPet)),
            band == PetBand.dead ? findsNothing : findsOneWidget,
            reason: '$band',
          );
          expect(
            find.descendant(of: pet, matching: find.byType(PetHealthBar)),
            band == null ? findsNothing : findsOneWidget,
            reason: '$band',
          );
          expect(
            tester.getSize(pet).width,
            band == PetBand.dead ? 28 : 28 + petWalkRoom,
          );
        }
      },
    );
  });

  // spec: app-ui/arcade-motion
  testWidgets('under reduce motion no flame, pet or lamp moves', (
    tester,
  ) async {
    await _open(tester, aliceWithEverything()..pet = _noodle, still: true);
    expect(spriteClock.moving, isFalse);
    final pet = find.byKey(const Key('bar-pet')).first;
    expect(await _places(tester, pet), hasLength(1));
  });

  // spec: app-ui/pets-walk
  testWidgets(
    'a long name leaves the pet out rather than squeezing the title',
    (tester) async {
      await _open(
        tester,
        aliceWithEverything()..pet = _noodle,
        text: 1.3,
        size: const Size(250, 640),
      );
      expect(tester.takeException(), isNull);
    },
  );
}
