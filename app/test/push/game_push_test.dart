// game-push: A game push opens its game group; Each user chooses every move or
// my turn; A group admin names the referee; Game push needs every member's
// capability. Over the fake core and a fake phone.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/game_push.dart';
import 'package:vyajena/push/push_platform.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

ChatSummary room(int id, String name) => ChatSummary(
  chatId: id,
  kind: ChatKindInfo.group(name: name, closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

FakeCoreService adminWithArena() => FakeCoreService(storedUser: akhil)
  ..admin = true
  ..groupChats = [room(100, 'Arena'), room(101, 'Weekend')]
  ..gameChatIds = {100}
  ..groupMemberDevices = {
    100: const [
      MemberDevice(user: akhil, device: '01'),
      MemberDevice(user: bob, device: '03'),
    ],
    101: const [MemberDevice(user: akhil, device: '01')],
  }
  ..memberDevices = const [
    MemberDevice(user: akhil, device: '01'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: carol, device: '04'),
  ];

void main() {
  // spec: game-push/a-game-push-opens-its-game-group
  test('a group id travels as hex and back', () {
    expect(groupIdHex([0x0a, 0xff, 0x00]), '0aff00');
    expect(groupIdBytes('0aff00'), [0x0a, 0xff, 0x00]);
    expect(groupIdBytes('0g'), isNull);
    expect(groupIdBytes('abc'), isNull);
  });

  // spec: game-push/a-game-push-opens-its-game-group
  testWidgets('tapping a game push opens its game group by group id', (
    tester,
  ) async {
    final core = adminWithArena()..chatsByGroupId['0aff'] = 100;
    final push = FakePush();
    await tester.pumpWidget(VyajenaApp(core: core, push: push));
    await core.open();
    await settle(tester);

    push.tapGame('0aff');
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsOneWidget);
    expect(
      find.descendant(of: find.byType(AppBar), matching: find.text('Arena')),
      findsOneWidget,
    );
  });

  // spec: game-push/a-game-push-opens-its-game-group
  testWidgets('a game push that launched the app opens its group; an unknown '
      'group stays on the chat list', (tester) async {
    final core = adminWithArena()..chatsByGroupId['0aff'] = 100;
    final push = FakePush()..launchTap = const NotificationTap(groupId: '0aff');
    await tester.pumpWidget(VyajenaApp(core: core, push: push));
    await core.open();
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsOneWidget);

    push.tapGame('beef');
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsNothing);
    expect(find.byKey(const ValueKey('chat-100')), findsOneWidget);
  });

  // spec: game-push/each-user-chooses-every-move-or-my-turn
  testWidgets('the profile offers My turn / Every move and saves the choice', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    final setting = find.byKey(const Key('game-notifications'));
    await tester.ensureVisible(setting);
    expect(find.text('Game notifications'), findsOneWidget);
    expect(find.text('My turn'), findsOneWidget);

    await tap(tester, find.text('Every move'));
    expect(core.gamePushSettingValue, GamePushSetting.everyMove);
    expect(core.calls, contains('setGamePushSetting'));
  });

  // spec: game-push/a-group-admin-names-the-referee
  testWidgets('a game group admin adds a referee: added, then named', (
    tester,
  ) async {
    final core = adminWithArena();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-100')));
    await tap(tester, find.byKey(const Key('group-menu')));
    await tap(tester, find.byKey(const Key('group-add-referee')));
    await tap(tester, find.byKey(const ValueKey('pick-carol')));
    expect(core.addedToGroup, [(100, carol)]);
    expect(core.groupReferees[100], carol);

    // A member already in the group is named without a second add.
    await tap(tester, find.byKey(const Key('group-menu')));
    await tap(tester, find.byKey(const Key('group-add-referee')));
    await tap(tester, find.byKey(const ValueKey('pick-bob')));
    expect(core.addedToGroup, [(100, carol)]);
    expect(core.groupReferees[100], bob);
  });

  // spec: game-push/a-group-admin-names-the-referee
  testWidgets('a chat named group offers no referee', (tester) async {
    final core = adminWithArena();
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-101')));
    await tap(tester, find.byKey(const Key('group-menu')));
    expect(find.text('Add member'), findsOneWidget);
    expect(find.byKey(const Key('group-add-referee')), findsNothing);
  });

  // spec: game-push/game-push-needs-every-member-s-capability
  testWidgets('the members list says when game notifications cannot work', (
    tester,
  ) async {
    final core = adminWithArena()
      ..groupReferees[100] = bob
      ..gamePushGateClosed.add(100);
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-100')));
    await tap(tester, find.byKey(const Key('group-menu')));
    await tap(tester, find.text('Members'));
    expect(find.byKey(const Key('game-push-gate-closed')), findsOneWidget);
    expect(
      find.text('Game notifications need everyone on the latest app'),
      findsOneWidget,
    );
    expect(find.text('Referee'), findsOneWidget);
  });
}
