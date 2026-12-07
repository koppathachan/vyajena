// app-ui: Reply with a voice message; Media reply preview (change
// `voice-replies`). The core/wire side is covered by
// client/tests/client/audio_content.rs; these exercise the composer and the
// bubble quote preview on a fake core.
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/chat/message_tile.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/fake_voice.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

/// Bob's device in a group of akhil, alice, bob and carol.
FakeCoreService groupAsBob() =>
    FakeCoreService(storedUser: bob)
      ..memberDevices = const [
        MemberDevice(user: akhil, device: '01'),
        MemberDevice(user: alice, device: '02'),
        MemberDevice(user: bob, device: '03'),
        MemberDevice(user: carol, device: '04'),
      ]
      ..displayNames = {
        'alice@chat': 'Ali (alice)',
        'bob@chat': 'Bobby (bob)',
        'carol@chat': 'carol',
        'akhil@chat': 'akhil',
      };

final composer = find.byKey(const Key('composer'));
final mic = find.byKey(const Key('record-voice'));
final sendVoice = find.byKey(const Key('send-voice'));
final replyBar = find.byKey(const Key('reply-bar'));

/// Holds the mic for [held], then releases, landing in the voice preview.
Future<void> record(
  WidgetTester tester, {
  Duration held = const Duration(seconds: 2),
}) async {
  final gesture = await tester.startGesture(tester.getCenter(mic));
  await tester.pump(const Duration(milliseconds: 50));
  await tester.pump(held);
  await gesture.up();
  await settle(tester);
}

/// The sendMessage arguments the fake recorded last (a text reply goes through
/// sendMessage, carrying its replyTo).
({String text, List<MentionSpan> mentions, int? replyTo}) lastSend(
  FakeCoreService core,
) =>
    core.args['sendMessage']!
        as ({String text, List<MentionSpan> mentions, int? replyTo});

/// The reply quote of the last message the fake holds.
ReplyQuote? lastReply(FakeCoreService core) => core.messages.last.reply;

void main() {
  group('reply with a voice message', () {
    // spec: app-ui/reply-with-a-voice-message
    testWidgets('the mic stays while a reply is pending and the field is empty', (
      tester,
    ) async {
      final core = groupAsBob();
      await openAppWithVoice(tester, core, FakeVoicePlugins());
      core.receive(alice, 'dinner at 8?');
      await settle(tester);

      await tester.drag(find.text('dinner at 8?'), const Offset(300, 0));
      await settle(tester);

      // The reply bar is up and the mic is still there (not only Send), so Bob
      // can answer with a voice note.
      expect(replyBar, findsOneWidget);
      expect(mic, findsOneWidget);
      expect(find.byTooltip('Send'), findsNothing);
    });

    // spec: app-ui/reply-with-a-voice-message
    testWidgets('recording with a reply pending sends a voice reply and clears '
        'the reply bar', (tester) async {
      final core = groupAsBob();
      await openAppWithVoice(
        tester,
        core,
        FakeVoicePlugins()..contents = Uint8List.fromList([9, 8, 7, 6, 5]),
      );
      final original = core.receiveAudio(alice);
      await settle(tester);

      // Swipe Alice's voice message to reply, then record and send a voice note.
      await tester.drag(
        find.byKey(ValueKey('swipe-${original.id}')),
        const Offset(300, 0),
      );
      await settle(tester);
      expect(replyBar, findsOneWidget);

      await record(tester);
      await tap(tester, sendVoice);

      // The app sent a voice message answering Alice's original, and the reply
      // bar cleared exactly as a text reply does.
      expect(core.calls, contains('sendAudio'));
      expect(lastReply(core)?.originalId, original.id);
      expect(replyBar, findsNothing);
    });

    // spec: app-ui/reply-with-a-voice-message
    testWidgets('typing text while a reply is pending still makes a text reply', (
      tester,
    ) async {
      final core = groupAsBob();
      await openAppWithVoice(tester, core, FakeVoicePlugins());
      final original = core.receive(alice, 'dinner at 8?');
      await settle(tester);

      await tester.drag(find.text('dinner at 8?'), const Offset(300, 0));
      await settle(tester);
      await tester.enterText(composer, 'yes');
      await tester.pump();

      // Typing swaps the mic for Send: this stays a text reply.
      expect(mic, findsNothing);
      expect(find.byTooltip('Send'), findsOneWidget);

      await tap(tester, find.byTooltip('Send'));
      expect(lastSend(core).replyTo, original.id);
      expect(replyBar, findsNothing);
    });
  });

  group('media reply preview', () {
    // spec: app-ui/media-reply-preview
    testWidgets('the reply bar previews a voice original with a mic glyph and '
        'the duration', (tester) async {
      final core = groupAsBob();
      await openAppWithVoice(tester, core, FakeVoicePlugins());
      final original = core.receiveAudio(alice, durationMs: 7000);
      await settle(tester);

      await tester.drag(
        find.byKey(ValueKey('swipe-${original.id}')),
        const Offset(300, 0),
      );
      await settle(tester);

      expect(replyBar, findsOneWidget);
      expect(
        find.descendant(of: replyBar, matching: find.byIcon(Icons.mic)),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: replyBar,
          matching: find.textContaining('Voice message'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: replyBar, matching: find.textContaining('0:07')),
        findsOneWidget,
      );
    });

    // spec: app-ui/media-reply-preview
    testWidgets('a bubble previews a voice original this device does not hold', (
      tester,
    ) async {
      final core = groupAsBob();
      await openApp(tester, core);
      // Bob's reply quotes Alice's voice message; this device has no original
      // (originalId is null), yet the quote must still show the voice preview.
      core.receive(
        bob,
        'listen to this',
        reply: ReplyQuote(
          to: alice,
          quote: '',
          kind: ReplyKind.audio,
          durationMs: 7000,
          thumbhash: Uint8List(0),
          originalId: null,
          originalDeleted: false,
        ),
      );
      await settle(tester);

      final tile = find.ancestor(
        of: find.text('listen to this'),
        matching: find.byType(MessageTile),
      );
      expect(
        find.descendant(of: tile, matching: find.byIcon(Icons.mic)),
        findsOneWidget,
      );
      expect(
        find.descendant(of: tile, matching: find.textContaining('Voice message')),
        findsOneWidget,
      );
      expect(find.text(unsupportedText), findsNothing);
    });

    // spec: app-ui/media-reply-preview
    testWidgets('a bubble previews a picture original as a thumbnail this '
        'device does not hold', (tester) async {
      final core = groupAsBob();
      await openApp(tester, core);
      core.receive(
        bob,
        'nice shot',
        reply: ReplyQuote(
          to: alice,
          quote: '',
          kind: ReplyKind.image,
          durationMs: 0,
          thumbhash: Uint8List.fromList([1, 2, 3, 4, 5]),
          originalId: null,
          originalDeleted: false,
        ),
      );
      await settle(tester);

      final tile = find.ancestor(
        of: find.text('nice shot'),
        matching: find.byType(MessageTile),
      );
      // The ThumbHash renders as a blurred thumbnail image, and the caption-less
      // picture quote reads "Picture", never the placeholder.
      expect(
        find.descendant(of: tile, matching: find.byType(Image)),
        findsAtLeastNWidgets(1),
      );
      expect(
        find.descendant(of: tile, matching: find.text(pictureQuote)),
        findsOneWidget,
      );
      expect(find.text(unsupportedText), findsNothing);
    });

    // spec: app-ui/media-reply-preview
    testWidgets('an empty-quote media kind never shows the needs-a-newer-'
        'version placeholder', (tester) async {
      final core = groupAsBob();
      await openApp(tester, core);
      core.receive(
        bob,
        'empty-audio-quote',
        reply: ReplyQuote(
          to: alice,
          quote: '',
          kind: ReplyKind.audio,
          durationMs: 3000,
          thumbhash: Uint8List(0),
          originalId: null,
          originalDeleted: false,
        ),
      );
      core.receive(
        carol,
        'empty-image-quote',
        reply: ReplyQuote(
          to: alice,
          quote: '',
          kind: ReplyKind.image,
          durationMs: 0,
          thumbhash: Uint8List.fromList([1, 2, 3]),
          originalId: null,
          originalDeleted: false,
        ),
      );
      await settle(tester);

      // Neither empty-quote media reply falls back to the placeholder.
      expect(find.text(unsupportedText), findsNothing);
    });
  });
}
