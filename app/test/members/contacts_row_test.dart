// app-shell: Contacts tab (change `contacts-inline-about-badges`, with the
// subtitle placement updated by `contact-about-visibility`): the member's
// `about` on its own line under the name (blank if none), YOU and ADMIN
// tags beside the name, no device count.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/contacts_tab.dart';
import 'package:vyajena/shell/avatars.dart';

import '../chat/dms_test.dart' show aliceInGroup;
import '../chat/groups_test.dart' as g;
import '../support/app.dart';
import '../support/fake_core_service.dart';

final contactsTab = find.byKey(const Key('tab-contacts'));

FakeCoreService aliceWithAbouts() => aliceInGroup()
  ..adminUserRef = akira
  ..profiles = {
    'alice@chat': const ProfileInfo(displayName: 'Ali'),
    'bob@chat': const ProfileInfo(
      displayName: 'Bobby',
      about: 'coffee and code',
    ),
  };

void main() {
  // spec: app-shell/contacts-tab
  testWidgets('a member\'s about shows on its own line under the name; none '
      'shows a blank subtitle with no device count and no placeholder', (
    tester,
  ) async {
    await openHome(tester, aliceWithAbouts());
    await tap(tester, contactsTab);

    final bobRow = find.byKey(const ValueKey('contact-bob'));
    final about = find.descendant(
      of: bobRow,
      matching: find.text('coffee and code'),
    );
    expect(about, findsOneWidget);
    final name = find.descendant(of: bobRow, matching: find.text('Bobby'));
    // Under the name: on its own line below it; muted, and up to two lines.
    expect(
      tester.getCenter(about).dy,
      greaterThan(tester.getCenter(name).dy + 4),
    );
    final text = tester.widget<Text>(about);
    expect(text.maxLines, 2);
    expect(text.overflow, TextOverflow.ellipsis);

    // akira set no about: the name alone, no "N devices", nothing else.
    final akiraRow = find.byKey(const ValueKey('contact-akira'));
    final shown = find
        .descendant(of: akiraRow, matching: find.byType(Text))
        .evaluate()
        .map((e) => (e.widget as Text).data)
        .toList();
    // The name, the avatar's monogram and the ADMIN tag: no subtitle text.
    expect(shown, unorderedEquals(['akira', 'A', 'ADMIN']));
    expect(find.textContaining('device'), findsNothing);
  });

  // spec: app-shell/contacts-tab
  testWidgets('YOU and ADMIN sit beside the name, large enough to read, '
      'visually distinct', (tester) async {
    await openHome(tester, aliceWithAbouts());
    await tap(tester, contactsTab);

    Rect avatar(String user) => tester.getRect(
      find.descendant(
        of: find.byKey(ValueKey('contact-$user')),
        matching: find.byType(NameAvatar),
      ),
    );
    final you = find.byKey(const ValueKey('you-alice'));
    final admin = find.byKey(const ValueKey('admin-badge-akira'));
    expect(
      find.descendant(of: you, matching: find.text('YOU')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: admin, matching: find.text('ADMIN')),
      findsOneWidget,
    );

    for (final (tag, user, name) in [
      (you, 'alice', 'Ali'),
      (admin, 'akira', 'akira'),
    ]) {
      final row = find.byKey(ValueKey('contact-$user'));
      final label = tester.getRect(
        find.descendant(of: row, matching: find.text(name)),
      );
      final box = tester.getRect(tag);
      expect(box.left, greaterThanOrEqualTo(label.right));
      expect(box.center.dy, closeTo(label.center.dy, 3));
      expect(box.overlaps(avatar(user)), isFalse);
      final text = tester.widget<Text>(
        find.descendant(of: tag, matching: find.byType(Text)),
      );
      expect(text.style!.fontSize, greaterThanOrEqualTo(11));
    }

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

  // spec: app-shell/contacts-tab
  testWidgets('the admin\'s action tiles run four to a row on a 375 pt phone, '
      'square, above the members', (tester) async {
    tester.view.physicalSize = const Size(375, 812);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await openHome(tester, g.adminWithGroups());
    await tap(tester, contactsTab);

    final keys = [
      'contacts-invite',
      'contacts-invites',
      'contacts-new-group',
      'contacts-remove-user',
      if (find.byKey(const Key('contacts-server-admins')).evaluate().isNotEmpty)
        'contacts-server-admins',
    ];
    // Each tile's untilted box (the tile itself is drawn a little askew).
    Rect tile(String k) => tester.getRect(
      find
          .ancestor(of: find.byKey(Key(k)), matching: find.byType(AspectRatio))
          .first,
    );
    final tiles = [for (final k in keys) tile(k)];
    for (final t in tiles) {
      expect(
        t.width,
        moreOrLessEquals(t.height, epsilon: 0.5),
        reason: 'square',
      );
      expect(t.width, lessThanOrEqualTo(adminTileMax));
    }
    // The first four share one row, left to right.
    for (var i = 1; i < 4; i++) {
      expect(tiles[i].top, moreOrLessEquals(tiles[0].top, epsilon: 1));
      expect(tiles[i].left, greaterThan(tiles[i - 1].right));
    }
    // A fifth starts the second row under the first.
    if (tiles.length > 4) {
      expect(tiles[4].top, greaterThan(tiles[0].bottom));
      expect(tiles[4].left, moreOrLessEquals(tiles[0].left, epsilon: 1));
    }
    final block = tiles.reduce((a, b) => a.expandToInclude(b));
    expect(
      block.bottom,
      lessThan(tester.getRect(find.byKey(const ValueKey('contact-akira'))).top),
    );
    expect(find.text('Invite a user'), findsOneWidget);
    expect(find.text('Remove a user'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });
}
