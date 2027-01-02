import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/balls.dart';
import 'package:vyajena/app/arcade/chain.dart';
import 'package:vyajena/app/arcade/fire.dart';
import 'package:vyajena/app/arcade/power_ball.dart';
import 'package:vyajena/app/arcade/push_button.dart';
import 'package:vyajena/app/arcade/theme_pack.dart';
import 'package:vyajena/app/arcade/tokens.dart';
import 'package:vyajena/app/theme_mode.dart';

import '../shell/app_shell_test.dart';
import '../support/app.dart';
import '../support/themes.dart';

typedef _Json = Map<String, dynamic>;

/// The bundled pack [id] with [change] made to it.
String _pack(String id, [void Function(_Json pack)? change]) {
  final pack = jsonDecode(File(packFile(id)).readAsStringSync()) as _Json;
  change?.call(pack);
  return jsonEncode(pack);
}

/// Offers the bundled packs, those of [off] turned off, and [more] after them.
void _offer({Set<String> off = const {}, Map<String, String> more = const {}}) {
  addTearDown(offerBundledThemes);
  AppTheme.offer(
    jsonEncode([
      for (final id in ['lavender', 'arcadeMax', 'calm', 'bouncy'])
        {'id': id, 'on': !off.contains(id)},
      for (final id in more.keys) {'id': id, 'on': true},
    ]),
    (id) => more[id] ?? _pack(id),
    bundled,
  );
}

List<String> get _names => [for (final t in AppTheme.values) t.name];

Future<void> _open(WidgetTester tester, ThemeModeStore store) async {
  tester.view
    ..physicalSize = const Size(390, 844)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final core = aliceWithEverything();
  await tester.pumpWidget(
    VyajenaApp(
      key: UniqueKey(),
      core: core,
      themeStore: store,
      keptLook: await store.kept(),
    ),
  );
  await core.open();
  await settle(tester);
}

void main() {
  group('A theme is a pack of data', () {
    // spec: theme-packs/a-theme-is-a-pack-of-data
    test('every bundled pack passes its checks, in the order of the list', () {
      final list = File(packListFile).readAsStringSync();
      for (final id in packsOn(list)) {
        expect(readPack(id, _pack(id)).name, id);
      }
      expect(
        [for (final t in AppTheme.values) (t.label, t.description)],
        [
          ('A Lavender dream', 'Lavender, all drawn by hand, sounds'),
          ('Arcade Max', 'Pixel titles, fire, a power ball, sounds'),
          ('If you have ADHD', 'No lines, no motion, silent'),
          ('Bouncy Balls', 'Round and see-through, moving balls, sounds'),
        ],
      );
    });

    // spec: theme-packs/a-theme-is-a-pack-of-data
    test('the app reads them from its own assets', () {
      final assets = File('pubspec.yaml').readAsStringSync();
      expect(assets, contains('- $packListFile'));
      for (final id in _names) {
        expect(assets, contains('- assets/themes/$id/'));
      }
    });

    // spec: theme-packs/a-theme-is-a-pack-of-data
    test('a pack with one set of colours is always light or always dark', () {
      expect(Themes.arcadeMax.alwaysDark, isTrue);
      final light = readPack('calm', _pack('calm', (p) => p.remove('dark')));
      expect(light.oneBrightness, isTrue);
      expect(light.alwaysDark, isFalse);
      expect(light.tokens(Brightness.dark).brightness, Brightness.light);
    });

    // spec: theme-packs/a-theme-is-a-pack-of-data
    testWidgets('a new mix is offered and drawn', (tester) async {
      reduceMotion(tester);
      _offer(
        more: {
          'mix': _pack('calm', (p) {
            p['id'] = 'mix';
            p['name'] = 'A new mix';
            p['parts']['backdrop'] = 'balls';
            p['parts']['tabs'] = 'pushButtons';
            p['styles']['navLabel'] = p['styles']['labelSmall'];
          }),
        },
      );
      await _open(
        tester,
        MemoryThemeModeStore(ThemeMode.light, AppTheme.kept('mix')),
      );
      expect(find.byType(BallBackdrop), findsWidgets);
      expect(find.byType(PushButton), findsWidgets);
      expect(find.text('Chats'), findsWidgets);
      await tap(tester, find.byKey(const Key('tab-profile')));
      await openAppearance(tester);
      expect(find.text('A new mix'), findsOneWidget);
    });
  });

  group('Screens ask for parts, not themes', () {
    // spec: theme-packs/screens-ask-for-parts-not-themes
    testWidgets('the chain hangs in a pack with the colours of another', (
      tester,
    ) async {
      reduceMotion(tester);
      _offer(
        more: {
          'chained': _pack('calm', (p) {
            p['id'] = 'chained';
            p['parts']['barEdge'] = 'chain';
            p['sizes']['barHeight'] = 88;
          }),
        },
      );
      final theme = AppTheme.kept('chained');
      await _open(tester, MemoryThemeModeStore(ThemeMode.light, theme));
      expect(
        find.byWidgetPredicate(
          (w) => w is CustomPaint && w.painter is ChainPainter,
        ),
        findsWidgets,
      );
      final context = tester.element(find.byKey(const Key('bottom-nav')));
      expect(context.arcade.bg, Themes.calm.light.bg);
    });

    // spec: theme-packs/screens-ask-for-parts-not-themes
    testWidgets('every part is drawn in every theme', (tester) async {
      reduceMotion(tester);
      final parts = <String, List<Enum>>{
        'backdrop': BackdropLook.values,
        'barEdge': BarEdgeLook.values,
        'tabs': TabsLook.values,
        'actions': ActionLook.values,
        'icons': IconLook.values,
        'rows': RowLook.values,
        'sent': SentLook.values,
        'received': ReceivedLook.values,
        'card': CardLook.values,
        'petState': PetStateLook.values,
        'games': GamesLook.values,
      };
      for (final from in ['lavender', 'arcadeMax', 'calm', 'bouncy']) {
        for (var step = 0; step < 4; step++) {
          final pack = _pack(from, (p) {
            p['id'] = 'mix';
            p['sounds'] = false;
            for (final (i, MapEntry(:key, :value)) in parts.entries.indexed) {
              p['parts'][key] = value[(step + i) % value.length].name;
            }
            p['styles']['navLabel'] = p['styles']['labelSmall'];
            // The palettes are made for their own backdrops.
            p['parts']['backdrop'] = jsonDecode(
              _pack(from),
            )['parts']['backdrop'];
          });
          _offer(more: {'mix': pack});
          expect(_names, contains('mix'), reason: '$from $step');
          await _open(
            tester,
            MemoryThemeModeStore(ThemeMode.dark, AppTheme.kept('mix')),
          );
          await tap(tester, find.byKey(const Key('tab-contacts')));
          await tap(tester, find.byKey(const Key('tab-chats')));
          await tap(tester, find.byKey(const ValueKey('chat-main')));
          expect(tester.takeException(), isNull, reason: '$from $step');
          await tester.pumpWidget(const SizedBox());
        }
      }
    });

    // spec: theme-packs/screens-ask-for-parts-not-themes
    test('no file of the app names a theme', () {
      final named = RegExp(
        r"'(lavender|arcadeMax|calm|bouncy)'"
        r'|(?<!ThemeSounds)\.(lavender|arcadeMax|calm|bouncy)\b'
        r'|\.(cabinet|handwritten|lineless|monospace)\b',
      );
      // Where the default theme's id is written down.
      const kept = 'lib/app/arcade/app_theme.dart';
      final found = [
        for (final file in Directory('lib').listSync(recursive: true))
          if (file is File && file.path.endsWith('.dart') && file.path != kept)
            for (final (i, line) in file.readAsLinesSync().indexed)
              if (named.hasMatch(line)) '${file.path}:${i + 1}: $line',
      ];
      expect(found, isEmpty);
      expect(named.hasMatch("if (theme.name == 'bouncy')"), isTrue);
      expect(named.hasMatch('context.arcade.bouncy'), isTrue);
    });
  });

  // spec: theme-packs/the-four-themes-look-the-same-as-before
  test('the kept ids, sounds and parts are those of before', () {
    String parts(AppTheme t) {
      final l = t.dark.look;
      return [
        l.boxes, l.backdrop, l.barEdge, l.tabs, l.actions, //
        l.icons, l.rows, l.sent, l.received, l.card,
      ].map((p) => p.name).join(' ');
    }

    expect(
      {for (final t in AppTheme.values) t.name: (t.sounds.theme, parts(t))},
      {
        'lavender': (
          'lavender',
          'sketch none sketch bar material bob slide none none polaroid',
        ),
        'arcadeMax': (
          'arcadeMax',
          'ruled fire chain pushButtons pushButton burn slide powerBall slide '
              'cartridge',
        ),
        'calm': (
          null,
          'filled none none filled material still none none none polaroid',
        ),
        'bouncy': (
          'bouncy',
          'round balls none balls ball pop bounce bounce bounce polaroid',
        ),
      },
    );
  });

  group('A pack can be turned off', () {
    setUp(() => SharedPreferences.setMockInitialValues({'app-theme': 'bouncy'}));

    // spec: theme-packs/a-pack-can-be-turned-off
    testWidgets('its user sees the default, and it is not offered', (
      tester,
    ) async {
      reduceMotion(tester);
      _offer(off: {'bouncy'});
      const store = DeviceThemeModeStore();
      expect(await store.loadTheme(), Themes.lavender);
      await _open(tester, store);
      final nav = tester.element(find.byKey(const Key('bottom-nav')));
      expect(nav.look, same(Themes.lavender.light.look));
      await tap(tester, find.byKey(const Key('tab-profile')));
      await openAppearance(tester);
      expect(find.byKey(const Key('app-theme-calm')), findsOneWidget);
      expect(find.byKey(const Key('app-theme-bouncy')), findsNothing);
      await tester.pumpWidget(const SizedBox());

      offerBundledThemes();
      expect(await store.loadTheme(), Themes.bouncy);
    });

    // spec: theme-packs/a-pack-can-be-turned-off
    test('another choice meanwhile stays', () async {
      const store = DeviceThemeModeStore();
      _offer(off: {'bouncy'});
      await store.saveTheme(Themes.calm);
      offerBundledThemes();
      expect(await store.loadTheme(), Themes.calm);
    });

    // spec: theme-packs/a-pack-can-be-turned-off
    test('a notification plays the sound of the default', () async {
      expect(await notificationSounds(), const ThemeSounds('bouncy'));
      _offer(off: {'bouncy'});
      expect(await notificationSounds(), const ThemeSounds('lavender'));
    });

    // spec: theme-packs/a-pack-can-be-turned-off
    test('the default is always on', () {
      _offer(off: {'lavender', 'calm'});
      expect(_names, ['lavender', 'arcadeMax', 'bouncy']);
      expect(packsOn('[]'), ['lavender']);
    });
  });

  group('A pack is checked before it is offered', () {
    final wrong = <String, (void Function(_Json), String)>{
      'a newer format': ((p) => p['format'] = 2, 'format 2 is newer'),
      'another id': ((p) => p['id'] = 'arcade', 'another id'),
      'no name': ((p) => p.remove('name'), 'name is missing'),
      'an unknown part': (
        (p) => p['parts']['backdrop'] = 'rain',
        'parts.backdrop cannot be rain',
      ),
      'a missing part': ((p) => p['parts'].remove('tabs'), 'parts.tabs'),
      'an unknown font': (
        (p) => p['faces']['title']['family'] = 'Papyrus',
        'no font Papyrus',
      ),
      'sounds by a name': (
        (p) => p['sounds'] = 'meow',
        'sounds cannot be meow',
      ),
      'a missing text style': (
        (p) => p['styles'].remove('bodyLarge'),
        'styles.bodyLarge is missing',
      ),
      'a font that is not set': (
        (p) => p['styles']['bodyLarge']['face'] = 'written',
        'faces.written is missing',
      ),
      'a number out of range': (
        (p) => p['sizes']['lineWidth'] = 40,
        'sizes.lineWidth cannot be 40',
      ),
      'an unknown name': ((p) => p['colour'] = 1, 'colour is not known'),
      'no colours': (
        (p) => p
          ..remove('light')
          ..remove('dark'),
        'no colours',
      ),
      'a colour that is none': (
        (p) => p['light']['bg'] = 'green',
        'light.bg cannot be green',
      ),
      'filled boxes without their fills': (
        (p) => p['light'].remove('fills'),
        'light.fills is missing',
      ),
      'unreadable text': (
        (p) => p['light']['text'] = '#AAAAAA',
        'text on the page has a contrast of',
      ),
    };
    for (final MapEntry(key: name, value: (change, reason)) in wrong.entries) {
      // spec: theme-packs/a-pack-is-checked-before-it-is-offered
      test('$name: left out, and the app works without it', () {
        final pack = _pack('calm', change);
        expect(
          () => readPack('calm', pack),
          throwsA(
            isA<PackError>().having((e) => e.reason, 'reason', contains(reason)),
          ),
        );
        _offer(more: {'calm': pack});
        expect(_names, isNot(contains('calm')));
        expect(AppTheme.kept('calm'), Themes.lavender);
      });
    }

    // spec: theme-packs/a-pack-is-checked-before-it-is-offered
    test('text is readable over what moves behind it', () {
      expect(
        () => readPack(
          'calm',
          _pack('calm', (p) {
            p['parts']['backdrop'] = 'balls';
            p['light']['muted'] = '#6F6F6F';
            p['light']['bg'] = '#FFFFFF';
          }),
        ),
        throwsA(isA<PackError>()),
      );
    });

    // spec: theme-packs/a-pack-is-checked-before-it-is-offered
    test('a pack whose folder has no sounds is left out', () {
      _offer(more: {'calm': _pack('calm', (p) => p['sounds'] = true)});
      expect(_names, isNot(contains('calm')));
    });

    // spec: theme-packs/a-pack-is-checked-before-it-is-offered
    test('a broken file is left out', () {
      _offer(more: {'bouncy': '{"format": 1,'});
      expect(_names, ['lavender', 'arcadeMax', 'calm']);
    });
  });

  // spec: theme-packs/a-pack-cannot-override-the-user-s-phone-settings
  testWidgets('with reduced motion the fire stands still and no power ball '
      'flies', (tester) async {
    reduceMotion(tester);
    await _open(
      tester,
      MemoryThemeModeStore(ThemeMode.dark, Themes.arcadeMax),
    );
    await tap(tester, find.byKey(const ValueKey('chat-main')));
    expect(find.byType(FireBackdrop), findsWidgets);
    expect(fire.moving, isFalse);
    await tester.enterText(find.byKey(const Key('composer')), 'hello');
    await tester.pump();
    await tester.tap(find.byTooltip('Send'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(
      find.byWidgetPredicate(
        (w) => w is CustomPaint && w.painter is PowerBallPainter,
      ),
      findsNothing,
    );
  });
}
