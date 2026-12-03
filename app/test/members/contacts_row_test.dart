// app-shell: Contacts tab (change `contacts-inline-about-badges`): the member's
// `about` inline beside the name (blank if none), a YOU tag at the avatar's
// top-left and an ADMIN tag at its bottom-right, no device count on the row.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/shell/avatars.dart';

import '../chat/dms_test.dart' show aliceInGroup;
import '../support/app.dart';
import '../support/fake_core_service.dart';

final contactsTab = find.byKey(const Key('tab-contacts'));

FakeCoreService aliceWithAbouts() => aliceInGroup()
  ..adminUserRef = akhil
  ..profiles = {
    'alice@chat': const ProfileInfo(displayName: 'Ali'),
    'bob@chat': const ProfileInfo(
      displayName: 'Bobby',
      about: 'coffee and code',
    ),
  };

void main() {
  // spec: app-shell/contacts-tab
  testWidgets('a member\'s about shows inline beside the name; none shows a '
      'blank subtitle with no device count and no placeholder', (tester) async {
    await openHome(tester, aliceWithAbouts());
    await tap(tester, contactsTab);

    final bobRow = find.byKey(const ValueKey('contact-bob'));
    final about = find.descendant(
      of: bobRow,
      matching: find.text('coffee and code'),
    );
    expect(about, findsOneWidget);
    final name = find.descendant(of: bobRow, matching: find.text('Bobby'));
    // Inline: the same line, after the name; muted and ellipsised.
    expect(
      (tester.getCenter(name).dy - tester.getCenter(about).dy).abs(),
      lessThan(4),
    );
    expect(
      tester.getCenter(about).dx,
      greaterThan(tester.getCenter(name).dx),
    );
    final text = tester.widget<Text>(about);
    expect(text.maxLines, 1);
    expect(text.overflow, TextOverflow.ellipsis);

    // akhil set no about: the name alone, no "N devices", nothing else.
    final akhilRow = find.byKey(const ValueKey('contact-akhil'));
    final shown = find
        .descendant(of: akhilRow, matching: find.byType(Text))
        .evaluate()
        .map((e) => (e.widget as Text).data)
        .toList();
    // The name, the avatar's monogram and the ADMIN tag: no subtitle text.
    expect(shown, unorderedEquals(['akhil', 'A', 'ADMIN']));
    expect(find.textContaining('device'), findsNothing);
  });

  // spec: app-shell/contacts-tab
  testWidgets('YOU sits at the avatar\'s top-left and ADMIN at its '
      'bottom-right, visually distinct', (tester) async {
    await openHome(tester, aliceWithAbouts());
    await tap(tester, contactsTab);

    Rect avatar(String user) => tester.getRect(
      find.descendant(
        of: find.byKey(ValueKey('contact-$user')),
        matching: find.byType(NameAvatar),
      ),
    );
    final you = find.byKey(const ValueKey('you-alice'));
    final admin = find.byKey(const ValueKey('admin-badge-akhil'));
    expect(find.descendant(of: you, matching: find.text('YOU')), findsOneWidget);
    expect(
      find.descendant(of: admin, matching: find.text('ADMIN')),
      findsOneWidget,
    );

    final a = avatar('alice');
    final y = tester.getCenter(you);
    expect(y.dx, lessThan(a.center.dx));
    expect(y.dy, lessThan(a.center.dy));

    final k = avatar('akhil');
    final d = tester.getCenter(admin);
    expect(d.dx, greaterThan(k.center.dx));
    expect(d.dy, greaterThan(k.center.dy));

    Color? fill(Finder f) =>
        (tester
                    .widget<Container>(
                      find.descendant(of: f, matching: find.byType(Container)),
                    )
                    .decoration!
                as ShapeDecoration)
            .color;
    expect(fill(you), isNot(fill(admin)));
    // Only the right rows carry a tag.
    expect(find.byKey(const ValueKey('you-bob')), findsNothing);
    expect(find.byKey(const ValueKey('admin-badge-bob')), findsNothing);
  });
}
