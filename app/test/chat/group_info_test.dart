// app-ui: Return setting in group info; device-pause: A paused device stays a
// member (change `quiet-devices-self-rejoin`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/group_info_screen.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');
const label = 'Let paused devices return by themselves';

ReturnSettingView setting({
  bool on = true,
  bool admin = true,
  List<UserRef> needsUpdate = const [],
}) =>
    ReturnSettingView(autoReturn: on, isAdmin: admin, needsUpdate: needsUpdate);

FakeCoreService weekend(ReturnSettingView view) =>
    FakeCoreService(storedUser: alice)
      ..memberDevices = const [
        MemberDevice(user: alice, device: 'a1'),
        MemberDevice(user: bob, device: 'b1'),
      ]
      ..groupChats = const [
        ChatSummary(
          chatId: 100,
          kind: ChatKindInfo.group(name: 'Weekend', closed: false),
          unread: 0,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ]
      ..groupMemberDevices = const {
        100: [
          MemberDevice(user: alice, device: 'a1'),
          MemberDevice(user: bob, device: 'b1'),
        ],
      }
      ..returnSettings[100] = view
      ..returnSettings[0] = view;

Future<void> openInfo(WidgetTester tester, [String chat = 'chat-100']) async {
  await tap(tester, find.byKey(ValueKey(chat)));
  await tap(tester, find.byTooltip('Menu'));
  await tap(tester, find.byKey(const Key('group-info')));
}

Switch theSwitch(WidgetTester tester) => tester.widget<Switch>(
  find.descendant(
    of: find.byKey(const Key('return-setting')),
    matching: find.byType(Switch),
  ),
);

void main() {
  // spec: app-ui/return-setting-in-group-info
  testWidgets('Admin turns it off', (tester) async {
    final core = weekend(setting());
    await openHome(tester, core);
    await openInfo(tester);
    expect(find.text('Weekend'), findsOneWidget);
    expect(find.text(label), findsOneWidget);
    expect(theSwitch(tester).value, isTrue);
    await tap(tester, find.byKey(const Key('return-setting')));
    expect(core.args['setAutoReturn'], [100, false]);
    expect(theSwitch(tester).value, isFalse);
  });

  // spec: app-ui/return-setting-in-group-info
  testWidgets('another member sees the value as text', (tester) async {
    await openHome(tester, weekend(setting(on: false, admin: false)));
    await openInfo(tester);
    expect(find.text('$label: Off'), findsOneWidget);
    expect(find.byType(Switch), findsNothing);
  });

  // spec: app-ui/return-setting-in-group-info
  testWidgets('the lobby has it in its info screen', (tester) async {
    await openHome(tester, weekend(setting()));
    await openInfo(tester, 'chat-main');
    expect(find.text('#lobby'), findsOneWidget);
    expect(find.byKey(const Key('return-setting')), findsOneWidget);
  });

  // spec: app-ui/return-setting-in-group-info
  testWidgets('Changed offline: a connection is needed and the switch keeps '
      'its value', (tester) async {
    final core = weekend(setting())
      ..fails['setAutoReturn'] = const CoreError(
        kind: CoreErrorKind.offline,
        message: 'offline',
      );
    await openHome(tester, core);
    await openInfo(tester);
    await tap(tester, find.byKey(const Key('return-setting')));
    expect(
      find.text('This needs a connection. Nothing was changed.'),
      findsOneWidget,
    );
    expect(theSwitch(tester).value, isTrue);
  });

  // spec: self-rejoin/return-setting
  testWidgets('Old app holds the setting back: the switch is disabled and the '
      'members who must update are named', (tester) async {
    await openHome(tester, weekend(setting(needsUpdate: const [bob, carol])));
    await openInfo(tester);
    expect(
      find.text(
        'Not available yet. bob and carol need to update the app first.',
      ),
      findsOneWidget,
    );
    expect(theSwitch(tester).onChanged, isNull);
  });

  // spec: self-rejoin/return-setting
  testWidgets('for another member it is not available yet, with the reason', (
    tester,
  ) async {
    await openHome(
      tester,
      weekend(setting(admin: false, needsUpdate: const [bob])),
    );
    await openInfo(tester);
    expect(
      find.text('Not available yet. bob needs to update the app first.'),
      findsOneWidget,
    );
    expect(find.text('$label: On'), findsNothing);
  });

  // spec: self-rejoin/return-setting
  testWidgets('a member found to be behind only now is said without speaking '
      'of admins', (tester) async {
    final core = weekend(setting())
      ..fails['setAutoReturn'] = const CoreError(
        kind: CoreErrorKind.memberAppTooOld,
        message: 'old',
      );
    await openHome(tester, core);
    await openInfo(tester);
    await tap(tester, find.byKey(const Key('return-setting')));
    expect(
      find.text('Not available yet: a member needs to update the app first.'),
      findsOneWidget,
    );
  });

  // spec: app-ui/return-setting-in-group-info
  testWidgets('a DM shows no group info', (tester) async {
    final core = FakeCoreService(storedUser: alice)
      ..dmChats = const [
        ChatSummary(
          chatId: 1,
          kind: ChatKindInfo.dm(peer: bob, closed: false, waiting: false),
          unread: 0,
          countsInTotal: true,
          unseenMentions: 0,
          muted: false,
          historyFloor: false,
        ),
      ];
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    await tap(tester, find.byTooltip('Menu'));
    expect(find.byKey(const Key('group-info')), findsNothing);
  });

  // spec: device-pause/a-paused-device-stays-a-member
  testWidgets('Small group stays whole: Bob is a member, marked away, in the '
      'info, the member list and the contacts', (tester) async {
    final core = weekend(setting())
      ..awayUsers[100] = [bob]
      ..awayUsers[0] = [bob];
    await openHome(tester, core);
    await openInfo(tester);
    expect(find.text('2 members'), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('info-member-bob')),
        matching: find.text(awayText),
      ),
      findsOneWidget,
    );
    expect(find.text(awayText), findsOneWidget);
    await tester.pageBack();
    await settle(tester);
    await tap(tester, find.byKey(const Key('group-menu')));
    await tap(tester, find.text('Members'));
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('group-member-bob')),
        matching: find.text(awayText),
      ),
      findsOneWidget,
    );
    await tap(tester, find.text('Close'));
    await tester.pageBack();
    await settle(tester);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(find.byKey(const ValueKey('away-bob')), findsOneWidget);
    expect(find.byKey(const ValueKey('away-alice')), findsNothing);
  });

  test('names are joined as in a sentence', () {
    expect(joinNames(['Bob']), 'Bob');
    expect(joinNames(['Bob', 'Carol', 'Dan']), 'Bob, Carol and Dan');
  });
}
