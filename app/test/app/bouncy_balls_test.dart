// app-ui: Bouncy Balls look and Bouncy Balls motion (change
// bouncy-balls-theme).
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/admin/admin_ball.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/balls.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/lobby_row.dart';
import 'package:vyajena/shell/ball_tab_bar.dart';

import '../chat/dms_test.dart' show dmWithBob;
import '../chat/groups_test.dart' show adminWithGroups;
import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';

double _contrast(Color a, Color b) {
  final (x, y) = (a.computeLuminance(), b.computeLuminance());
  return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
}

/// The page and the page under each ball.
List<Color> _pages(ArcadeTokens t) => [
  t.bg,
  for (final ball in ballColors)
    Color.alphaBlend(ball.withValues(alpha: ballOpacity(t.brightness)), t.bg),
];

/// The lowest contrast of [ink] on [surface] over any of [_pages].
double _worst(
  ArcadeTokens t,
  Color ink, [
  Color surface = Colors.transparent,
]) => _pages(t)
    .map((page) => _contrast(ink, Color.alphaBlend(surface, page)))
    .reduce(math.min);

Future<FakeCoreService> _open(
  WidgetTester tester, {
  FakeCoreService? core,
  bool still = true,
}) async {
  resetArcadeEntrances();
  if (still) reduceMotion(tester);
  tester.view
    ..physicalSize = const Size(390, 844)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final fake = core ?? aliceWithEverything();
  await tester.pumpWidget(
    VyajenaApp(
      core: fake,
      themeStore: MemoryThemeModeStore(ThemeMode.system, AppTheme.bouncy),
    ),
  );
  await fake.open();
  await settle(tester);
  return fake;
}

Finder _row(int chatId) => find.byKey(ValueKey('chat-$chatId'));

/// How far up the ball in [row] is drawn from where it rests.
double _height(WidgetTester tester, Finder row) {
  final transform = tester.widget<Transform>(
    find
        .descendant(
          of: find.descendant(of: row, matching: find.byType(BouncingBall)),
          matching: find.byType(Transform),
        )
        .first,
  );
  return -transform.transform.getTranslation().y;
}

void main() {
  final themes = [ArcadeTokens.bouncyLight, ArcadeTokens.bouncyDark];

  // spec: app-ui/bouncy-balls-look
  // spec: app-ui/theme-choice
  test('text is readable over the page and over every ball', () {
    for (final t in themes) {
      final reading = {
        'name': _worst(t, t.text),
        'preview': _worst(t, t.muted),
        'their message': _worst(t, t.onBubbleTheirs, t.bubbleTheirs),
        'my message': _worst(t, t.onBubbleMine, t.bubbleMine),
        'a message that mentions me': _worst(
          t,
          t.onBubbleTheirs,
          t.mention.withValues(alpha: 0.18),
        ),
        'text in a menu': _contrast(t.text, t.card),
      };
      final other = {
        'time in my message': _worst(t, t.muted, t.bubbleMine),
        'time in their message': _worst(t, t.muted, t.bubbleTheirs),
        'sender on their message': _worst(t, t.button, t.bubbleTheirs),
        'mention in their message': _worst(t, t.mention, t.bubbleTheirs),
        'mention in my message': _worst(t, t.mention, t.bubbleMine),
        'button on a see-through fill': _worst(t, t.button, t.glass),
        'hint in the composer': _worst(t, t.muted, t.bar),
        'tab': _worst(t, t.text, t.bar),
        'button': _contrast(t.onButton, t.button),
        'error': _worst(t, t.error),
        'error in my message': _worst(t, t.error, t.bubbleMine),
        'error in a dialog': _contrast(t.error, t.card),
        'on error': _contrast(t.onError, t.error),
        'disabled': _worst(t, t.disabled),
        'accent in a dialog': _contrast(t.button, t.card),
      };
      reading.forEach(
        (name, ratio) => expect(
          ratio,
          greaterThanOrEqualTo(7),
          reason: '$name ${t.brightness}',
        ),
      );
      other.forEach(
        (name, ratio) => expect(
          ratio,
          greaterThanOrEqualTo(4.5),
          reason: '$name ${t.brightness}',
        ),
      );
    }
    for (final color in [...ballColors, lobbyTileColor, adminBallColor]) {
      expect(_contrast(ballInk, color), greaterThanOrEqualTo(4.5));
    }
  });

  // spec: app-ui/bouncy-balls-look
  test('nothing is ruled, boxes are round, and menus are opaque', () {
    for (final brightness in Brightness.values) {
      final theme = themeFor(AppTheme.bouncy, brightness);
      expect(theme.dividerTheme.color, Colors.transparent);
      expect((theme.cardTheme.shape! as ArcadeBorder).radius, ballRadius);
      expect(
        (theme.inputDecorationTheme.border! as SketchInputBorder).radius,
        ballRadius,
      );
      for (final fill in [
        theme.popupMenuTheme.color!,
        theme.dialogTheme.backgroundColor!,
        theme.bottomSheetTheme.modalBackgroundColor!,
        theme.snackBarTheme.backgroundColor!,
      ]) {
        expect(fill.a, 1);
      }
      expect(theme.cardTheme.color!.a, lessThan(1));
      expect(theme.scaffoldBackgroundColor.a, 0);
    }
    for (final other in [AppTheme.lavender, AppTheme.arcadeMax, AppTheme.calm]) {
      final t = other.light;
      expect(t.radius, other == AppTheme.calm ? calmRadius : isNull);
      expect(t.glass, t.card);
      expect(themeFor(other, Brightness.light).cardTheme.color, t.card);
    }
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('capitals come from the font, and names keep their case', (
    tester,
  ) async {
    await _open(tester);
    expect(find.text('Weekend'), findsOneWidget);
    expect(
      tester.widget<Text>(find.text('Weekend')).style!.fontFamily,
      ballTextFont,
    );
    final theme = themeFor(AppTheme.bouncy, Brightness.light);
    expect(theme.textTheme.bodyMedium!.fontFamily, ballFont);
    expect(File('assets/fonts/BallCaps-OFL.txt').existsSync(), isTrue);

    Future<double> width(String text) async {
      final loader = FontLoader('caps')
        ..addFont(
          File(
            'assets/fonts/BallCaps-Regular.ttf',
          ).readAsBytes().then((b) => b.buffer.asByteData()),
        );
      await loader.load();
      final painter = TextPainter(
        text: TextSpan(
          text: text,
          style: const TextStyle(fontFamily: 'caps', fontSize: 40),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      return painter.width;
    }

    await tester.runAsync(() async {
      expect(await width('hello bob'), await width('HELLO BOB'));
      expect(await width('il'), isNot(await width('mw')));
    });
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('a 40-point bar, 50-point rows and round avatars', (
    tester,
  ) async {
    await _open(tester);
    expect(tester.getSize(find.byType(AppBar).first).height, 40);
    expect(tester.getSize(_row(100)).height, 50);
    expect(tester.takeException(), isNull);
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('the floating bar names only the chosen tab and changes tabs', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    await _open(tester);
    final bar = find.byKey(const Key('bottom-nav'));
    Finder inBar(String label) =>
        find.descendant(of: bar, matching: find.text(label));
    expect(find.byType(BallTabBar), findsOneWidget);
    expect(inBar('Chats'), findsOneWidget);
    expect(inBar('Contacts'), findsNothing);
    expect(
      tester.getRect(find.byKey(const Key('tab-blob'))),
      tester.getRect(find.byKey(const Key('tab-chats'))),
    );
    expect(
      tester.getSemantics(find.byKey(const Key('tab-contacts'))),
      isSemantics(label: 'Contacts', isButton: true, isSelected: false),
    );

    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(inBar('Contacts'), findsOneWidget);
    expect(inBar('Chats'), findsNothing);
    expect(
      tester.getSemantics(find.byKey(const Key('tab-contacts'))),
      isSemantics(label: 'Contacts', isButton: true, isSelected: true),
    );
    semantics.dispose();
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('lists run under the bar, and their end and the + button clear '
      'it', (tester) async {
    await _open(tester);
    final bar = tester.getRect(find.byKey(const Key('tab-chats')));
    final page = tester.getRect(
      find.byKey(const Key('new-chat-fab')).hitTestable(),
    );
    expect(page.bottom, lessThanOrEqualTo(bar.top));

    await tap(tester, find.byKey(const Key('tab-profile')));
    final list = find.byKey(const Key('profile-list'));
    expect(tester.getRect(list).bottom, 844);
    await tester.drag(list, const Offset(0, -5000));
    await settle(tester);
    final last = tester
        .widgetList(find.descendant(of: list, matching: find.byType(ListTile)))
        .last;
    expect(
      tester.getRect(find.byWidget(last)).bottom,
      lessThanOrEqualTo(bar.top),
    );
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('the largest text fits on a small phone', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 3;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    await _open(tester);
    tester.view.physicalSize = const Size(320, 568);
    await settle(tester);
    for (final tab in ['contacts', 'profile', 'chats']) {
      await tap(tester, find.byKey(Key('tab-$tab')));
      expect(tester.takeException(), isNull, reason: tab);
    }
    await tap(tester, _row(100));
    expect(tester.takeException(), isNull);
  });

  // spec: app-ui/bouncy-balls-motion
  test('the balls keep their speed, stay on the page and never overlap', () {
    for (final area in const [
      Size(320, 568),
      Size(390, 844),
      Size(844, 390),
      Size(1280, 800),
    ]) {
      final field = BallField(area);
      final from = [for (final b in field.balls) b.center];
      final page = Offset.zero & area;
      for (var i = 0; i < 30 * 60 * 10; i++) {
        field.advance(1 / 30);
        for (final (n, a) in field.balls.indexed) {
          expect(page.inflate(0.01).contains(a.center), isTrue);
          expect(a.velocity.distance, closeTo(ballSpeed, 0.001));
          for (final b in field.balls.skip(n + 1)) {
            expect(
              (a.center - b.center).distance,
              greaterThan(a.radius + b.radius - 1),
              reason: '$area step $i',
            );
          }
        }
      }
      expect([for (final b in field.balls) b.center], isNot(from));
    }
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('the balls drift, stop in the background and drift on after', (
    tester,
  ) async {
    await _open(tester, still: false);
    addTearDown(
      () => tester.binding.handleAppLifecycleStateChanged(
        AppLifecycleState.resumed,
      ),
    );
    Offset first() =>
        ballDrift.fieldFor(const Size(390, 844)).balls.first.center;
    final start = first();
    await tester.pump(const Duration(seconds: 1));
    final moved = first();
    expect(moved, isNot(start));

    for (final state in [
      AppLifecycleState.inactive,
      AppLifecycleState.hidden,
      AppLifecycleState.paused,
    ]) {
      tester.binding.handleAppLifecycleStateChanged(state);
    }
    expect(ballDrift.moving, isFalse);
    await tester.pump(const Duration(seconds: 1));
    expect(first(), moved);

    for (final state in [
      AppLifecycleState.hidden,
      AppLifecycleState.inactive,
      AppLifecycleState.resumed,
    ]) {
      tester.binding.handleAppLifecycleStateChanged(state);
    }
    await tester.pump(const Duration(seconds: 1));
    expect(first(), isNot(moved));

    await tester.pumpWidget(const SizedBox());
    expect(ballDrift.moving, isFalse);
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('an unread chat keeps hopping, a read one when touched and now '
      'and then', (tester) async {
    final core = aliceWithEverything();
    final read = core.dmChats.single.chatId;
    core.dmChats = [dmWithBob()];
    await _open(tester, core: core, still: false);
    await tester.pump(const Duration(seconds: 3));

    Future<double> highest(Finder row) async {
      var top = 0.0;
      for (var i = 0; i < 30; i++) {
        await tester.pump(const Duration(milliseconds: 50));
        top = math.max(top, _height(tester, row));
      }
      return top;
    }

    expect(await highest(_row(100)), greaterThan(8));
    final touch = await tester.startGesture(
      tester.getCenter(
        find.descendant(of: _row(read), matching: find.byType(BouncingBall)),
      ),
    );
    await touch.cancel();
    expect(await highest(_row(read)), greaterThan(8));

    var resting = 0;
    var hopping = 0;
    for (var i = 0; i < 200; i++) {
      await tester.pump(const Duration(milliseconds: 100));
      _height(tester, _row(read)) == 0 ? resting++ : hopping++;
    }
    expect(hopping, inInclusiveRange(4, 40));
    expect(resting, greaterThan(hopping * 3));
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('whole rows bounce in one after another, their balls with them, '
      'each time a tab is opened', (tester) async {
    await _open(tester, still: false);
    await tester.pump(const Duration(seconds: 3));
    final rows = [
      find.byKey(const Key('settings-link-device')),
      find.byKey(const Key('displayName')),
      find.byKey(const Key('username')),
    ];
    double lift(Finder row) {
      final transform = tester.widget<Transform>(
        find
            .descendant(
              of: find.ancestor(of: row, matching: find.byType(BallRow)).first,
              matching: find.byType(Transform),
            )
            .first,
      );
      return -transform.transform.getTranslation().y;
    }

    Future<double> openProfile() async {
      await tester.tap(find.byKey(const Key('tab-profile')));
      await tester.pump();
      var top = 0.0;
      for (var i = 0; i < 40; i++) {
        await tester.pump(const Duration(milliseconds: 50));
        top = math.max(top, lift(rows[2]).abs());
      }
      expect(lift(rows[1]), 0);
      return top;
    }

    expect(await openProfile(), greaterThan(20));
    await tester.tap(find.byKey(const Key('tab-chats')));
    await tester.pump(const Duration(milliseconds: 50));
    final ball = find.descendant(
      of: _row(100),
      matching: find.byType(BouncingBall),
    );
    expect(lift(_row(100)), lessThan(-20));
    expect(
      -tester
          .widget<Transform>(
            find.descendant(of: ball, matching: find.byType(Transform)).first,
          )
          .transform
          .getTranslation()
          .y,
      0,
      reason: 'the ball only moves with its row',
    );
    await tester.pump(const Duration(seconds: 3));
    expect(lift(_row(100)), 0);
    expect(await openProfile(), greaterThan(20));
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('the blob stretches over to the chosen tab and settles', (
    tester,
  ) async {
    await _open(tester, still: false);
    await tester.pump(const Duration(seconds: 2));
    Rect blob() => tester.getRect(find.byKey(const Key('tab-blob')));
    final before = blob();
    await tester.tap(find.byKey(const Key('tab-profile')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 180));
    final stretched = blob();
    expect(stretched.width, greaterThan(before.width * 1.4));
    expect(stretched.height, lessThan(before.height * 0.85));
    await tester.pump(const Duration(milliseconds: 300));
    expect(blob(), tester.getRect(find.byKey(const Key('tab-profile'))));
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('at rest the bar bounces now and then', (tester) async {
    await _open(tester, still: false);
    final y = <double>[];
    for (var i = 0; i < 300; i++) {
      await tester.pump(const Duration(milliseconds: 100));
      y.add(tester.getRect(find.byKey(const Key('tab-blob'))).bottom);
    }
    final rest = y.reduce(math.max);
    expect(rest - y.reduce(math.min), greaterThan(6));
    final moving = y.where((v) => (v - rest).abs() > 1.5).length;
    expect(moving, inInclusiveRange(6, 60));
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('under reduce motion the balls show and nothing moves', (
    tester,
  ) async {
    await _open(tester);
    expect(find.byType(BallBackdrop), findsWidgets);
    expect(ballDrift.moving, isFalse);
    await tester.pumpAndSettle();
    expect(
      find.descendant(
        of: find.byType(BouncingBall).first,
        matching: find.byType(Transform),
      ),
      findsNothing,
    );
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('an unread ball lands once and rests before it hops', (
    tester,
  ) async {
    await _open(tester, still: false);
    await tester.pumpWidget(const SizedBox());
    final drop = AnimationController(vsync: tester, duration: ballRowDuration);
    addTearDown(drop.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Material(
          child: BallEntrance(
            drop: drop,
            child: const ListTile(
              key: ValueKey('chat-1'),
              leading: BouncingBall(
                hopping: true,
                child: SizedBox.square(dimension: 20),
              ),
            ),
          ),
        ),
      ),
    );
    drop.forward();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 960));
    expect(_height(tester, _row(1)), 0);
    await tester.pump(const Duration(milliseconds: 300));
    expect(_height(tester, _row(1)), 0);
    await tester.pump(const Duration(milliseconds: 700));
    expect(_height(tester, _row(1)), greaterThan(5));
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('a message bounces in when it is sent; older ones do not', (
    tester,
  ) async {
    await _open(tester, still: false);
    await tester.pump(const Duration(seconds: 2));
    await tester.tap(_row(100));
    await settle(tester);
    Finder moving() => find.descendant(
      of: find.byType(BubbleBounce),
      matching: find.byWidgetPredicate(
        (w) =>
            w is Transform &&
            w.transform.getTranslation().y != 0 &&
            w.alignment == Alignment.bottomRight,
      ),
    );
    await tester.enterText(find.byKey(const Key('composer')), 'First');
    await tester.pump();
    await tester.tap(find.byTooltip('Send'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(moving(), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
    expect(moving(), findsNothing);

    await tester.enterText(find.byKey(const Key('composer')), 'Second');
    await tester.pump();
    await tester.tap(find.byTooltip('Send'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(moving(), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-look
  testWidgets('Profile and Appearance rows are as plain as chat rows', (
    tester,
  ) async {
    await _open(tester);
    final page = find.byType(Scaffold).last;
    Iterable<Color?> panels(Finder row) => tester
        .widgetList<Material>(
          find.ancestor(
            of: row,
            matching: find.descendant(
              of: page,
              matching: find.byType(Material),
            ),
          ),
        )
        .map((m) => m.color)
        .where((c) => c != null && c.a > 0);
    expect(panels(_row(100)), isEmpty);
    await tap(tester, find.byKey(const Key('tab-profile')));
    expect(panels(find.byKey(const Key('pet-nudges'))), isEmpty);
    final presence = find.byKey(const Key('presence-toggle'));
    await tester.scrollUntilVisible(
      presence,
      200,
      scrollable: find
          .descendant(
            of: find.byKey(const Key('profile-list')),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    expect(panels(presence), isEmpty);
    await openAppearance(tester);
    expect(panels(find.byKey(const Key('theme-calm'))), isEmpty);
  });

  // spec: app-ui/bouncy-balls-look
  // spec: app-shell/contacts-tab
  testWidgets('the admin\'s actions are one line of violet balls above the '
      'contacts', (tester) async {
    final semantics = tester.ensureSemantics();
    await _open(tester, core: adminWithGroups());
    tester.view.physicalSize = const Size(375, 812);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect([...ballColors, lobbyTileColor], isNot(contains(adminBallColor)));

    final balls = find.descendant(
      of: find.byKey(const Key('contacts-admin-square')),
      matching: find.byType(AdminBall),
    );
    expect(balls, findsNWidgets(5));
    final places = [for (var i = 0; i < 5; i++) tester.getRect(balls.at(i))];
    for (var i = 1; i < 5; i++) {
      expect(places[i].top, places[0].top);
      expect(places[i].left, greaterThan(places[i - 1].right));
    }
    expect(
      places[0].bottom,
      lessThan(tester.getRect(find.byKey(const ValueKey('contact-akira'))).top),
    );
    for (final name in [
      'Invite a user',
      'Invites',
      'New group',
      'Remove a user',
      'Server admins',
    ]) {
      expect(find.semantics.byLabel(name), findsOne);
    }
    expect(tester.takeException(), isNull);
    await tap(tester, find.byKey(const Key('contacts-remove-user')));
    expect(find.byType(AdminBall), findsWidgets);
    semantics.dispose();
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('admin balls bounce in one after another, and so do the rows '
      'of an admin screen', (tester) async {
    await _open(tester, core: adminWithGroups(), still: false);
    await tester.pump(const Duration(seconds: 2));
    double lift(Finder row) => tester
        .widget<Transform>(
          find
              .descendant(
                of: find.ancestor(of: row, matching: find.byType(BallRow)),
                matching: find.byType(Transform),
              )
              .first,
        )
        .transform
        .getTranslation()
        .y
        .abs();
    Future<double> landing(Finder row) async {
      for (var i = 0; i < 200; i++) {
        if (lift(row) == 0) return i * 20;
        await tester.pump(const Duration(milliseconds: 20));
      }
      fail('never lands');
    }

    await tester.tap(find.byKey(const Key('tab-contacts')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 20));
    final first = await landing(find.byKey(const Key('contacts-invite')));
    expect(first, greaterThan(300));
    expect(lift(find.byKey(const Key('contacts-server-admins'))), isNot(0));
    await tester.pump(const Duration(seconds: 2));

    await tester.tap(find.byKey(const Key('contacts-remove-user')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 20));
    expect(
      await landing(find.byKey(const ValueKey('remove-bob'))),
      greaterThan(300),
    );
    await tester.pumpWidget(const SizedBox());
  });

  // spec: app-ui/bouncy-balls-motion
  testWidgets('a message that arrives in the open chat bounces in', (
    tester,
  ) async {
    final core = await _open(tester, still: false);
    await tester.pump(const Duration(seconds: 2));
    await tester.tap(_row(100));
    await settle(tester);
    core.receive(bob, 'psst', chatId: 100);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(
      find.byWidgetPredicate(
        (w) =>
            w is Transform &&
            w.transform.getTranslation().y != 0 &&
            w.alignment == Alignment.bottomLeft,
      ),
      findsOneWidget,
    );
    await tester.pumpWidget(const SizedBox());
  });
}
