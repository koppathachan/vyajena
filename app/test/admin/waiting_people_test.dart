// invite-proof: the admin's side in the app: who waits, comparing safety
// numbers, confirming the inviters, and replacing an open invite.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/admin/inviters_card.dart';
import 'package:vyajena/admin/waiting_people_screen.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/safety_number.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const digits = FakeCoreService.safetyDigits;

FakeCoreService admin({List<WaitingPersonView> waiting = const []}) =>
    FakeCoreService(storedUser: akira)
      ..admin = true
      ..waiting = waiting;

const bobWaits = WaitingPersonView(
  user: bob,
  reason: WaitingReasonView.noProof,
  sinceMs: 0,
);

final entry = find.byKey(const Key('contacts-waiting'));
final confirm = find.byKey(const Key('compare-confirm'));

Future<void> openContacts(WidgetTester tester, FakeCoreService core) async {
  tall(tester);
  await openHome(tester, core);
  await tap(tester, find.byKey(const Key('tab-contacts')));
}

Future<void> type(WidgetTester tester, List<String> groups) async {
  for (final (i, group) in groups.indexed) {
    await tester.enterText(find.byKey(ValueKey('compare-$i')), group);
  }
  await tester.pump();
}

void main() {
  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  testWidgets('Contacts names nobody while nobody waits', (tester) async {
    await openContacts(tester, admin());
    expect(entry, findsNothing);
  });

  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  testWidgets('a waiting person is shown with the reason, and let in after '
      'their numbers match', (tester) async {
    final core = admin(waiting: const [bobWaits]);
    await openContacts(tester, core);
    expect(find.text('1 person is waiting'), findsOneWidget);
    await tap(tester, entry);
    expect(
      find.text(waitingReasonText(WaitingReasonView.noProof)),
      findsOneWidget,
    );

    await tap(tester, find.byKey(const ValueKey('compare-bob')));
    expect(find.text('Group 2'), findsOneWidget);
    expect(tester.widget<FilledButton>(confirm).onPressed, isNull);
    await type(tester, [digits[1], digits[4], digits[7], digits[10]]);
    await tap(tester, confirm);
    expect(core.waiting, isEmpty);
    expect(find.text('Nobody is waiting'), findsOneWidget);
  });

  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  testWidgets('a wrong number lets nobody in; after three the whole number '
      'is asked for', (tester) async {
    final core = admin(waiting: const [bobWaits]);
    await openContacts(tester, core);
    await tap(tester, entry);
    await tap(tester, find.byKey(const ValueKey('compare-bob')));
    for (var i = 0; i < 3; i++) {
      await type(tester, ['10101', '10101', '10101', '10101']);
      await tap(tester, confirm);
      expect(find.text(noMatchText('bob@chat')), findsOneWidget);
    }
    expect(core.waiting, hasLength(1));
    expect(find.text(wholeNumberText), findsOneWidget);
    expect(find.byKey(const ValueKey('compare-1')), findsNothing);
    await type(tester, [digits.join(' ')]);
    await tap(tester, confirm);
    expect(core.args['confirmWhole'], digits.join());
    expect(core.waiting, isEmpty);
  });

  // spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
  testWidgets('refusing asks first, then removes the person', (tester) async {
    final core = admin(waiting: const [bobWaits]);
    await openContacts(tester, core);
    await tap(tester, entry);
    await tap(tester, find.byKey(const ValueKey('refuse-bob')));
    expect(core.calls, isNot(contains('refuseWaiting')));
    await tap(tester, find.byKey(const Key('refuse-confirm')));
    expect(core.args['refuseWaiting'], bob);
    expect(find.text('Nobody is waiting'), findsOneWidget);
  });

  // spec: invite-proof/the-lobby-names-who-may-invite
  testWidgets('the owner turns on letting people in for everyone', (
    tester,
  ) async {
    final core = admin();
    await openContacts(tester, core);
    await tap(tester, find.byKey(const Key('contacts-server-admins')));
    expect(find.text(invitersOffText), findsOneWidget);
    await tap(tester, find.byKey(const Key('inviters-confirm')));
    expect(core.args['setInviters'], [akira]);
    expect(find.text(invitersOnText), findsOneWidget);
    expect(find.byKey(const Key('inviters-confirm')), findsNothing);
  });

  // spec: invite-proof/the-lobby-names-who-may-invite
  testWidgets('a server admin whose invites do not count yet is added', (
    tester,
  ) async {
    final core = admin()
      ..invitersValue = [akira]
      ..serverAdmins = [bob];
    await openContacts(tester, core);
    await tap(tester, find.byKey(const Key('contacts-server-admins')));
    expect(find.text(notInvitersText(['bob'])), findsOneWidget);
    await tap(tester, find.byKey(const Key('inviters-confirm')));
    expect(core.args['setInviters'], [akira, bob]);
    expect(find.byKey(const Key('inviters-missing')), findsNothing);
    expect(find.byKey(const Key('inviters-confirm')), findsNothing);
  });

  // spec: invite-proof/the-lobby-names-who-may-invite
  testWidgets('a lobby admin\'s invites count without the list', (
    tester,
  ) async {
    final core = admin()
      ..invitersValue = [akira]
      ..serverAdmins = [bob]
      ..groupAdminSets[0] = [akira, bob];
    await openContacts(tester, core);
    await tap(tester, find.byKey(const Key('contacts-server-admins')));
    expect(find.text(invitersOnText), findsOneWidget);
    expect(find.byKey(const Key('inviters-confirm')), findsNothing);
  });

  // spec: invite-proof/the-lobby-names-who-may-invite
  testWidgets('a new lobby has nothing to turn on', (tester) async {
    final core = admin()..invitersValue = [akira];
    await openContacts(tester, core);
    await tap(tester, find.byKey(const Key('contacts-server-admins')));
    expect(find.text(invitersOnText), findsOneWidget);
    expect(find.byKey(const Key('inviters-confirm')), findsNothing);
  });

  // spec: invite-proof/invites-are-authorized-by-an-admins-device
  testWidgets('an invite another phone made can be replaced', (tester) async {
    final core = admin()..inviteElsewhere = true;
    await openContacts(tester, core);
    await tap(tester, find.byKey(const Key('contacts-invite')));
    await tester.enterText(find.byKey(const Key('username')), 'bob');
    await tap(tester, find.text('Invite'));
    expect(find.text('vyajena-invite:bob'), findsNothing);
    await tap(tester, find.byKey(const Key('invite-replace')));
    expect(core.args['replaceInvite'], 'bob');
    expect(find.text('vyajena-invite:bob'), findsOneWidget);
    expect(find.byKey(const Key('invite-replace')), findsNothing);
  });
}
