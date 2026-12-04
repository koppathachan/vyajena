// app-shell: Conversation day separators (change `conversation-day-separators`):
// a centered header when the calendar day changes between messages, each
// message keeping only its clock time, beside the unread divider.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/time_text.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

/// A received message from Bob accepted at [at].
ChatMessage at(int id, String text, DateTime at) => ChatMessage(
  id: id,
  chatId: 0,
  sender: bob,
  senderDevice: 'cd34',
  outgoing: false,
  ownUser: false,
  body: ChatBody.text(text: text),
  mentions: const [],
  mentionsMe: false,
  acceptedAtMs: at.millisecondsSinceEpoch,
);

DateTime daysAgo(int days, {int hour = 9, int minute = 5}) {
  final n = DateTime.now();
  return DateTime(n.year, n.month, n.day - days, hour, minute);
}

Finder separator(int id) => find.byKey(ValueKey('day-separator-$id'));

void main() {
  // spec: app-shell/conversation-day-separators
  testWidgets('a header appears when the day changes; each message shows only '
      'its clock time', (tester) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        at(1, 'one', daysAgo(1, hour: 21, minute: 40)),
        at(2, 'two', daysAgo(1, hour: 21, minute: 42)),
        at(3, 'three', daysAgo(0, hour: 0, minute: 5)),
      ]
      ..readMarks[0] = 3;
    await openApp(tester, core);

    // One header per day, above that day's first message.
    expect(
      find.descendant(of: separator(1), matching: find.text('Yesterday')),
      findsOneWidget,
    );
    expect(separator(2), findsNothing);
    expect(
      find.descendant(of: separator(3), matching: find.text('Today')),
      findsOneWidget,
    );
    expect(
      tester.getTopLeft(separator(1)).dy,
      lessThan(tester.getTopLeft(find.text('one')).dy),
    );
    expect(
      tester.getTopLeft(find.text('two')).dy,
      lessThan(tester.getTopLeft(separator(3)).dy),
    );
    expect(
      tester.getTopLeft(separator(3)).dy,
      lessThan(tester.getTopLeft(find.text('three')).dy),
    );
    // Centered.
    final screen = tester.getSize(find.byType(Scaffold).first).width;
    expect((tester.getCenter(separator(1)).dx - screen / 2).abs(), lessThan(2));

    // The footer is the clock time alone: no day word in it.
    final context = tester.element(find.text('three'));
    final clock = clockText(
      context,
      daysAgo(0, hour: 0, minute: 5).millisecondsSinceEpoch,
    );
    final time = tester.widget<Text>(find.byKey(const ValueKey('time-3')));
    expect(time.data, clock);
    expect(time.data, isNot(contains('Today')));
  });

  // spec: app-shell/conversation-day-separators
  testWidgets('a weekday name within the week, the full date beyond it', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        at(1, 'old', daysAgo(21)),
        at(2, 'recent', daysAgo(3)),
        at(3, 'now', daysAgo(0)),
      ]
      ..readMarks[0] = 3;
    await openApp(tester, core);

    const names = [
      'Monday',
      'Tuesday',
      'Wednesday',
      'Thursday',
      'Friday',
      'Saturday',
      'Sunday',
    ];
    final recent = names[daysAgo(3).weekday - 1];
    expect(
      find.descendant(of: separator(2), matching: find.text(recent)),
      findsOneWidget,
    );
    final context = tester.element(find.text('old'));
    final full = MaterialLocalizations.of(
      context,
    ).formatShortDate(daysAgo(21));
    expect(
      find.descendant(of: separator(1), matching: find.text(full)),
      findsOneWidget,
    );
  });

  // spec: app-shell/conversation-day-separators
  testWidgets('the separator and the unread divider both show, each in its '
      'place', (tester) async {
    final core = FakeCoreService(storedUser: alice)
      ..messages = [
        at(1, 'read', daysAgo(1)),
        at(2, 'fresh', daysAgo(0, hour: 0, minute: 1)),
        at(3, 'fresher', daysAgo(0, hour: 0, minute: 2)),
      ]
      ..readMarks[0] = 1;
    await openApp(tester, core);

    final divider = find.byKey(const Key('unread-divider'));
    expect(divider, findsOneWidget);
    expect(separator(2), findsOneWidget);
    // Day header, then the unread divider, then the first unread message.
    expect(
      tester.getTopLeft(separator(2)).dy,
      lessThan(tester.getTopLeft(divider).dy),
    );
    expect(
      tester.getTopLeft(divider).dy,
      lessThan(tester.getTopLeft(find.text('fresh')).dy),
    );
  });

  // spec: app-shell/conversation-day-separators
  testWidgets('the list and the separators share one relative-day rule', (
    tester,
  ) async {
    await openApp(tester, FakeCoreService(storedUser: alice));
    final context = tester.element(find.byType(Scaffold).first);
    final now = DateTime(2026, 12, 3, 10);
    int ms(DateTime d) => d.millisecondsSinceEpoch;
    expect(dayLabel(context, ms(DateTime(2026, 12, 3, 8)), now: now), 'Today');
    expect(dayLabel(context, ms(DateTime(2026, 12, 2, 23)), now: now), 'Yesterday');
    expect(listTimeText(context, ms(DateTime(2026, 12, 2, 23)), now: now), 'Yesterday');
    // Three days back is a Monday: Monday in full, "Mon" in the list.
    expect(dayLabel(context, ms(DateTime(2026, 11, 30, 9)), now: now), 'Monday');
    expect(listTimeText(context, ms(DateTime(2026, 11, 30, 9)), now: now), 'Mon');
    expect(dayLabel(context, ms(DateTime(2026, 11, 12, 9)), now: now), listTimeText(context, ms(DateTime(2026, 11, 12, 9)), now: now));
  });
}
