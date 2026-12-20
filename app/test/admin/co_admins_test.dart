// admin-roles (change `co-admins`): a group's admins manage its admin set from
// the group menu; an old app blocks a second admin with "update the app"; the
// owner promotes server-admins, optionally also as lobby admins; a promoted
// server-admin gets the admin actions but not the owner's Server admins tile.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

ChatSummary weekend() => const ChatSummary(
  chatId: 100,
  kind: ChatKindInfo.group(name: 'Weekend', closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

const lobbyDevices = [
  MemberDevice(user: akira, device: '01'),
  MemberDevice(user: alice, device: '02'),
  MemberDevice(user: bob, device: '03'),
];

/// Alice, a co-admin of Weekend (with the owner), not the owner.
FakeCoreService aliceCoAdmin() => FakeCoreService(storedUser: alice)
  ..memberDevices = lobbyDevices
  ..groupChats = [weekend()]
  ..groupMemberDevices = {100: lobbyDevices}
  ..groupAdminSets[100] = [akira, alice];

Future<void> openAdmins(WidgetTester tester, FakeCoreService core) async {
  await openHome(tester, core);
  await tap(tester, find.byKey(const ValueKey('chat-100')));
  await tap(tester, find.byKey(const Key('group-menu')));
  await tap(tester, find.text('Admins'));
}

void main() {
  // spec: admin-roles/two-admin-tiers-by-scope
  // spec: admin-roles/group-admin-set-in-the-group-context
  testWidgets('a co-admin of a group manages its admin set', (tester) async {
    final core = aliceCoAdmin();
    await openAdmins(tester, core);
    CheckboxListTile tile(String user) =>
        tester.widget(find.byKey(ValueKey('group-admin-$user')));
    expect(tile('akira').value, isTrue);
    expect(tile('alice').value, isTrue);
    expect(tile('bob').value, isFalse);

    await tap(tester, find.byKey(const ValueKey('group-admin-bob')));
    await tap(tester, find.byKey(const ValueKey('group-admin-akira')));
    await tap(tester, find.byKey(const Key('group-admins-save')));
    final (chat, admins) = core.setAdmins.single;
    expect(chat, 100);
    expect(admins, [alice, bob]);
  });

  // spec: admin-roles/two-admin-tiers-by-scope
  testWidgets('a member who is no admin of the group sees no Admins entry', (
    tester,
  ) async {
    final core = aliceCoAdmin()..groupAdminSets[100] = [akira];
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-100')));
    await tap(tester, find.byKey(const Key('group-menu')));
    expect(find.text('Members'), findsOneWidget);
    expect(find.text('Admins'), findsNothing);
  });

  // spec: admin-roles/admin-sets-reach-only-version-6-apps
  testWidgets('an old app blocking a second admin says to update the app', (
    tester,
  ) async {
    final core = aliceCoAdmin()
      ..fails['setGroupAdmins'] = const CoreError(
        kind: CoreErrorKind.memberAppTooOld,
        message: 'old leaf',
      );
    await openAdmins(tester, core);
    await tap(tester, find.byKey(const ValueKey('group-admin-bob')));
    await tap(tester, find.byKey(const Key('group-admins-save')));
    expect(find.textContaining('must update the app'), findsOneWidget);
  });

  // spec: admin-roles/model-a-the-owner-admin-is-the-root-of-promotion
  // spec: admin-roles/server-admin-status-is-server-state-never-a-group-roster
  testWidgets('the owner promotes a server-admin and also makes them a lobby '
      'admin', (tester) async {
    tall(tester);
    final core = FakeCoreService(storedUser: akira)
      ..admin = true
      ..memberDevices = lobbyDevices;
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    await tap(tester, find.byKey(const Key('contacts-server-admins')));
    expect(find.byKey(const Key('server-admins-owner')), findsOneWidget);

    await tap(tester, find.byKey(const Key('server-admins-promote')));
    await tap(tester, find.byKey(const ValueKey('promote-bob')));
    await tap(tester, find.byKey(const Key('promote-lobby-admin')));
    await tap(tester, find.byKey(const Key('promote-confirm')));
    expect(core.args['promoteServerAdmin'], [bob]);
    final (chat, admins) = core.setAdmins.single;
    expect(chat, 0);
    expect(admins, [akira, bob]);
    expect(find.byKey(const ValueKey('server-admin-bob')), findsOneWidget);

    await tap(tester, find.byKey(const ValueKey('server-admin-demote-bob')));
    expect(core.args['demoteServerAdmin'], [bob]);
    expect(find.byKey(const ValueKey('server-admin-bob')), findsNothing);
  });

  // spec: admin-roles/model-a-the-owner-admin-is-the-root-of-promotion
  testWidgets('a promoted server-admin gets the admin actions but cannot '
      'promote', (tester) async {
    tall(tester);
    final core = FakeCoreService(storedUser: bob)
      ..serverAdmin = true
      ..memberDevices = lobbyDevices;
    await openHome(tester, core);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(find.byKey(const Key('contacts-invite')), findsOneWidget);
    expect(find.byKey(const Key('contacts-server-admins')), findsNothing);
  });
}
