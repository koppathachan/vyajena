// game-push: A game push opens its game group, which is the chat its hidden game
// group belongs to; Each user chooses every move or my turn. Over the fake core
// and a fake phone.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/game_push.dart';
import 'package:vyajena/push/push_platform.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_push.dart';

ChatSummary room(int id, String name) => ChatSummary(
  chatId: id,
  kind: ChatKindInfo.group(name: name, closed: false),
  unread: 0,
  countsInTotal: true,
  unseenMentions: 0,
  muted: false,
  historyFloor: false,
);

FakeCoreService adminWithArena() => FakeCoreService(storedUser: akira)
  ..admin = true
  ..groupChats = [room(100, 'Arena'), room(101, 'Weekend')]
  ..gameGroupParents[200] = 100
  ..groupMemberDevices = {
    100: const [
      MemberDevice(user: akira, device: '01'),
      MemberDevice(user: bob, device: '03'),
    ],
    101: const [MemberDevice(user: akira, device: '01')],
  }
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: bob, device: '03'),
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
  testWidgets('tapping a game push opens the chat its hidden game group '
      'belongs to', (tester) async {
    final core = adminWithArena()..chatsByGroupId['0aff'] = 200;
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
  testWidgets('a game push that launched the app opens its chat; an unknown '
      'group or one with no parent stays on the chat list', (tester) async {
    final core = adminWithArena()
      ..chatsByGroupId['0aff'] = 200
      ..chatsByGroupId['0bad'] = 201;
    final push = FakePush()..launchTap = const NotificationTap(groupId: '0aff');
    await tester.pumpWidget(VyajenaApp(core: core, push: push));
    await core.open();
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsOneWidget);

    push.tapGame('beef');
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsNothing);
    expect(find.byKey(const ValueKey('chat-100')), findsOneWidget);

    push.tapGame('0bad');
    await settle(tester);
    expect(find.byKey(const Key('composer')), findsNothing);
    expect(find.byKey(const ValueKey('chat-201')), findsNothing);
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
}
