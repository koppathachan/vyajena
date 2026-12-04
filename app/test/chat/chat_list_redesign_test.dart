// app-shell: Chats list (change `chat-list-activity-order`): ordered by last
// activity with the lobby not pinned, compact single-line rows, distinct group
// and lobby avatars, and the DM subtitle rotation.
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/lobby_row.dart';
import 'package:vyajena/chat/rotating_subtitle.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/shell/avatars.dart';

import '../support/app.dart';
import 'dms_test.dart' show aliceInGroup;

const carol = UserRef(username: 'carol', serverId: 'chat');

final _now = DateTime.now().millisecondsSinceEpoch;
const _hour = 3600 * 1000;

ChatSummary dm(
  int id,
  UserRef peer, {
  int? at,
  bool closed = false,
  int unread = 0,
}) => ChatSummary(
  chatId: id,
  kind: ChatKindInfo.dm(peer: peer, waiting: false, closed: closed),
  unread: unread,
  unseenMentions: 0,
  lastMessageAtMs: at,
  muted: false,
);

ChatSummary group(int id, String name, {int? at}) => ChatSummary(
  chatId: id,
  kind: ChatKindInfo.group(name: name, closed: false),
  unread: 0,
  unseenMentions: 0,
  lastMessageAtMs: at,
  muted: false,
);

List<String?> titles(WidgetTester tester) =>
    tester.widgetList<ListTile>(find.byType(ListTile)).map(tileTitle).toList();

/// Pumps in 100 ms steps until [found] says so (or [limit] passes); returns
/// the elapsed time.
Future<Duration> pumpUntil(
  WidgetTester tester,
  bool Function() found, {
  Duration limit = const Duration(seconds: 20),
}) async {
  var t = Duration.zero;
  while (!found() && t < limit) {
    await tester.pump(const Duration(milliseconds: 100));
    t += const Duration(milliseconds: 100);
  }
  return t;
}

void main() {
  // spec: app-shell/chats-list
  testWidgets('rows are ordered by last activity; the lobby is not pinned; a '
      'chat with no message sorts last among the active; a closed DM stays at '
      'the bottom', (tester) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now - _hour
      ..groupChats = [
        group(100, 'Weekend', at: _now - 26 * _hour),
        group(101, 'Quiet'),
      ]
      ..dmChats = [
        dm(1, bob, at: _now - 1000),
        dm(2, carol, at: _now - 100 * _hour, closed: true),
      ];
    await openHome(tester, core);
    expect(titles(tester), ['Bobby', '#lobby', 'Weekend', 'Quiet', 'carol']);
  });

  // spec: app-shell/chats-list
  testWidgets('the lobby keeps its distinct look when it sorts below a DM', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..lobbyLastMessageAtMs = _now - 5 * _hour
      ..dmChats = [dm(1, bob, at: _now)];
    await openHome(tester, core);
    final tiles = tester.widgetList<ListTile>(find.byType(ListTile)).toList();
    expect(tiles.map(tileTitle), ['Bobby', '#lobby']);
    expect(tiles[0].tileColor, isNull);
    expect(tiles[1].tileColor, isNotNull);
    expect(
      tester.widget<Text>(find.text('#lobby')).style?.fontStyle,
      FontStyle.italic,
    );
    expect(find.byKey(const Key('lobby-hash-tile')), findsOneWidget);
    expect(find.byKey(const Key('lobby-system-pill')), findsNothing);
  });

  // spec: app-shell/chats-list
  testWidgets('group and lobby avatars are distinct from a DM monogram', (
    tester,
  ) async {
    final core = aliceInGroup()
      ..groupChats = [group(100, 'Weekend', at: _now - _hour)]
      ..dmChats = [dm(1, bob, at: _now)];
    await openHome(tester, core);
    final weekend = find.byKey(const ValueKey('chat-100'));
    final bobRow = find.byKey(const ValueKey('chat-1'));
    // A group: the stacked avatar with a people glyph, no letter.
    expect(
      find.descendant(of: weekend, matching: find.byType(GroupAvatar)),
      findsOneWidget,
    );
    expect(
      find.descendant(of: weekend, matching: find.byIcon(Icons.groups)),
      findsOneWidget,
    );
    expect(
      find.descendant(of: weekend, matching: find.text('W')),
      findsNothing,
    );
    // The lobby: its own coral tile with a hash.
    final lobby = tester.widget<Container>(
      find.byKey(const Key('lobby-hash-tile')),
    );
    expect((lobby.decoration! as ShapeDecoration).color, lobbyTileColor);
    // A DM: one letter tile, no group stack or glyph.
    expect(
      find.descendant(of: bobRow, matching: find.byType(GroupAvatar)),
      findsNothing,
    );
    expect(
      find.descendant(of: bobRow, matching: find.text('B')),
      findsOneWidget,
    );
  });

  // spec: app-shell/chats-list
  testWidgets('a row is one compact line: the subtitle sits beside the name', (
    tester,
  ) async {
    final core = aliceInGroup()..dmChats = [dm(1, bob, at: _now)];
    core.receive(bob, 'see you at 5', chatId: 1, emitEvent: false);
    await openHome(tester, core);
    final name = tester.getCenter(find.text('Bobby'));
    final preview = tester.getCenter(
      find.byKey(const ValueKey('chat-preview-1')),
    );
    expect((name.dy - preview.dy).abs(), lessThan(4), reason: 'same line');
    expect(preview.dx, greaterThan(name.dx), reason: 'beside, after the name');
    expect(
      tester.getSize(find.byKey(const ValueKey('chat-1'))).height,
      lessThan(52),
      reason: 'compact',
    );
  });

  // spec: app-shell/chats-list
  testWidgets('a name too long for its share is shown whole on two lines, the '
      'preview flowing on after it', (tester) async {
    tester.view.physicalSize = const Size(600, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    const name = 'Saturday morning hiking and breakfast crew';
    final core = aliceInGroup()..groupChats = [group(100, name, at: _now)];
    core.receive(bob, 'bring water', chatId: 100, emitEvent: false);
    await openHome(tester, core);

    final nameText = find.text(name);
    expect(tester.widget<Text>(nameText).maxLines, 2);
    expect(
      tester.renderObject<RenderParagraph>(nameText).didExceedMaxLines,
      isFalse,
      reason: 'the whole name, not cut short',
    );
    final box = tester.getRect(nameText);
    final lineHeight = tester
        .renderObject<RenderParagraph>(nameText)
        .getFullHeightForCaret(const TextPosition(offset: 0));
    expect(box.height, greaterThan(lineHeight * 1.5), reason: 'two lines');
    // The preview continues after the name's last line, not beside line one.
    final preview = tester.getRect(
      find.byKey(const ValueKey('chat-preview-100')),
    );
    expect(preview.center.dy, greaterThan(box.center.dy));
  });

  // spec: app-shell/chats-list
  testWidgets('a DM whose peer has an about rotates preview -> about -> '
      'preview; the order, time and unread stay put', (tester) async {
    final core = aliceInGroup()
      ..profiles = {
        'bob@chat': const ProfileInfo(
          displayName: 'Bobby',
          about: 'coffee and code',
        ),
        'carol@chat': const ProfileInfo(displayName: 'Carol'),
      }
      ..dmChats = [
        dm(1, bob, at: _now, unread: 2),
        dm(2, carol, at: _now - _hour),
      ]
      ..groupChats = [group(100, 'Weekend', at: _now - 2 * _hour)];
    core.receive(bob, 'see you at 5', chatId: 1, emitEvent: false);
    core.receive(carol, 'lunch?', chatId: 2, emitEvent: false);
    core.receive(bob, 'weekend plan', chatId: 100, emitEvent: false);
    await openHome(tester, core);

    final preview = find.byKey(const ValueKey('chat-preview-1'));
    final about = find.byKey(const ValueKey('chat-about-1'));
    final time = tester.widget<Text>(find.byKey(const ValueKey('chat-time-1')));
    final order = titles(tester);

    // Opens on the last message.
    expect(preview, findsOneWidget);
    expect(about, findsNothing);

    // Then drifts to the about (italic) within the initial delay window...
    final firstSwitch = await pumpUntil(
      tester,
      () => about.evaluate().isNotEmpty,
    );
    expect(about, findsOneWidget);
    expect(firstSwitch, lessThanOrEqualTo(rotateInitialDelay.max + rotateFade));
    expect(tester.widget<Text>(about).style?.fontStyle, FontStyle.italic);
    await tester.pump(rotateFade * 2);
    expect(preview, findsNothing);

    // ...and back to the preview, repeating.
    final back = await pumpUntil(tester, () => preview.evaluate().isNotEmpty);
    expect(preview, findsOneWidget);
    expect(back, lessThanOrEqualTo(rotateInterval.max + rotateFade));

    // The rotation never reorders rows or touches the time / unread.
    expect(titles(tester), order);
    expect(
      tester.widget<Text>(find.byKey(const ValueKey('chat-time-1'))).data,
      time.data,
    );
    expect(find.byKey(const ValueKey('chat-unread-1')), findsOneWidget);
  });

  // spec: app-shell/chats-list
  testWidgets('rows rotate on staggered timers, not in unison', (tester) async {
    final core = aliceInGroup()
      ..profiles = {
        'bob@chat': const ProfileInfo(displayName: 'Bobby', about: 'one'),
        'carol@chat': const ProfileInfo(displayName: 'Carol', about: 'two'),
      }
      ..dmChats = [dm(1, bob, at: _now), dm(2, carol, at: _now - _hour)];
    core.receive(bob, 'hi', chatId: 1, emitEvent: false);
    core.receive(carol, 'yo', chatId: 2, emitEvent: false);
    await openHome(tester, core);
    final a = find.byKey(const ValueKey('chat-about-1'));
    final b = find.byKey(const ValueKey('chat-about-2'));
    final first = await pumpUntil(
      tester,
      () => a.evaluate().isNotEmpty || b.evaluate().isNotEmpty,
    );
    final second = await pumpUntil(
      tester,
      () => a.evaluate().isNotEmpty && b.evaluate().isNotEmpty,
    );
    expect(second, greaterThan(Duration.zero), reason: 'not at the same tick');
    expect(first, lessThan(rotateInitialDelay.max + rotateFade));
  });

  // spec: app-shell/chats-list
  testWidgets('a DM with no about, and a named group, show the preview and '
      'never rotate; the lobby shows its fixed label', (tester) async {
    final core = aliceInGroup()
      ..profiles = {'carol@chat': const ProfileInfo(displayName: 'Carol')}
      ..dmChats = [dm(2, carol, at: _now)]
      ..groupChats = [group(100, 'Weekend', at: _now - _hour)];
    core.receive(carol, 'lunch?', chatId: 2, emitEvent: false);
    core.receive(bob, 'weekend plan', chatId: 100, emitEvent: false);
    core.receive(bob, 'lobby chatter', chatId: 0, emitEvent: false);
    await openHome(tester, core);

    for (var i = 0; i < 20; i++) {
      await tester.pump(const Duration(seconds: 2));
      expect(find.text('lunch?'), findsOneWidget);
      expect(find.textContaining('weekend plan'), findsOneWidget);
    }
    expect(find.byType(RotatingSubtitle), findsNothing);
    // The lobby: a fixed label, not its newest message.
    expect(find.text(lobbySubtitle), findsOneWidget);
    expect(find.textContaining('lobby chatter'), findsNothing);
  });
}
