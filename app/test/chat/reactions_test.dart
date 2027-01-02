// pet-reactions: Picking and showing reactions; The reactor's own pet.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/chat/reactions.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import 'message_actions_test.dart' as actions show group;
import '../support/themes.dart';

ReactionView by(
  String name,
  ReactionPose pose, {
  PetSpecies? species = PetSpecies.axolotl,
}) => ReactionView(
  user: UserRef(username: name, serverId: 'chat'),
  own: name == 'alice',
  pose: pose,
  species: species,
);

/// Six people, each with a pose of their own; alice came last.
const sixPoses = [
  ('bob', ReactionPose.heart),
  ('carol', ReactionPose.thumbsUp),
  ('dan', ReactionPose.laughing),
  ('erin', ReactionPose.sad),
  ('finn', ReactionPose.surprised),
  ('alice', ReactionPose.angry),
];

Finder strip(int id) => find.byKey(ValueKey('reactions-$id'));

Finder petsIn(int id) =>
    find.descendant(of: strip(id), matching: find.byType(ReactionPet));

void main() {
  // spec: pet-reactions/picking-and-showing-reactions
  testWidgets('picking the heart shows her pet under the message, marked', (
    tester,
  ) async {
    final core = actions.group();
    core.profiles['alice@chat'] = const ProfileInfo(
      pet: MemberPetView(species: PetSpecies.canary, name: 'Tweety'),
    );
    await openApp(tester, core);
    final message = core.receive(bob, 'We got the tickets!');
    await settle(tester);
    expect(strip(message.id), findsNothing);

    await tester.longPress(find.text('We got the tickets!'));
    await settle(tester);
    // The seven poses, drawn with her own pet.
    for (final pose in ReactionPose.values) {
      expect(find.byKey(ValueKey('react-${pose.name}')), findsOneWidget);
      expect(core.reactionSprites, contains((PetSpecies.canary, pose)));
    }
    expect(find.byIcon(Icons.pets), findsNothing);
    await tap(tester, find.byKey(const ValueKey('react-heart')));

    expect(find.byType(ReactionPicker), findsNothing);
    expect(petsIn(message.id), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp(r'Ali.*: Heart')), findsOneWidget);
    expect(
      core.reactionSprites,
      contains((PetSpecies.raccoon, ReactionPose.heart)),
    );

    // The current pose is marked in the sheet, and picking it again removes it.
    await tester.longPress(find.text('We got the tickets!'));
    await settle(tester);
    expect(
      tester.widget<ReactionPicker>(find.byType(ReactionPicker)).current,
      ReactionPose.heart,
    );
    await tap(tester, find.byKey(const ValueKey('react-heart')));
    expect(strip(message.id), findsNothing);
  });

  // spec: pet-reactions/picking-and-showing-reactions
  // spec: pet-reactions/the-reactor-s-own-pet
  testWidgets('eight reactions show five groups, +2 and a full list', (
    tester,
  ) async {
    final core = actions.group();
    await openApp(tester, core);
    final message = core.receive(bob, 'We got the tickets!');
    core.setReactions(message.id, [
      by('bob', ReactionPose.thumbsUp, species: PetSpecies.raccoon),
      by('carol', ReactionPose.thumbsUp),
      by('dan', ReactionPose.laughing, species: null),
      by('erin', ReactionPose.thumbsUp, species: PetSpecies.raccoon),
      by('finn', ReactionPose.prayingHands),
      by('gita', ReactionPose.surprised),
      by('hugo', ReactionPose.sad),
      by('iris', ReactionPose.angry),
    ]);
    await settle(tester);

    expect(petsIn(message.id), findsNWidgets(5));
    expect(find.text('+2'), findsOneWidget);
    expect(
      find.bySemanticsLabel('Bobby (bob), erin: Thumbs up'),
      findsOneWidget,
    );
    expect(
      core.reactionSprites,
      containsAll([
        (PetSpecies.raccoon, ReactionPose.thumbsUp),
        (PetSpecies.axolotl, ReactionPose.thumbsUp),
      ]),
    );
    // Dan's species is not known: a neutral mark.
    expect(
      find.descendant(of: strip(message.id), matching: find.byIcon(Icons.pets)),
      findsOneWidget,
    );

    await tap(tester, strip(message.id));
    expect(find.byType(ListTile), findsNWidgets(8));
    final bobs = find.byKey(const ValueKey('reactor-bob@chat'));
    for (final text in ['Bobby (bob)', 'Raccoon']) {
      expect(
        find.descendant(of: bobs, matching: find.text(text)),
        findsOneWidget,
      );
    }
  });

  // spec: pet-reactions/picking-and-showing-reactions
  testWidgets('no pose is named in text, only for screen readers', (
    tester,
  ) async {
    void expectNoNames() {
      for (final pose in ReactionPose.values) {
        expect(
          find.textContaining(
            RegExp(reactionLabel(pose), caseSensitive: false),
            findRichText: true,
          ),
          findsNothing,
        );
      }
    }

    final semantics = tester.ensureSemantics();
    final core = actions.group();
    await openApp(tester, core);
    final message = core.receive(bob, 'We got the tickets!');
    core.setReactions(message.id, [
      by('bob', ReactionPose.thumbsUp, species: PetSpecies.raccoon),
    ]);
    await settle(tester);
    expectNoNames();

    await tester.longPress(find.text('We got the tickets!'));
    await settle(tester);
    expectNoNames();
    for (final pose in ReactionPose.values) {
      final target = find.byKey(ValueKey('react-${pose.name}'));
      expect(tester.getSize(target).height, greaterThanOrEqualTo(48));
      expect(find.bySemanticsLabel(reactionLabel(pose)), findsOneWidget);
    }
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);

    await tap(tester, strip(message.id));
    expectNoNames();
    final row = tester.getSemantics(
      find.byKey(const ValueKey('reactor-bob@chat')),
    );
    expect(row.label, allOf(contains('Thumbs up'), contains('Bobby (bob)')));
    semantics.dispose();
  });

  // spec: pet-reactions/picking-and-showing-reactions
  testWidgets('the same pet and pose is one pet with a count, no background', (
    tester,
  ) async {
    final core = actions.group();
    await openApp(tester, core);
    final message = core.receive(bob, 'We got the tickets!');
    core.setReactions(message.id, [
      by('bob', ReactionPose.thumbsUp, species: PetSpecies.raccoon),
      by('carol', ReactionPose.thumbsUp, species: PetSpecies.canary),
      by('alice', ReactionPose.thumbsUp, species: PetSpecies.raccoon),
    ]);
    await settle(tester);

    expect(petsIn(message.id), findsNWidgets(2));
    for (final count in ['2', '1']) {
      expect(
        find.descendant(of: strip(message.id), matching: find.text(count)),
        findsOneWidget,
      );
    }
    final boxes = tester
        .widgetList<Container>(
          find.descendant(
            of: strip(message.id),
            matching: find.byType(Container),
          ),
        )
        .map((c) => c.decoration)
        .whereType<ShapeDecoration>()
        .toList();
    expect(boxes, hasLength(2));
    expect(boxes.map((b) => b.color), everyElement(isNull));
    // Only the group she is in is marked.
    expect(boxes.map((b) => (b.shape as ArcadeBorder).color == Colors.transparent), [
      false,
      true,
    ]);
  });

  // spec: pet-reactions/picking-and-showing-reactions
  testWidgets('her own reaction shows even when five came before it', (
    tester,
  ) async {
    final core = actions.group();
    await openApp(tester, core);
    final message = core.receive(bob, 'We got the tickets!');
    core.setReactions(message.id, [
      for (final (name, pose) in sixPoses) by(name, pose),
    ]);
    await settle(tester);
    expect(petsIn(message.id), findsNWidgets(5));
    expect(find.text('+1'), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp(r'Ali.*: Angry')), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('finn: Surprised')), findsNothing);
  });

  // spec: pet-reactions/react-with-a-pet-pose
  testWidgets('a deleted message offers no poses', (tester) async {
    final core = actions.group();
    await openApp(tester, core);
    final message = core.receive(bob, 'oops');
    await core.deleteMessage(0, message.id);
    core.emit(const CoreEvent.chatsChanged());
    await settle(tester);

    await tester.longPress(find.text(deletedText));
    await settle(tester);
    expect(find.byType(ReactionPicker), findsNothing);
  });

  // spec: pet-reactions/picking-and-showing-reactions
  for (final theme in AppTheme.values) {
    testWidgets('the poses and reactions fit a small phone in ${theme.name}', (
      tester,
    ) async {
      reduceMotion(tester);
      tester.view
        ..physicalSize = const Size(320, 568)
        ..devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final core = actions.group();
      await tester.pumpWidget(
        VyajenaApp(
          core: core,
          themeStore: MemoryThemeModeStore(ThemeMode.system, theme),
        ),
      );
      await core.open();
      await settle(tester);
      await enterGroup(tester);
      final message = core.receive(bob, 'We got the tickets!');
      core.setReactions(message.id, [
        for (final (name, pose) in sixPoses) by(name, pose),
      ]);
      await settle(tester);
      expect(petsIn(message.id), findsNWidgets(5));

      await tap(tester, strip(message.id));
      final name = tester.widget<Text>(find.text('Bobby (bob)').last);
      expect(
        name.style?.fontFamily,
        theme == Themes.bouncy ? ballTextFont : isNot(ballTextFont),
      );
      await tester.tapAt(const Offset(10, 10));
      await settle(tester);

      await tester.longPress(find.text('We got the tickets!'));
      await settle(tester);
      expect(find.byKey(const ValueKey('react-prayingHands')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  }
}
