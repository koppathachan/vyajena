// polaroid-cards (change `channels-tab-and-cards`): the polaroid in a channel
// and the New card screen, over the fake core.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:url_launcher_platform_interface/url_launcher_platform_interface.dart'
    show PreferredLaunchMode, UrlLauncherPlatform;
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/fire.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/card_style.dart';
import 'package:vyajena/chat/chat_preview.dart';
import 'package:vyajena/chat/new_card_screen.dart';
import 'package:vyajena/chat/polaroid.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';
import '../support/themes.dart';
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
final noteField = find.byKey(const Key('card-note'));
final post = find.byKey(const Key('card-post'));
final turnButton = find.byKey(const Key('card-turn'));
final loading = find.byKey(const Key('new-card-loading'));

String? hintIn(WidgetTester tester, Finder field) =>
    tester.widget<TextField>(field).decoration!.hintText;

/// Turns the new card over with its button.
Future<void> turn(WidgetTester tester) async {
  await tap(tester, turnButton);
  await finishTurn(tester);
}

Future<void> finishTurn(WidgetTester tester) async {
  for (var i = 0; i < 10; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

/// The new card on the screen, scaled as drawn.
Rect paperOf(WidgetTester tester) {
  final card = find.byKey(const Key('new-card'));
  return Rect.fromPoints(tester.getTopLeft(card), tester.getBottomRight(card));
}

void phone(WidgetTester tester, [Size size = const Size(390, 844)]) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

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

  group('Cartridge card', () {
    Future<FakeCoreService> openMax(WidgetTester tester) async {
      reduceMotion(tester);
      final core = aliceInGroup();
      await tester.pumpWidget(
        VyajenaApp(
          core: core,
          themeStore: MemoryThemeModeStore(ThemeMode.dark, Themes.arcadeMax),
        ),
      );
      await core.open();
      await settle(tester);
      await tap(tester, find.byKey(const ValueKey('chat-main')));
      return core;
    }

    final cartridge = find.byWidgetPredicate(
      (w) => w is CustomPaint && w.painter is CartridgePainter,
    );

    // spec: app-ui/cartridge-card
    testWidgets('it stands upright, turns over and opens its link', (
      tester,
    ) async {
      final core = await openMax(tester);
      core.receiveImage(
        bob,
        caption: 'Sunset drive',
        card: card(note: 'Play it loud', tilt: 2500),
      );
      await settle(tester);
      expect(cartridge, findsWidgets);
      final box = tester.renderObject<RenderBox>(polaroid);
      expect(
        box.localToGlobal(const Offset(100, 0)).dy,
        box.localToGlobal(Offset.zero).dy,
      );
      final caption = tester.widget<Text>(find.text('Sunset drive'));
      expect(caption.style!.fontFamily, pixelFont);
      await tap(tester, openButton);
      expect(launcher.launched.single.url, song);
      await flip(tester);
      expect(find.text('Play it loud'), findsOneWidget);
    });

    // spec: app-ui/cartridge-card
    testWidgets('the name and the time beside it have an outline, no plate', (
      tester,
    ) async {
      final core = await openMax(tester);
      final message = core.receiveImage(bob, card: card());
      await settle(tester);
      final time = find.byKey(ValueKey('time-${message.id}'));
      expect(tester.widget<Text>(time).style!.shadows, hasLength(8));
      expect(
        find.ancestor(of: time, matching: find.byType(FirePlate)),
        findsNothing,
      );
    });

    // spec: app-ui/cartridge-card
    testWidgets('the other themes keep the polaroid', (tester) async {
      final core = await openApp(tester, aliceInGroup());
      core.receiveImage(bob, card: card());
      await settle(tester);
      expect(cartridge, findsNothing);
    });

    // spec: app-ui/cartridge-card
    testWidgets('the largest text overflows nothing', (tester) async {
      phone(tester, const Size(320, 1000));
      tester.platformDispatcher.textScaleFactorTestValue = 3;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      final core = await openMax(tester);
      core.receiveImage(
        bob,
        caption: 'a long caption ' * 4,
        card: card(note: 'a long note ' * 16),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);
      await flip(tester);
      expect(note, findsOneWidget);
      expect(tester.takeException(), isNull);
    });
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
    await turn(tester);
    await tester.enterText(noteField, 'listen');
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
    tall(tester);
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
    expect(loading, findsOneWidget);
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
    expect(textIn(tester, captionField).runes, hasLength(maxCardCaptionChars));
    await turn(tester);
    await tester.enterText(noteField, 'a' * 300);
    expect(textIn(tester, noteField), hasLength(maxCardNoteChars));
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('New card opens with the link above a large empty card, and '
      'contacts no site', (tester) async {
    phone(tester);
    final core = await openApp(tester, aliceInGroup());
    await openNewCard(tester);
    await settle(tester);
    expect(find.text('For #lobby'), findsOneWidget);
    expect(find.text('Choose a picture'), findsOneWidget);
    final paper = paperOf(tester);
    expect(tester.getRect(linkField).bottom, lessThan(paper.top));
    expect(paper.width, greaterThan(390 * 0.8));
    expect(paper.bottom, lessThan(844));
    expect(core.calls, isNot(contains('cardFromLink')));
    expect(tester.testTextInput.isVisible, isFalse);
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('after a paste the keyboard closes and the whole card shows, '
      'filled in', (tester) async {
    phone(tester);
    final core = aliceInGroup()
      ..cardPages[song] = CardDefaultsView(
        caption: 'Night & Day',
        picture: FakeCoreService.blurPng,
      );
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.tap(linkField);
    await tester.pump();
    await tester.enterText(linkField, song);
    await settle(tester);
    expect(tester.testTextInput.isVisible, isFalse);
    expect(find.text('open.spotify.com'), findsOneWidget);
    expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
    expect(find.text(cardSiteNotice), findsNothing);
    final paper = paperOf(tester);
    expect(paper.top, greaterThan(0));
    expect(paper.bottom, lessThan(844));
    await tap(tester, openButton);
    expect(launcher.launched.single.url, song);
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('the Paste button takes the link out of shared text; clearing '
      'the link empties the card', (tester) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async => call.method == 'Clipboard.getData'
          ? <String, dynamic>{'text': 'Night & Day\n$song'}
          : null,
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );
    final core = aliceInGroup()
      ..cardPages[song] = const CardDefaultsView(caption: 'Night & Day');
    await openApp(tester, core);
    await openNewCard(tester);
    await tap(tester, find.byKey(const Key('card-paste')));
    await settle(tester);
    expect(textIn(tester, linkField), song);
    expect(textIn(tester, captionField), 'Night & Day');

    await tap(tester, find.byKey(const Key('card-link-clear')));
    await settle(tester);
    expect(textIn(tester, captionField), isEmpty);
    expect(find.byKey(const Key('card-host')), findsNothing);
    expect(core.calls.where((c) => c == 'cardFromLink'), hasLength(1));
  });

  // spec: polaroid-cards/the-link-fills-in-the-card
  testWidgets('a picture removed from one link does not keep the next link '
      'from giving its own', (tester) async {
    const other = 'https://example.com/other';
    final page = CardDefaultsView(
      caption: 'Night & Day',
      picture: FakeCoreService.blurPng,
    );
    final core = aliceInGroup()
      ..cardPages[song] = page
      ..cardPages[other] = page;
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(linkField, song);
    await settle(tester);
    await tap(tester, find.byKey(const Key('card-remove-picture')));
    expect(find.byKey(const Key('new-card-picture')), findsNothing);
    await tester.enterText(linkField, '');
    await settle(tester);
    await tester.enterText(linkField, other);
    await settle(tester);
    expect(find.byKey(const Key('new-card-picture')), findsOneWidget);
  });

  // spec: polaroid-cards/the-new-card-is-edited-on-the-card
  testWidgets('the new card turns over by its button and by a tap, keeps both '
      'texts, and fetches and posts nothing', (tester) async {
    final core = aliceInGroup()
      ..cardPages[song] = const CardDefaultsView(caption: 'Night & Day');
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(linkField, song);
    await settle(tester);

    await turn(tester);
    expect(
      hintIn(tester, noteField),
      'Night & Day\nListen on open.spotify.com',
    );
    expect(textIn(tester, noteField), isEmpty);
    expect(find.byKey(const Key('card-sender')), findsOneWidget);
    expect(
      tester.widget<Text>(find.byKey(const Key('card-sender'))).data,
      await core.displayName(core.user.value!),
    );
    expect(find.text(cardBackNotice), findsOneWidget);
    expect(openButton, findsNothing);
    await tester.enterText(noteField, 'for the drive');

    await turn(tester);
    expect(noteField, findsNothing);
    await tester.enterText(captionField, 'Our song');

    final paper = paperOf(tester);
    await tester.tapAt(paper.topLeft + const Offset(40, 60));
    await finishTurn(tester);
    expect(textIn(tester, noteField), 'for the drive');
    expect(core.calls.where((c) => c == 'cardFromLink'), hasLength(1));
    expect(core.calls, isNot(contains('sendCard')));

    await tap(tester, post);
    expect(posted(core).caption, 'Our song');
    expect(posted(core).note, 'for the drive');
  });

  // spec: polaroid-cards/the-new-card-is-edited-on-the-card
  testWidgets('what an empty back shows is not sent', (tester) async {
    final core = aliceInGroup();
    await openApp(tester, core);
    await openNewCard(tester);
    await turn(tester);
    expect(hintIn(tester, noteField), cardNoNoteText);
    await turn(tester);
    await tester.enterText(captionField, 'Goa');
    await tester.pump();
    await tap(tester, post);
    expect(posted(core).caption, 'Goa');
    expect(posted(core).note, isNull);
  });

  // spec: polaroid-cards/post-a-card-in-a-channel
  testWidgets('Post waits until the card has something on it, and any one part '
      'is enough', (tester) async {
    final core = aliceInGroup();
    await openAppWithPictures(
      tester,
      core,
      FakePicker(FakeCoreService.blurPng),
    );
    await openNewCard(tester);
    await settle(tester);
    bool canPost() => tester.widget<TextButton>(post).onPressed != null;
    expect(canPost(), isFalse);
    await tap(tester, post);
    expect(core.calls, isNot(contains('sendCard')));
    expect(find.byType(NewCardScreen), findsOneWidget);

    await tester.enterText(captionField, '   ');
    await tester.pump();
    expect(canPost(), isFalse);
    await tester.enterText(captionField, 'Goa');
    await tester.pump();
    expect(canPost(), isTrue);
    await tester.enterText(captionField, '');
    await tester.enterText(linkField, song);
    await settle(tester);
    expect(canPost(), isTrue);
    await tap(tester, find.byKey(const Key('card-link-clear')));
    await settle(tester);
    expect(canPost(), isFalse);

    await turn(tester);
    await tester.enterText(noteField, 'hello');
    await tester.pump();
    expect(canPost(), isTrue);
    await tester.enterText(noteField, '');
    await tester.pump();
    expect(canPost(), isFalse);

    await turn(tester);
    await tap(tester, find.byKey(const Key('card-pick')));
    await settle(tester);
    expect(find.byKey(const Key('new-card-picture')), findsOneWidget);
    expect(canPost(), isTrue);
    await tap(tester, find.byKey(const Key('card-remove-picture')));
    expect(canPost(), isFalse);
  });

  // spec: polaroid-cards/the-new-card-is-edited-on-the-card
  testWidgets('with reduced motion the new card swaps sides at once', (
    tester,
  ) async {
    reduceMotion(tester);
    await openApp(tester, aliceInGroup());
    await openNewCard(tester);
    await settle(tester);
    await tester.tap(turnButton);
    await tester.pump();
    await tester.pump();
    expect(noteField, findsOneWidget);
  });

  // spec: polaroid-cards/the-new-card-is-edited-on-the-card
  testWidgets('a screen reader reaches the side shown and not the other', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    final core = aliceInGroup()
      ..cardPages[song] = const CardDefaultsView(caption: 'Night & Day');
    await openApp(tester, core);
    await openNewCard(tester);
    await tester.enterText(linkField, song);
    await settle(tester);
    expect(find.semantics.byLabel(RegExp('^Caption')), findsOne);
    expect(find.semantics.byLabel(RegExp('Play on')), findsOne);
    expect(find.byTooltip('Show the back'), findsOneWidget);
    await turn(tester);
    expect(find.semantics.byLabel(RegExp('^Caption')), findsNothing);
    expect(find.semantics.byLabel(RegExp('Play on')), findsNothing);
    expect(find.semantics.byLabel(RegExp('Note')), findsWidgets);
    expect(find.byTooltip('Show the front'), findsOneWidget);
    semantics.dispose();
  });

  // spec: polaroid-cards/the-new-card-is-edited-on-the-card
  for (final theme in AppTheme.values) {
    testWidgets('a narrow phone with large text and long texts overflows '
        'nothing in ${theme.name}', (tester) async {
      phone(tester, const Size(320, 568));
      tester.platformDispatcher.textScaleFactorTestValue = 3;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      final core = aliceInGroup()
        ..cardPages[song] = CardDefaultsView(caption: 'പാട്ട് ' * 8);
      await tester.pumpWidget(
        MaterialApp(
          theme: themeFor(theme, Brightness.dark),
          home: MediaQuery.withClampedTextScaling(
            maxScaleFactor: maxTextScale,
            child: NewCardScreen(
              core: core,
              title: '#a-long-channel-name',
              link: song,
              send: ({picture, caption, link, note}) async {},
            ),
          ),
        ),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);
      tester.view.viewInsets = const FakeViewPadding(bottom: 250);
      await tester.ensureVisible(captionField);
      await tester.tap(captionField);
      await settle(tester);
      expect(tester.getRect(captionField).top, lessThan(568 - 250));
      await turn(tester);
      await tester.enterText(noteField, 'a long note ' * 16);
      await settle(tester);
      expect(tester.takeException(), isNull);
    });
  }

  group('a link that is sent', () {
    final composer = find.byKey(const Key('composer'));
    final send = find.byKey(const Key('composer-send'));
    final plain = find.byKey(const Key('card-plain-text'));

    Future<void> write(WidgetTester tester, String text) async {
      await tester.enterText(composer, text);
      await settle(tester);
      await tap(tester, send);
    }

    // spec: app-ui/a-link-is-sent-as-a-card
    testWidgets('opens New card, with the other words as the note', (
      tester,
    ) async {
      phone(tester);
      final core = await openApp(tester, aliceInGroup());
      await write(tester, 'for the drive home $song');
      expect(find.text('New card'), findsOneWidget);
      expect(textIn(tester, linkField), song);
      expect(core.sent, isEmpty);
      expect(core.calls, isNot(contains('sendCard')));

      await tap(tester, post);
      expect(posted(core).link, song);
      expect(posted(core).note, 'for the drive home');
      expect(core.sent, isEmpty);
      expect(textIn(tester, composer), isEmpty);
    });

    // spec: app-ui/a-link-is-sent-as-a-card
    testWidgets('goes out as written when plain text is chosen', (
      tester,
    ) async {
      phone(tester, const Size(390, 1400));
      final core = await openApp(tester, aliceInGroup());
      await write(tester, 'hear $song');
      await tap(tester, plain);
      expect(core.sent, ['hear $song']);
      expect(core.calls, isNot(contains('sendCard')));
      expect(textIn(tester, composer), isEmpty);
    });

    // spec: app-ui/a-link-is-sent-as-a-card
    testWidgets('stays in the composer when the user goes back', (
      tester,
    ) async {
      phone(tester);
      final core = await openApp(tester, aliceInGroup());
      await write(tester, song);
      await tester.pageBack();
      await settle(tester);
      expect(core.sent, isEmpty);
      expect(core.calls, isNot(contains('sendCard')));
      expect(textIn(tester, composer), song);
    });

    // spec: app-ui/a-link-is-sent-as-a-card
    testWidgets('is text in a reply', (tester) async {
      phone(tester);
      final core = await openApp(tester, aliceInGroup());
      core.receive(bob, 'what was it?');
      await settle(tester);
      await tester.longPress(find.text('what was it?'));
      await settle(tester);
      await tap(tester, find.text('Reply'));
      await write(tester, song);
      expect(find.text('New card'), findsNothing);
      expect(core.sent, [song]);
      expect(core.calls, isNot(contains('cardFromLink')));
    });

    // spec: app-ui/a-link-is-sent-as-a-card
    test('starts a card only when nothing written is lost', () {
      expect(cardStart(' $song '), (link: song, note: null));
      expect(cardStart('($song).'), (link: song, note: null));
      expect(cardStart('hey $song is great'), (
        link: song,
        note: 'hey is great',
      ));
      expect(cardStart('\u{1F3B5} $song'), (link: song, note: '\u{1F3B5}'));
      expect(cardStart('${'a' * maxCardNoteChars} $song'), isNotNull);
      for (final text in [
        'hello',
        'http://example.com/x',
        '$song $song',
        '${'a' * (maxCardNoteChars + 1)} $song',
      ]) {
        expect(cardStart(text), isNull, reason: text);
      }
    });
  });
}
