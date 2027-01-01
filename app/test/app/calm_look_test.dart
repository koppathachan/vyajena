// app-ui: Calm look, Calm stillness, Calm states without lines (change
// calm-without-lines).
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/arcade_border.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/arcade/sketch.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/connection_indicator.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/shell/avatars.dart';

import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';
import 'look_test.dart' show contrast;

FakeCoreService _core() {
  final core = aliceWithEverything()
    ..profiles['bob@chat'] = const ProfileInfo(
      displayName: 'Bobby',
      about: 'Gone fishing',
    )
    ..peerPresence['bob@chat'] = PresenceStatus.online
    ..peerPresence['akira@chat'] = PresenceStatus.offline;
  final first = core.receive(
    bob,
    'Coming on Saturday?',
    chatId: 1,
    emitEvent: false,
  );
  core
    ..receive(
      bob,
      'Same place',
      chatId: 1,
      emitEvent: false,
      reply: ReplyQuote(
        to: alice,
        quote: 'Where?',
        kind: ReplyKind.text,
        durationMs: 0,
        thumbhash: Uint8List(0),
        originalDeleted: false,
      ),
    )
    ..receive(
      bob,
      '@alice bring snacks',
      chatId: 1,
      emitEvent: false,
      mentionsMe: true,
      mentions: const [
        MentionSpan(
          target: MentionTarget.user(user: alice),
          start: 0,
          length: 6,
        ),
      ],
    )
    ..setReactions(first.id, const [
      ReactionView(
        user: bob,
        own: false,
        pose: ReactionPose.heart,
        species: PetSpecies.canary,
      ),
      ReactionView(
        user: alice,
        own: true,
        pose: ReactionPose.laughing,
        species: PetSpecies.raccoon,
      ),
    ])
    ..messages.add(_own(9001, 'On my way', const SendState.accepted()))
    ..messages.add(
      _own(
        9002,
        'And the tent',
        const SendState.failed(reason: 'REJECTION_REASON_TOO_LARGE'),
      ),
    );
  return core;
}

ChatMessage _own(int id, String text, SendState status) => ChatMessage(
  id: id,
  chatId: 1,
  sender: alice,
  senderDevice: 'ab12',
  outgoing: true,
  ownUser: true,
  body: ChatBody.text(text: text),
  mentions: const [],
  mentionsMe: false,
  acceptedAtMs: 1000,
  status: status,
);

Future<void> _open(WidgetTester tester, FakeCoreService core) async {
  tester.view
    ..physicalSize = const Size(390, 1400)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    VyajenaApp(
      core: core,
      themeStore: MemoryThemeModeStore(ThemeMode.system, AppTheme.calm),
    ),
  );
  await core.open();
  await settle(tester);
}

Future<void> _openChat(WidgetTester tester) async {
  await _open(tester, _core());
  await tap(tester, find.byKey(const ValueKey('chat-1')));
}

/// Every line or shadow a widget on the screen would paint.
List<String> _lines(WidgetTester tester) {
  final found = <String>[];
  void side(BorderSide s, Widget w) {
    if (s.style != BorderStyle.none && s.width > 0 && s.color.a > 0) {
      found.add('$w');
    }
  }

  void shape(ShapeBorder? s, Widget w) {
    if (s is ArcadeBorder) {
      if (s.radius == null) found.add('$w');
    } else if (s is SketchEdgeBorder) {
      if (s.color.a > 0) found.add('$w');
    } else if (s is OutlinedBorder) {
      side(s.side, w);
    }
  }

  for (final w in tester.allWidgets) {
    if (w is Material) {
      shape(w.shape, w);
      if (w.elevation > 0 && (w.shadowColor?.a ?? 1) > 0) found.add('$w');
    }
    final decoration = switch (w) {
      DecoratedBox(:final decoration) => decoration,
      _ => null,
    };
    if (decoration is ShapeDecoration) {
      shape(decoration.shape, w);
      if (decoration.shadows?.isNotEmpty ?? false) found.add('$w');
    }
    if (decoration is BoxDecoration) {
      if (decoration.boxShadow?.isNotEmpty ?? false) found.add('$w');
      final border = decoration.border;
      if (border is Border) {
        for (final s in [
          border.top,
          border.right,
          border.bottom,
          border.left,
        ]) {
          side(s, w);
        }
      }
    }
  }
  for (final e in find.byType(SketchDivider).evaluate()) {
    if (find
        .descendant(
          of: find.byWidget(e.widget),
          matching: find.byType(CustomPaint),
        )
        .evaluate()
        .isNotEmpty) {
      found.add('${e.widget}');
    }
  }
  return found;
}

Card _bubble(WidgetTester tester, String text) => tester.widget<Card>(
  find
      .ancestor(
        of: find.textContaining(text, findRichText: true),
        matching: find.byType(Card),
      )
      .first,
);

/// [c] as someone with [m]'s colour blindness sees it (Machado 2009, full).
Color _seenBy(Color c, List<double> m) {
  double lin(double v) =>
      v <= 0.04045 ? v / 12.92 : math.pow((v + 0.055) / 1.055, 2.4).toDouble();
  double enc(double v) => v <= 0.0031308
      ? v * 12.92
      : 1.055 * math.pow(v, 1 / 2.4).toDouble() - 0.055;
  final v = [lin(c.r), lin(c.g), lin(c.b)];
  double row(int i) =>
      enc((m[i] * v[0] + m[i + 1] * v[1] + m[i + 2] * v[2]).clamp(0.0, 1.0));
  return Color.from(alpha: 1, red: row(0), green: row(3), blue: row(6));
}

const _sights = {
  'full': [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
  'deutan': [0.367, 0.861, -0.228, 0.280, 0.673, 0.047, -0.012, 0.043, 0.969],
  'protan': [0.152, 1.053, -0.205, 0.115, 0.786, 0.099, -0.004, -0.048, 1.052],
  'tritan': [1.256, -0.077, -0.179, -0.078, 0.931, 0.148, 0.005, 0.691, 0.304],
};

void main() {
  // spec: app-ui/calm-look
  test('text is readable on every fill it stands on', () {
    for (final t in [ArcadeTokens.calmLight, ArcadeTokens.calmDark]) {
      final calm = t.calm!;
      final soft = {
        'page': t.bg,
        'row': calm.row,
        'field': t.card,
        'mine': t.bubbleMine,
        'mention': calm.mention,
        'avatar': calm.avatar,
        'fieldFocus': calm.fieldFocus,
      };
      soft.forEach((name, fill) {
        final why = '$name ${t.brightness}';
        expect(contrast(t.text, fill), greaterThanOrEqualTo(7), reason: why);
        expect(contrast(t.muted, fill), greaterThanOrEqualTo(4.5), reason: why);
        if (name != 'avatar' && name != 'fieldFocus') {
          expect(
            contrast(t.button, fill),
            greaterThanOrEqualTo(4.5),
            reason: why,
          );
        }
      });
      expect(contrast(t.onButton, t.button), greaterThanOrEqualTo(4.5));
      expect(contrast(t.onError, t.error), greaterThanOrEqualTo(4.5));
      expect(contrast(t.disabled, t.card), greaterThanOrEqualTo(4.5));
    }
  });

  // spec: app-ui/calm-states-without-lines
  test('the fills that carry a state stand out for colour-blind eyes too', () {
    for (final t in [ArcadeTokens.calmLight, ArcadeTokens.calmDark]) {
      _sights.forEach((sight, m) {
        final page = _seenBy(t.bg, m);
        for (final fill in [
          t.button,
          t.error,
          t.text,
          t.calm!.off,
          t.calm!.online,
        ]) {
          expect(
            contrast(_seenBy(fill, m), page),
            greaterThanOrEqualTo(3),
            reason: '$sight $fill ${t.brightness}',
          );
        }
      });
    }
  });

  // spec: app-ui/calm-look
  testWidgets('no line or shadow on the tabs, a chat, a sheet or a menu', (
    tester,
  ) async {
    await _open(tester, _core());
    expect(_lines(tester), isEmpty, reason: 'chats');
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(_lines(tester), isEmpty, reason: 'contacts');
    await tap(tester, find.byKey(const Key('tab-profile')));
    expect(_lines(tester), isEmpty, reason: 'profile');
    await tap(tester, find.byKey(const Key('tab-chats')));
    await tap(tester, find.byKey(const ValueKey('chat-1')));
    expect(_lines(tester), isEmpty, reason: 'chat');
    await tap(tester, find.byKey(const Key('attach-image')));
    expect(_lines(tester), isEmpty, reason: 'attach sheet');
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);
    await tester.longPress(find.text('Coming on Saturday?'));
    await settle(tester);
    expect(_lines(tester), isEmpty, reason: 'message sheet');
    await tester.tapAt(const Offset(10, 10));
    await settle(tester);
    await tap(tester, find.byTooltip('Menu'));
    expect(_lines(tester), isEmpty, reason: 'menu');
  });

  // spec: app-ui/calm-look
  testWidgets('others\' messages lie on the page, own ones have a fill, all in '
      'the phone\'s font at 16', (tester) async {
    await _openChat(tester);
    const t = ArcadeTokens.calmLight;
    expect(_bubble(tester, 'Coming on Saturday?').color, t.bg);
    expect(_bubble(tester, 'On my way').color, t.bubbleMine);
    for (final text in ['Coming on Saturday?', 'On my way']) {
      final style = tester
          .widget<RichText>(
            find.descendant(
              of: find.text(text),
              matching: find.byType(RichText),
            ),
          )
          .text
          .style!;
      expect(style.fontSize, 16);
      expect(style.fontFamily, isNot(anyOf(bodyFont, ballFont, pixelFont)));
    }
  });

  // spec: app-ui/calm-look
  test('no text style is smaller than 12', () {
    final text = themeFor(AppTheme.calm, Brightness.light).textTheme;
    for (final style in [
      text.bodyLarge,
      text.bodyMedium,
      text.bodySmall,
      text.labelLarge,
      text.labelMedium,
      text.labelSmall,
      text.titleSmall,
    ]) {
      expect(style!.fontSize, greaterThanOrEqualTo(12));
    }
  });

  // spec: app-ui/calm-stillness
  testWidgets('the chat list stands still for a minute, with the last message '
      'under Bob\'s name', (tester) async {
    resetArcadeEntrances();
    await _open(tester, _core());
    for (var i = 0; i < 60; i++) {
      expect(find.text('Gone fishing'), findsNothing);
      expect(tester.hasRunningAnimations, isFalse, reason: 'second $i');
      await tester.pump(const Duration(seconds: 1));
    }
  });

  // spec: app-ui/calm-stillness
  testWidgets('the connection icon does not pulse while connecting', (
    tester,
  ) async {
    final core = _core();
    await _open(tester, core);
    core.emit(const CoreEvent.connection(status: ConnectionStatus.connecting));
    await settle(tester);
    expect(find.byType(ConnectionIndicator), findsWidgets);
    expect(tester.hasRunningAnimations, isFalse);
  });

  // spec: app-ui/calm-states-without-lines
  testWidgets('a failed send is a filled mark with an icon and words', (
    tester,
  ) async {
    await _openChat(tester);
    final mark = find.byKey(const ValueKey('failed-9002'));
    final box = tester.widget<Container>(mark).decoration! as BoxDecoration;
    expect(box.color, ArcadeTokens.calmLight.error);
    expect(
      find.descendant(of: mark, matching: find.byIcon(Icons.priority_high)),
      findsOneWidget,
    );
    expect(
      find.descendant(of: mark, matching: find.textContaining('Not sent')),
      findsOneWidget,
    );
  });

  // spec: app-ui/calm-states-without-lines
  testWidgets('a message that mentions this user has a fill of its own, the '
      'name solid', (tester) async {
    await _openChat(tester);
    const t = ArcadeTokens.calmLight;
    expect(_bubble(tester, 'bring snacks').color, t.calm!.mention);
    TextStyle? name;
    for (final r in tester.widgetList<RichText>(find.byType(RichText))) {
      if (!r.text.toPlainText().contains('bring snacks')) continue;
      r.text.visitChildren((span) {
        if (span.style?.backgroundColor != null) name = span.style;
        return true;
      });
    }
    expect(name!.backgroundColor, t.button);
    expect(contrast(name!.color!, t.button), greaterThanOrEqualTo(4.5));
  });

  // spec: app-ui/calm-states-without-lines
  testWidgets('Online is a round dot, Offline a flat dash', (tester) async {
    await _open(tester, _core());
    await tap(tester, find.byKey(const Key('tab-contacts')));
    ShapeBorder dot(String who) =>
        (tester
                    .widget<Container>(
                      find.descendant(
                        of: find.byKey(ValueKey('contact-$who')),
                        matching: find.byKey(const Key('presence-dot')),
                      ),
                    )
                    .decoration!
                as ShapeDecoration)
            .shape;
    expect(dot('bob'), isA<CircleBorder>());
    expect(dot('akira'), isA<FlatDashBorder>());
  });

  // spec: app-ui/calm-states-without-lines
  testWidgets('a focused button swaps its colours', (tester) async {
    for (final b in Brightness.values) {
      final t = AppTheme.calm.tokens(b);
      final theme = themeFor(AppTheme.calm, b);
      const focused = {WidgetState.focused};
      for (final style in [
        theme.filledButtonTheme.style!,
        theme.outlinedButtonTheme.style!,
        theme.textButtonTheme.style!,
        theme.iconButtonTheme.style!,
      ]) {
        final fill = style.backgroundColor!.resolve(focused)!;
        final ink = style.foregroundColor!.resolve(focused)!;
        final before = style.backgroundColor!.resolve({}) ?? t.bg;
        expect(contrast(ink, fill), greaterThanOrEqualTo(4.5));
        expect(
          contrast(fill, before.a == 0 ? t.bg : before),
          greaterThanOrEqualTo(3),
        );
      }
    }
  });

  // spec: app-ui/calm-states-without-lines
  testWidgets('keyboard focus shows on the composer\'s attach button', (
    tester,
  ) async {
    await _openChat(tester);
    final attach = find.byKey(const Key('attach-image'));
    Focus.of(
      tester.element(find.descendant(of: attach, matching: find.byType(Icon))),
    ).requestFocus();
    await settle(tester);
    expect(
      tester
          .widget<Material>(
            find.descendant(of: attach, matching: find.byType(Material)).first,
          )
          .color,
      ArcadeTokens.calmLight.text,
    );
  });

  // spec: app-ui/calm-states-without-lines
  test('a switch that is on shows a tick, one that is off does not', () {
    final s = themeFor(AppTheme.calm, Brightness.light).switchTheme;
    expect(s.thumbIcon!.resolve({WidgetState.selected})!.icon, Icons.check);
    expect(s.thumbIcon!.resolve({}), isNull);
  });

  // spec: app-ui/calm-look
  testWidgets('the tab bar names only the chosen tab and reads out all', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    await _open(tester, _core());
    final bar = find.byKey(const Key('bottom-nav'));
    Finder named(String label) =>
        find.descendant(of: bar, matching: find.text(label));
    expect(named('Chats'), findsOneWidget);
    expect(named('Contacts'), findsNothing);
    expect(find.bySemanticsLabel('Contacts'), findsOneWidget);
    await tap(tester, find.byKey(const Key('tab-contacts')));
    expect(named('Contacts'), findsOneWidget);
    expect(named('Chats'), findsNothing);
    semantics.dispose();
  });

  // spec: app-ui/theme-choice
  testWidgets('every theme changes to every other one without an error', (
    tester,
  ) async {
    await _open(tester, _core());
    await tap(tester, find.byKey(const Key('tab-channels')));
    await tap(tester, find.byKey(const Key('tab-profile')));
    await openAppearance(tester);
    final [l, m, c, b] = [for (final t in AppTheme.values) t.name];
    for (final to in [l, m, l, c, l, b, m, c, m, b, c, b, l]) {
      final row = find.byKey(Key('app-theme-$to'));
      await tester.ensureVisible(row);
      await tester.tap(row);
      await settle(tester);
      expect(tester.takeException(), isNull, reason: to);
    }
  });
}
