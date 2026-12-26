// pet-reactions: Double tap to react; Single taps are not delayed.
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/image_bubble.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/chat/reactions.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'message_actions_test.dart' as actions show group;

const text = 'We got the tickets!';

/// The poses the app asked the core to react with, in order.
class ReactingCore extends FakeCoreService {
  ReactingCore() : super(storedUser: alice) {
    final group = actions.group();
    memberDevices = group.memberDevices;
    displayNames = group.displayNames;
  }

  final List<ReactionPose> reacted = [];

  @override
  Future<void> react(int chatId, int id, ReactionPose pose) {
    reacted.add(pose);
    return super.react(chatId, id, pose);
  }
}

/// Two taps at [at], [gap] apart.
Future<void> doubleTapAt(
  WidgetTester tester,
  Offset at, {
  Duration gap = const Duration(milliseconds: 100),
}) async {
  await tester.tapAt(at);
  await tester.pump(gap);
  await tester.tapAt(at);
  await settle(tester);
}

Future<void> doubleTap(WidgetTester tester, Finder target) =>
    doubleTapAt(tester, tester.getCenter(target));

ReactionView own(ReactionPose pose) =>
    ReactionView(user: alice, own: true, pose: pose);

List<ReactionPose> shown(WidgetTester tester) => [
  for (final pet in tester.widgetList<ReactionPet>(find.byType(ReactionPet)))
    pet.pose,
];

void main() {
  late ReactingCore core;

  Future<void> open(WidgetTester tester) async {
    core = ReactingCore();
    await openApp(tester, core);
  }

  // spec: pet-reactions/double-tap-to-react
  testWidgets('a double tap adds the heart and another takes it off', (
    tester,
  ) async {
    await open(tester);
    core.receive(bob, text);
    await settle(tester);
    final haptics = <Object?>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'HapticFeedback.vibrate') {
          haptics.add(call.arguments);
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );

    await doubleTap(tester, find.text(text));
    expect(core.reacted, [ReactionPose.heart]);
    expect(shown(tester), [ReactionPose.heart]);
    expect(haptics, ['HapticFeedbackType.lightImpact']);

    await doubleTap(tester, find.text(text));
    expect(core.reacted, [ReactionPose.heart, ReactionPose.heart]);
    expect(shown(tester), isEmpty);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('the heart replaces another reaction of hers', (tester) async {
    await open(tester);
    final message = core.receive(bob, text);
    core.setReactions(message.id, [own(ReactionPose.thumbsUp)]);
    await settle(tester);

    await doubleTap(tester, find.text(text));
    expect(shown(tester), [ReactionPose.heart]);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('her own message takes it once the server accepted it', (
    tester,
  ) async {
    await open(tester);
    final id = await core.sendMessageIn(0, text);
    core.emit(CoreEvent.message(message: core.messages.last));
    await settle(tester);

    await doubleTap(tester, find.text(text));
    expect(core.reacted, isEmpty);

    final m = core.messages.last;
    core.messages = [
      ChatMessage(
        id: id,
        chatId: m.chatId,
        sender: m.sender,
        senderDevice: m.senderDevice,
        outgoing: true,
        ownUser: true,
        body: m.body,
        mentions: m.mentions,
        mentionsMe: false,
        sentAtMs: 1,
        acceptedAtMs: 2,
        status: const SendState.accepted(),
      ),
    ];
    core.emit(CoreEvent.reactionsChanged(chatId: m.chatId));
    await settle(tester);
    await doubleTap(tester, find.text(text));
    expect(core.reacted, [ReactionPose.heart]);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('a deleted message does not react', (tester) async {
    await open(tester);
    final message = core.receive(bob, text);
    await core.deleteMessage(0, message.id);
    core.emit(CoreEvent.reactionsChanged(chatId: 0));
    await settle(tester);

    await doubleTap(tester, find.textContaining(deletedText));
    expect(core.reacted, isEmpty);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('two slow taps, or taps far apart, do not react', (tester) async {
    await open(tester);
    core.receive(bob, List.filled(12, text).join(' '));
    await settle(tester);
    final bubble = find.textContaining(text);

    await doubleTapAt(
      tester,
      tester.getCenter(bubble),
      gap: const Duration(seconds: 1),
    );
    expect(core.reacted, isEmpty);

    await tester.pump(kDoubleTapTimeout);
    final box = tester.getRect(bubble);
    await tester.tapAt(box.topLeft + const Offset(8, 8));
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tapAt(box.bottomLeft + Offset(box.width - 60, -30));
    await settle(tester);
    expect(core.reacted, isEmpty);
  });

  // spec: pet-reactions/double-tap-to-react
  testWidgets('screen readers get no tap action from it', (tester) async {
    final semantics = tester.ensureSemantics();
    await open(tester);
    core.receive(bob, text);
    await settle(tester);
    final words = tester.getSemantics(find.text(text));
    final message = words.parent!.getSemanticsData();
    expect(message.hasAction(SemanticsAction.longPress), isTrue);
    expect(message.hasAction(SemanticsAction.tap), isFalse);
    expect(words.getSemanticsData().hasAction(SemanticsAction.tap), isFalse);
    semantics.dispose();
  });

  // spec: pet-reactions/single-taps-are-not-delayed
  testWidgets('a link opens its sheet at once and never reacts', (
    tester,
  ) async {
    await open(tester);
    core.receive(bob, 'see https://example.com/x');
    await settle(tester);

    await tester.tapOnText(find.textRange.ofSubstring('https://example.com/x'));
    await tester.pump();
    expect(find.byKey(const Key('link-url')), findsOneWidget);
    await settle(tester);
    expect(core.reacted, isEmpty);
  });

  // spec: pet-reactions/single-taps-are-not-delayed
  testWidgets('a picture opens at once; its caption takes the double tap', (
    tester,
  ) async {
    await open(tester);
    core.receiveImage(bob, caption: 'on the roof');
    await settle(tester);

    await doubleTap(tester, find.text('on the roof'));
    expect(core.reacted, [ReactionPose.heart]);
    expect(find.byType(ImageViewer), findsNothing);

    // The first tap downloads the picture, the next one opens it.
    final picture = find.byKey(const Key('image-bubble'));
    await tap(tester, picture);
    await tester.tap(picture);
    await tester.pump();
    await tester.pump();
    expect(find.byType(ImageViewer), findsOneWidget);
    await settle(tester);
    expect(core.reacted, [ReactionPose.heart]);
  });

  // spec: pet-reactions/single-taps-are-not-delayed
  testWidgets('the reactions under a message open their list at once', (
    tester,
  ) async {
    await open(tester);
    final message = core.receive(bob, text);
    core.setReactions(message.id, [own(ReactionPose.sad)]);
    await settle(tester);

    await tester.tap(find.byType(ReactionStrip));
    await tester.pump();
    expect(find.byKey(const ValueKey('reactor-alice@chat')), findsOneWidget);
    await settle(tester);
    expect(core.reacted, isEmpty);
  });
}
