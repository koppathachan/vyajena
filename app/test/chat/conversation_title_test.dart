// app-shell: Conversation screen (change `conversation-title-shrink`): the app
// bar title wraps to at most three lines, shrinks only to a readable floor,
// caps and ellipsises an over-long name, and there is no members/presence
// subtitle.
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/chat/chat_screen.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import 'dms_test.dart' show aliceInGroup, dmWithBob;
import 'groups_test.dart' as g;

Finder title() => find.byKey(const Key('conversation-title'));

/// Opens the group [name] over a phone-sized screen of [width].
Future<void> openNamedGroup(
  WidgetTester tester,
  String name, {
  double width = 400,
}) async {
  tester.view.physicalSize = Size(width, 800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final core = aliceInGroup()
    ..groupChats = [g.group(100, name)]
    ..groupMemberDevices = {
      100: const [
        MemberDevice(user: akira, device: '01'),
        MemberDevice(user: alice, device: '02'),
      ],
    };
  await openHome(tester, core);
  await tap(tester, find.byKey(const ValueKey('chat-100')));
}

double sizeOf(WidgetTester tester) =>
    tester.widget<Text>(title()).style!.fontSize!;

void main() {
  // spec: app-shell/conversation-screen
  testWidgets('a short name keeps the app bar\'s own size, on up to three '
      'lines, with no subtitle', (tester) async {
    await openNamedGroup(tester, 'Weekend', width: 800);
    expect(tester.widget<Text>(title()).data, 'Weekend');
    expect(tester.widget<Text>(title()).maxLines, 3);
    expect(sizeOf(tester), greaterThan(titleFloorSize));
    expect(find.byKey(const Key('conversation-subtitle')), findsNothing);
    expect(find.textContaining('member'), findsNothing);
  });

  // spec: app-shell/conversation-screen
  testWidgets('a name too long for two lines at full size shrinks, never '
      'below the floor, and stays within three lines', (tester) async {
    const name = 'Saturday morning hiking and breakfast crew';
    await openNamedGroup(tester, name, width: 360);
    final text = tester.widget<Text>(title());
    expect(text.maxLines, 3);
    expect(text.overflow, TextOverflow.ellipsis);
    expect(text.data, name, reason: 'under the cap, shown whole');
    final size = sizeOf(tester);
    expect(size, lessThan(20), reason: 'shrunk to fit');
    expect(size, greaterThanOrEqualTo(titleFloorSize));
    // At most three lines tall.
    final lines = tester.getSize(title()).height / (size * 1.1);
    expect(lines, lessThanOrEqualTo(3.05));
  });

  // spec: app-shell/conversation-screen
  testWidgets('a name past the cap is cut and ends in an ellipsis; the size '
      'stops at the floor', (tester) async {
    final name = List.generate(30, (i) => 'word$i').join(' ');
    await openNamedGroup(tester, name, width: 320);
    final text = tester.widget<Text>(title());
    expect(text.data!.characters.length, titleMaxChars);
    expect(text.data!.endsWith('…'), isTrue);
    expect(name.startsWith(text.data!.substring(0, titleMaxChars - 1)), isTrue);
    expect(sizeOf(tester), greaterThanOrEqualTo(titleFloorSize));
    expect(find.byKey(const Key('conversation-subtitle')), findsNothing);
  });

  // spec: app-shell/conversation-screen
  testWidgets('a name within the cap that the wide heading font cannot fit at '
      'the floor switches to the body font and is shown whole', (tester) async {
    const name = 'Saturday morning hiking and breakfast crew';
    // A heading font wider per letter than the body (as the pixel font is):
    // the exaggerated letter-spacing makes it overflow three lines even at the
    // floor, while the body font — which resets letter-spacing to 0 — still
    // fits this width, so the fallback is exercised.
    await tester.pumpWidget(
      MaterialApp(
        theme: themeFor(AppTheme.arcadeMax, Brightness.light),
        home: const Center(
          child: SizedBox(
            width: 300,
            child: DefaultTextStyle(
              style: TextStyle(
                fontFamily: pixelFont,
                fontSize: 20,
                letterSpacing: 30,
              ),
              child: ShrinkingTitle(name),
            ),
          ),
        ),
      ),
    );
    final text = tester.widget<Text>(title());
    expect(text.data, name, reason: 'not cut short');
    expect(text.style!.fontFamily, bodyFont);
    expect(text.style!.fontSize, greaterThanOrEqualTo(titleFloorSize));
    expect(
      tester.renderObject<RenderParagraph>(title()).didExceedMaxLines,
      isFalse,
      reason: 'the whole name fits on three lines, no ellipsis',
    );
  });

  // spec: app-shell/conversation-screen
  testWidgets('a name that fits keeps the heading font', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Center(
          child: SizedBox(
            width: 400,
            child: DefaultTextStyle(
              style: TextStyle(fontFamily: pixelFont, fontSize: 20),
              child: ShrinkingTitle('Weekend'),
            ),
          ),
        ),
      ),
    );
    final style = tester.widget<Text>(title()).style!;
    expect(style.fontFamily, pixelFont);
    expect(style.fontSize, 20);
  });

  // spec: app-shell/conversation-screen
  testWidgets('a DM shows the peer name as the title and no subtitle line', (
    tester,
  ) async {
    final core = aliceInGroup()..dmChats = [dmWithBob()];
    await openHome(tester, core);
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    expect(tester.widget<Text>(title()).data, 'Bobby');
    expect(tester.widget<Text>(title()).maxLines, 3);
    expect(find.byKey(const Key('conversation-subtitle')), findsNothing);
    expect(find.text('bob'), findsNothing, reason: 'no username under it');
  });
}
