// app-shell: Chats list; app-ui: Bouncy Balls look. A chat row holds its time,
// marks and pet in every theme and at every text size.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/balls.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'channels_test.dart' show channel, openChannels;
import 'dms_test.dart' show aliceInGroup;
import '../support/themes.dart';

const _none = 100;
const _unread = 101;
const _mentions = 102;
const _dm = 1;

ChatSummary _chat(int id, {int unread = 0, int mentions = 0}) => ChatSummary(
  chatId: id,
  kind: id == _dm
      ? const ChatKindInfo.dm(peer: bob, waiting: false, closed: false)
      : ChatKindInfo.group(name: 'Weekend plans $id', closed: false),
  unread: unread,
  lastMessageAtMs: DateTime(2026, 1, 5, 22, 58).millisecondsSinceEpoch,
  countsInTotal: true,
  unseenMentions: mentions,
  muted: false,
  historyFloor: false,
);

FakeCoreService _core() => aliceInGroup()
  ..groupChats = [
    _chat(_none),
    _chat(_unread, unread: 7),
    _chat(_mentions, unread: 120, mentions: 12),
  ]
  ..dmChats = [_chat(_dm, unread: 7)]
  ..profiles = {
    'bob@chat': const ProfileInfo(
      displayName: 'Bobby',
      pet: MemberPetView(
        species: PetSpecies.raccoon,
        name: 'Pip',
        band: PetBand.healthy,
      ),
    ),
  };

Finder _row(int id) => find.byKey(ValueKey('chat-$id'));

Future<void> _open(
  WidgetTester tester,
  AppTheme theme,
  double scale, [
  FakeCoreService? chats,
]) async {
  reduceMotion(tester);
  tester.view
    ..physicalSize = const Size(375, 1600)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  final core = chats ?? _core();
  await tester.pumpWidget(
    VyajenaApp(
      core: core,
      themeStore: MemoryThemeModeStore(ThemeMode.light, theme),
    ),
  );
  await core.open();
  await settle(tester);
}

void main() {
  for (final theme in AppTheme.values) {
    for (final scale in [0.85, 1.0, 1.3, 3.0]) {
      // spec: app-shell/chats-list
      // spec: app-ui/bouncy-balls-look
      testWidgets('${theme.name} at text size $scale: the time, the unread '
          'and mention marks and the pet fit in their row', (tester) async {
        await _open(tester, theme, scale);
        expect(tester.takeException(), isNull);
        for (final (id, marks) in [
          (_none, ['chat-time']),
          (_unread, ['chat-time', 'chat-unread']),
          (_mentions, ['chat-time', 'chat-unread', 'chat-mentions']),
          (_dm, ['chat-time', 'chat-unread', 'chat-pet']),
        ]) {
          final row = tester.getRect(_row(id));
          for (final mark in marks) {
            final box = tester.getRect(find.byKey(ValueKey('$mark-$id')));
            expect(box.top, greaterThanOrEqualTo(row.top), reason: '$mark-$id');
            expect(box.bottom, lessThanOrEqualTo(row.bottom), reason: '$mark-$id');
            expect(box.right, lessThanOrEqualTo(row.right), reason: '$mark-$id');
          }
        }
      });

      // spec: app-ui/bouncy-balls-look
      testWidgets('${theme.name} at text size $scale: the unread mark fits in '
          'its Channels tab row', (tester) async {
        final core = aliceInGroup()
          ..channelList = [channel(-1, 'music', joined: true, unread: 120)];
        await _open(tester, theme, scale, core);
        await openChannels(tester);
        expect(tester.takeException(), isNull);
        final row = tester.getRect(find.byKey(const ValueKey('channel--1')));
        final mark = tester.getRect(
          find.byKey(const ValueKey('channel-unread--1')),
        );
        expect(mark.top, greaterThanOrEqualTo(row.top));
        expect(mark.bottom, lessThanOrEqualTo(row.bottom));
      });
    }
  }

  // spec: app-ui/bouncy-balls-look
  testWidgets('marks leave a Bouncy Balls row 50 points high', (tester) async {
    await _open(tester, Themes.bouncy, 1);
    for (final id in [_none, _unread, _mentions, _dm]) {
      expect(tester.getSize(_row(id)).height, ballRowHeight, reason: '$id');
    }
  });
}
