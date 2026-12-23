// polaroid-cards (change `channels-tab-and-cards`): the polaroid in a channel
// and the New card screen, over the fake core.
import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:url_launcher_platform_interface/url_launcher_platform_interface.dart'
    show PreferredLaunchMode, UrlLauncherPlatform;
import 'package:vyajena/chat/chat_preview.dart';
import 'package:vyajena/chat/new_card_screen.dart';
import 'package:vyajena/chat/polaroid.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'dms_test.dart' show aliceInGroup;
import 'links_test.dart' show FakeLauncher;

const song = 'https://open.spotify.com/track/1';

CardView card({String? link = song, String? note, int tilt = 2500}) => CardView(
  link: link == null ? null : FakeCoreService.cardLink(link),
  note: note,
  tiltMillidegrees: tilt,
);

final polaroid = find.byKey(const Key('polaroid'));
final openButton = find.byKey(const Key('card-open'));
final note = find.byKey(const Key('card-note-text'));
final captionField = find.byKey(const Key('card-caption'));
final linkField = find.byKey(const Key('card-link'));
final post = find.byKey(const Key('card-post'));

/// Taps the paper under the picture, away from the button.
Future<void> flip(WidgetTester tester) async {
  await tester.tapAt(tester.getCenter(polaroid) + const Offset(0, 135));
  for (var i = 0; i < 10; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> openNewCard(WidgetTester tester) async {
  await tap(tester, find.byKey(const Key('attach-image')));
  await tap(tester, find.byKey(const Key('attach-card')));
}

String textIn(WidgetTester tester, Finder field) =>
    tester.widget<TextField>(field).controller!.text;

({int chatId, Uint8List? picture, String? caption, String? link, String? note})
posted(FakeCoreService core) =>
    core.args['sendCard']!
        as ({
          int chatId,
          Uint8List? picture,
          String? caption,
          String? link,
          String? note,
        });

void main() {
  late FakeLauncher launcher;
  late UrlLauncherPlatform original;

  setUp(() {
    original = UrlLauncherPlatform.instance;
    launcher = FakeLauncher();
    UrlLauncherPlatform.instance = launcher;
  });
  tearDown(() => UrlLauncherPlatform.instance = original);

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('a card shows its front, turns over on a tap and back again', (
    tester,
  ) async {
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(
      bob,
      caption: 'Night & Day',
      card: card(note: 'for the drive home'),
    );
    await settle(tester);
    expect(find.text('Night & Day'), findsOneWidget);
    expect(find.text('open.spotify.com'), findsOneWidget);
    expect(openButton, findsOneWidget);
    expect(note, findsNothing);
    expect(find.byKey(const Key('card-picture')), findsOneWidget);

    await flip(tester);
    expect(find.text('for the drive home'), findsOneWidget);
    expect(find.byKey(const Key('card-sender')), findsOneWidget);
    expect(openButton, findsNothing);
    expect(launcher.launched, isEmpty);

    await flip(tester);
    expect(note, findsNothing);
    expect(openButton, findsOneWidget);
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('the button opens the link outside the app and does not flip', (
    tester,
  ) async {
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(bob, card: card());
    await settle(tester);
    expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
    await tap(tester, openButton);

    expect(launcher.launched.single.url, song);
    expect(
      launcher.launched.single.options.mode,
      PreferredLaunchMode.externalApplication,
    );
    expect(openButton, findsOneWidget);
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('another site shows an open symbol; no link, no button; a link '
      'nothing opens says so', (tester) async {
    UrlLauncherPlatform.instance = FakeLauncher(canHandle: false);
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(bob, card: card(link: null));
    await settle(tester);
    expect(openButton, findsNothing);
    expect(find.byKey(const Key('card-host')), findsNothing);

    core.receiveImage(bob, card: card(link: 'https://example.com/a'));
    await settle(tester);
    expect(find.byIcon(Icons.open_in_new), findsOneWidget);
    await tap(tester, openButton);
    expect(find.text("Couldn't open example.com"), findsOneWidget);
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  for (final (what, caption, link, expected) in [
    (
      'a song',
      'Pavizha Mazha',
      song,
      'Pavizha Mazha\nListen on open.spotify.com',
    ),
    ('another site', null, 'https://example.com/a', 'See it on example.com'),
    ('a photo with a caption', 'Goa', null, 'Goa'),
    ('a bare photo', null, null, cardNoNoteText),
  ]) {
    testWidgets('without a note the back of $what still says something, apart '
        'from written words', (tester) async {
      final semantics = tester.ensureSemantics();
      final core = await openApp(tester, aliceInGroup());
      core.receiveImage(
        bob,
        caption: caption,
        card: card(link: link),
      );
      await settle(tester);
      await flip(tester);
      final text = tester.widget<Text>(note);
      expect(text.data, expected);
      expect(text.style!.color, isNot(const Color(0xFF1A1A1A)));
      expect(
        find.bySemanticsLabel(RegExp(RegExp.escape(expected))),
        findsWidgets,
      );
      semantics.dispose();
    });
  }

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('with reduced motion the sides swap at once', (tester) async {
    reduceMotion(tester);
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(bob, card: card(note: 'hello'));
    await settle(tester);
    await tester.tapAt(tester.getCenter(polaroid) + const Offset(0, 135));
    await tester.pump();
    expect(note, findsOneWidget);
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('a screen reader hears the side shown and has both actions; a '
      'long press opens the message menu', (tester) async {
    final semantics = tester.ensureSemantics();
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(
      bob,
      caption: 'Night & Day',
      card: card(note: 'hello'),
    );
    await settle(tester);
    final front = find.semantics.byLabel('Card. Night & Day. open.spotify.com');
    expect(front, findsOne);
    expect(find.semantics.byLabel('Play on open.spotify.com'), findsOne);
    tester.semantics.tap(front);
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(
      find.semantics.byLabel(RegExp(r'^Back of the card\. hello')),
      findsOne,
    );
    semantics.dispose();

    await tester.longPress(polaroid);
    await settle(tester);
    expect(find.text('Reply'), findsOneWidget);
  });

  // spec: polaroid-cards/every-card-has-its-own-tilt
  testWidgets('each card is turned by its own tilt', (tester) async {
    final core = await openApp(tester, aliceInGroup());
    double angle() {
      final box = tester.renderObject<RenderBox>(polaroid);
      final a = box.localToGlobal(Offset.zero);
      final b = box.localToGlobal(const Offset(100, 0));
      return math.atan2(b.dy - a.dy, b.dx - a.dx) * 180 / math.pi;
    }

    core.receiveImage(bob, card: card(tilt: -1500));
    await settle(tester);
    expect(angle(), closeTo(-1.5, 0.01));
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('long text at the largest text size overflows nothing', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(320, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.platformDispatcher.textScaleFactorTestValue = 3;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    final core = await openApp(tester, aliceInGroup());
    core.receiveImage(
      bob,
      caption: 'പാട്ട് ' * 8,
      card: card(note: 'a long note ' * 16),
    );
    await settle(tester);
    expect(tester.takeException(), isNull);
    await flip(tester);
    expect(note, findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  testWidgets('a picture that did not load is asked for again; an expired one '
      'says so', (tester) async {
    final core = aliceInGroup();
    core.fails['downloadImage'] = const CoreError(
      kind: CoreErrorKind.offline,
      message: 'offline',
    );
    await openApp(tester, core);
    core.receiveImage(bob, card: card());
    await settle(tester);
    core.fails.clear();
    await tap(tester, find.byKey(const Key('card-retry')));
    expect(find.byKey(const Key('card-picture')), findsOneWidget);

    core.receiveImage(bob, card: card(), expired: true);
    await settle(tester);
    expect(find.byKey(const Key('media-expired')), findsOneWidget);
  });

  // spec: app-ui/chat-list
  // spec: polaroid-cards/a-card-flips-and-opens-its-link
  test('a card without a caption is called Card in the chat list', () {
    final core = aliceInGroup();
    expect(previewOf(core.receiveImage(bob, card: card())).text, cardQuote);
    expect(previewOf(core.receiveImage(bob)).text, 'Photo');
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  // spec: polaroid-cards/post-a-card-in-a-channel
  testWidgets('a pasted link fills in the card, which posts to the channel', (
    tester,
  ) async {
    final picture = FakeCoreService.blurPng;
    final core = aliceInGroup()
      ..cardPages[song] = CardDefaultsView(
        caption: 'Night & Day',
        picture: picture,
      );
    await openApp(tester, core);
    await openNewCard(tester);
    expect(find.text(cardSiteNotice), findsOneWidget);
    await tester.enterText(linkField, song);
    await settle(tester);
    expect(core.args['cardFromLink'], song);
    expect(textIn(tester, captionField), 'Night & Day');
    expect(find.byKey(const Key('new-card-picture')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('card-note')), 'listen');
    await tap(tester, post);

    expect(posted(core), (
      chatId: 0,
      picture: picture,
      caption: 'Night & Day',
      link: song,
      note: 'listen',
    ));
    expect(core.calls.where((c) => c == 'cardFromLink'), hasLength(1));
    expect(find.byType(NewCardScreen), findsNothing);
    expect(polaroid, findsOneWidget);
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('the notice about the site stays above the keyboard', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await openApp(tester, aliceInGroup());
    await openNewCard(tester);
    tester.view.viewInsets = const FakeViewPadding(bottom: 336);
    await tap(tester, linkField);
    await settle(tester);
    expect(
      tester.getBottomLeft(find.text(cardSiteNotice)).dy,
      lessThanOrEqualTo(844 - 336),
    );
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('text typed while the page loads stays, and so does a picture '
      'the user removed', (tester) async {
    final gate = Completer<void>();
    final core = aliceInGroup()
      ..cardGate = gate
      ..cardPages[song] = CardDefaultsView(
        caption: 'Night & Day',
        picture: FakeCoreService.blurPng,
      );
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(linkField, song);
    await tester.pump();
    expect(find.byKey(const Key('new-card-loading')), findsOneWidget);
    await tester.enterText(captionField, 'my words');
    gate.complete();
    await settle(tester);
    expect(textIn(tester, captionField), 'my words');
    await tap(tester, find.byKey(const Key('card-remove-picture')));
    await tap(tester, post);
    expect(posted(core).caption, 'my words');
    expect(posted(core).picture, isNull);
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  // spec: polaroid-cards/post-a-card-in-a-channel
  testWidgets('a link that gives nothing leaves the screen usable, and a link '
      'that is not https is refused', (tester) async {
    final core = aliceInGroup();
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(linkField, 'http://example.com');
    await settle(tester);
    expect(find.text('The link must start with https://.'), findsOneWidget);
    await tap(tester, post);
    expect(core.calls, isNot(contains('sendCard')));

    await tester.enterText(linkField, '');
    await settle(tester);
    await tester.enterText(linkField, 'https://example.com/nothing');
    await settle(tester);
    expect(find.text(cardNothingFoundText), findsOneWidget);
    await tester.enterText(captionField, 'mine');
    await tap(tester, post);
    expect(posted(core).caption, 'mine');
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('a link typed by hand is fetched only once it is whole', (
    tester,
  ) async {
    final core = aliceInGroup();
    await openApp(tester, core);
    await openNewCard(tester);
    for (final typed in ['https:/', 'https://e', 'https://ex.com']) {
      await tester.enterText(linkField, typed);
    }
    await settle(tester);
    expect(core.calls, isNot(contains('cardFromLink')));
    await tester.testTextInput.receiveAction(TextInputAction.next);
    await settle(tester);
    expect(core.args['cardFromLink'], 'https://ex.com');
  });

  // spec: polaroid-cards/post-a-card-in-a-channel
  testWidgets('caption and note stop at their limits, counted as the core '
      'counts them', (tester) async {
    final core = aliceInGroup();
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(captionField, '👩‍👩‍👧' * 30);
    await tester.enterText(find.byKey(const Key('card-note')), 'a' * 300);
    expect(textIn(tester, captionField).runes, hasLength(maxCardCaptionChars));
    expect(
      textIn(tester, find.byKey(const Key('card-note'))),
      hasLength(maxCardNoteChars),
    );
  });
}
