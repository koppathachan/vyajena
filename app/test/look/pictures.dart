// theme-packs: The four themes look the same as before. Pictures of the main
// screens in every theme, light and dark, with the clock standing still. Not a
// test of its own: tools/compare-looks.sh takes two sets on one machine and
// compares them.
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/arcade/chain.dart';
import 'package:vyajena/app/arcade/fire.dart';
import 'package:vyajena/app/arcade/motion.dart';
import 'package:vyajena/app/arcade/moving_background.dart';
import 'package:vyajena/app/theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/chat/game_card.dart';
import 'package:vyajena/chat/sticker_text.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/push/cue_banner.dart';
import 'package:vyajena/push/notification_service.dart';

import '../chat/message_runs_test.dart' show msg;
import '../chat/reactions_test.dart' show by;
import '../shell/app_shell_test.dart' show aliceWithEverything;
import '../support/app.dart';
import '../support/fake_core_service.dart';

const _out = String.fromEnvironment('OUT');
final _all = GlobalKey();
final _gameId = Uint8List.fromList(List<int>.generate(16, (i) => i + 1));

Future<void> _font(String family, List<String> files) async {
  final loader = FontLoader(family);
  for (final file in files) {
    loader.addFont(
      Future.value(ByteData.sublistView(File(file).readAsBytesSync())),
    );
  }
  await loader.load();
}

Future<Uint8List> _photo() async {
  final recorder = ui.PictureRecorder();
  Canvas(recorder).drawRect(
    const Rect.fromLTWH(0, 0, 320, 240),
    Paint()
      ..shader = ui.Gradient.linear(Offset.zero, const Offset(320, 240), [
        const Color(0xFF3B2A73),
        const Color(0xFFFFC46B),
      ]),
  );
  final image = await recorder.endRecording().toImage(320, 240);
  return (await image.toByteData(
    format: ui.ImageByteFormat.png,
  ))!.buffer.asUint8List();
}

class _Look {
  _Look(this.tester, this.theme, this.mode, this.photo);

  final WidgetTester tester;
  final AppTheme theme;
  final ThemeMode mode;
  final Uint8List photo;

  Brightness get brightness =>
      mode == ThemeMode.dark ? Brightness.dark : Brightness.light;

  Future<void> shot(String name) async {
    await tester.runAsync(() async {
      for (final e in find.byType(Image).evaluate().toList()) {
        await precacheImage((e.widget as Image).image, e, onError: (_, _) {});
      }
    });
    await tester.pump();
    await tester.runAsync(() async {
      final boundary =
          _all.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      final image = await boundary.toImage();
      final png = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$_out/${theme.name}-${mode.name}-$name.png')
        ..parent.createSync(recursive: true)
        ..writeAsBytesSync(png!.buffer.asUint8List());
      image.dispose();
    });
  }

  void size(double width, double height) {
    tester.view.physicalSize = Size(width, height);
    tester.view.devicePixelRatio = 1;
  }

  void still(bool on) {
    if (on) {
      tester.platformDispatcher.accessibilityFeaturesTestValue =
          const FakeAccessibilityFeatures(disableAnimations: true);
    } else {
      tester.platformDispatcher.clearAccessibilityFeaturesTestValue();
    }
  }

  Future<FakeCoreService> open(FakeCoreService core) async {
    resetArcadeEntrances();
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(
      RepaintBoundary(
        key: _all,
        child: VyajenaApp(
          key: UniqueKey(),
          core: core,
          themeStore: MemoryThemeModeStore(mode, theme),
        ),
      ),
    );
    await core.open();
    await tester.pump();
    return core;
  }

  Future<void> alone(Widget child) async {
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(
      RepaintBoundary(
        key: _all,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeFor(theme, brightness),
          home: child,
        ),
      ),
    );
    await settle(tester);
  }

  Future<void> key(String key) => tap(tester, find.byKey(Key(key)).first);
}

FakeCoreService _everything() => aliceWithEverything()
  ..admin = true
  ..profiles = {
    'bob@chat': const ProfileInfo(
      displayName: 'Bobby',
      about: 'On the train',
      pet: MemberPetView(
        species: PetSpecies.canary,
        name: 'Tweety',
      ),
    ),
    'akira@chat': const ProfileInfo(
      pet: MemberPetView(species: PetSpecies.axolotl, name: 'Pip'),
    ),
  }
  ..displayNames = {'bob@chat': 'Bobby'}
  ..channelList = const [
    ChannelInfo(
      chatId: -1,
      channelId: 'channel-1',
      name: 'music',
      joined: true,
      archived: false,
      unread: 3,
    ),
    ChannelInfo(
      chatId: -2,
      channelId: 'channel-2',
      name: 'books',
      joined: false,
      archived: false,
      unread: 0,
    ),
  ];

FakeCoreService _chat(Uint8List photo) {
  final core = _everything()
    ..messages = [
      msg(1, 'Did everyone reach home?'),
      msg(2, 'The train was late'),
      msg(3, 'Reached. Traffic was bad near the bridge.', own: true),
    ];
  final text = core.receive(bob, 'Lunch on Sunday? https://example.com/a');
  core
    ..setReactions(text.id, [
      by('bob', ReactionPose.heart),
      by('alice', ReactionPose.thumbsUp),
      by('dan', ReactionPose.laughing, species: null),
    ])
    ..receive(akira, 'Look at this @alice', mentionsMe: true)
    ..receive(
      bob,
      'Yes',
      reply: ReplyQuote(
        to: alice,
        quote: 'Reached. Traffic was bad',
        kind: ReplyKind.text,
        durationMs: 0,
        thumbhash: Uint8List(0),
        originalDeleted: false,
      ),
    )
    ..receiveAudio(bob);
  for (final card in [
    null,
    CardView(
      link: FakeCoreService.cardLink('https://open.spotify.com/track/1'),
      note: 'For the way home',
      tiltMillidegrees: 2000,
    ),
  ]) {
    final image = core.receiveImage(bob, caption: 'Sunset', card: card);
    core.piPictures[image.id] = photo;
    core.cachedPictures[image.id] = photo;
  }
  core.setGame(
    0,
    core.gameView(
      gameId: _gameId,
      players: const [alice, bob],
      active: true,
      youArePlayer: true,
      yourTurn: true,
      playerOnTurn: alice,
      boxCols: 4,
      boxRows: 4,
      drawn: const [
        GameEdgeView(orientation: GameOrientation.vertical, row: 1, col: 2),
      ],
      lastMove: const GameLastMoveView(
        edge: GameEdgeView(
          orientation: GameOrientation.vertical,
          row: 1,
          col: 2,
        ),
        mover: bob,
        yours: false,
      ),
    ),
  );
  return core;
}

class _Kit extends StatefulWidget {
  const _Kit();

  @override
  State<_Kit> createState() => _KitState();
}

class _KitState extends State<_Kit> {
  final _focus = FocusNode();

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Everything')),
    floatingActionButton: FloatingActionButton(
      onPressed: () {},
      child: const Icon(Icons.add),
    ),
    bottomNavigationBar: NavigationBar(
      destinations: const [
        NavigationDestination(icon: Icon(Icons.chat), label: 'One'),
        NavigationDestination(icon: Icon(Icons.people), label: 'Two'),
      ],
    ),
    body: ListView(
      children: [
        MaterialBanner(
          content: const Text('A banner'),
          actions: [TextButton(onPressed: () {}, child: const Text('Fine'))],
        ),
        for (final (i, on) in [() {}, null].indexed)
          Wrap(
            spacing: 6,
            children: [
              FilledButton(
                autofocus: i == 0,
                onPressed: on,
                child: const Text('Filled'),
              ),
              ElevatedButton(onPressed: on, child: const Text('Elevated')),
              OutlinedButton(onPressed: on, child: const Text('Outlined')),
              TextButton(onPressed: on, child: const Text('Text')),
              IconButton(onPressed: on, icon: const Icon(Icons.star)),
            ],
          ),
        for (final decoration in const [
          InputDecoration(labelText: 'Label', hintText: 'Hint'),
          InputDecoration(labelText: 'Label', errorText: 'Wrong'),
          InputDecoration(hintText: 'Hint', helperText: 'Help'),
          InputDecoration(labelText: 'Off', enabled: false),
        ])
          Padding(
            padding: const EdgeInsets.all(8),
            child: TextField(decoration: decoration),
          ),
        for (final on in [true, false]) ...[
          SwitchListTile(
            title: const Text('Switch'),
            subtitle: const Text('Under it'),
            value: on,
            onChanged: (_) {},
          ),
          CheckboxListTile(
            title: const Text('Tick'),
            value: on,
            onChanged: (_) {},
          ),
        ],
        Wrap(
          spacing: 8,
          children: [
            const Chip(label: Text('Chip')),
            Badge.count(count: 7, child: const Icon(Icons.mail)),
            const Tooltip(message: 'Tip', child: Icon(Icons.info)),
            SegmentedButton<int>(
              segments: const [
                ButtonSegment(value: 1, label: Text('One')),
                ButtonSegment(value: 2, label: Text('Two')),
              ],
              selected: const {1},
              onSelectionChanged: (_) {},
            ),
          ],
        ),
        const Divider(),
        const Card(child: Padding(padding: EdgeInsets.all(12), child: Text('Card'))),
        const LinearProgressIndicator(value: 0.4),
        for (final style in [
          Theme.of(context).textTheme.displayLarge,
          Theme.of(context).textTheme.displayMedium,
          Theme.of(context).textTheme.displaySmall,
          Theme.of(context).textTheme.headlineLarge,
          Theme.of(context).textTheme.headlineMedium,
          Theme.of(context).textTheme.headlineSmall,
          Theme.of(context).textTheme.titleLarge,
          Theme.of(context).textTheme.titleMedium,
          Theme.of(context).textTheme.titleSmall,
          Theme.of(context).textTheme.labelLarge,
          Theme.of(context).textTheme.labelMedium,
          Theme.of(context).textTheme.labelSmall,
          Theme.of(context).textTheme.bodyLarge,
          Theme.of(context).textTheme.bodyMedium,
          Theme.of(context).textTheme.bodySmall,
        ])
          Text('Quick brown fox 123', style: style),
      ],
    ),
  );
}

void main() {
  late Uint8List photo;
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    // No speaker here.
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
          const MethodChannel('com.ryanheise.just_audio.methods'),
          (_) async => <String, Object?>{},
        );
    final sdk = Platform.environment['FLUTTER_ROOT'];
    const own = 'assets/fonts';
    await _font('PressStart2P', ['$own/PressStart2P-Regular.ttf']);
    await _font('Caveat', ['$own/Caveat.ttf']);
    for (final f in ['BallCaps', 'BallText']) {
      await _font(f, ['$own/$f-Regular.ttf', '$own/$f-Medium.ttf']);
    }
    await _font('monospace', ['/System/Library/Fonts/Menlo.ttc']);
    await _font('Roboto', [
      '$sdk/bin/cache/artifacts/material_fonts/Roboto-Regular.ttf',
      '$sdk/bin/cache/artifacts/material_fonts/Roboto-Medium.ttf',
      '$sdk/bin/cache/artifacts/material_fonts/Roboto-Bold.ttf',
    ]);
    await _font('MaterialIcons', [
      '$sdk/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
    ]);
  });

  final scenes = <String, Future<void> Function(_Look)>{
    'home': (l) async {
      l.still(false);
      await l.open(_everything());
      for (final ms in [150, 300, 500, 2100]) {
        await l.tester.pump(Duration(milliseconds: ms));
        await l.shot('home-$ms');
      }
    },
    'tabs': (l) async {
      l.size(390, 1500);
      final core = await l.open(_everything());
      await settle(l.tester);
      await l.shot('tabs-chats');
      for (final tab in ['channels', 'contacts', 'profile']) {
        await l.key('tab-$tab');
        await l.shot('tabs-$tab');
      }
      await openAppearance(l.tester);
      await l.shot('tabs-appearance');
      core.emit(
        const CoreEvent.connection(status: ConnectionStatus.connected),
      );
      await settle(l.tester);
      await l.shot('tabs-connected');
    },
    'chat': (l) async {
      l.size(390, 2600);
      await l.open(_chat(l.photo));
      await settle(l.tester);
      await tap(l.tester, find.byKey(const ValueKey('chat-main')));
      await settle(l.tester);
      await l.shot('chat-all');
      await l.tester.longPress(find.text('The train was late'));
      await settle(l.tester);
      await l.shot('chat-menu');
    },
    'send': (l) async {
      l.still(false);
      final core = _everything()..messages = [msg(1, 'hello')];
      await l.open(core);
      await settle(l.tester);
      await tap(l.tester, find.byKey(const ValueKey('chat-main')));
      await settle(l.tester);
      await l.tester.enterText(find.byKey(const Key('composer')), 'Ready?');
      await l.tester.pump();
      await l.shot('send-typed');
      await l.tester.tap(find.byKey(const Key('composer-send')));
      await l.tester.pump();
      await l.tester.pump();
      for (final (i, ms) in [100, 250, 200, 200, 400].indexed) {
        await l.tester.pump(Duration(milliseconds: ms));
        await l.shot('send-$i');
      }
      core.receive(bob, 'Yes');
      await l.tester.pump();
      for (final ms in [100, 250, 300]) {
        await l.tester.pump(Duration(milliseconds: ms));
        await l.shot('receive-$ms');
      }
    },
    'failed': (l) async {
      final core = _everything()
        ..messages = [
          msg(1, 'hello', own: true),
          msg(2, 'again', own: true),
        ];
      await l.open(core);
      await settle(l.tester);
      await tap(l.tester, find.byKey(const ValueKey('chat-main')));
      core.setStatus(2, const SendState.failed(reason: 'no connection'));
      await settle(l.tester);
      await l.shot('failed');
    },
    'compose': (l) async {
      await l.open(_everything()..messages = [msg(1, 'hello')]);
      await settle(l.tester);
      await tap(l.tester, find.byKey(const ValueKey('chat-main')));
      await l.key('attach-image');
      await l.shot('compose-attach');
      await l.key('attach-card');
      await l.shot('compose-card');
    },
    'group': (l) async {
      l.size(390, 1200);
      await l.open(_everything());
      await settle(l.tester);
      await tap(l.tester, find.byKey(const ValueKey('chat-100')));
      await tap(l.tester, find.byTooltip('Menu'));
      await l.shot('group-menu');
      await l.tester.tapAt(const Offset(10, 600));
      await settle(l.tester);
      await l.shot('group-empty');
    },
    'pet': (l) async {
      await l.open(
        FakeCoreService(storedUser: bob)
          ..pet = const PetView(status: PetStatus.none, fullness: 0),
      );
      await settle(l.tester);
      await l.key('pick-species-canary');
      await l.shot('pet-pick');
    },
    'nudge': (l) async {
      await l.open(
        _everything()
          ..advisory = const UpdateAdvisory(
            latestAppVersion: '9.0.0',
            minAppVersion: '',
            displayName: 'Home',
          ),
      );
      await settle(l.tester);
      await settle(l.tester);
      await l.shot('nudge');
    },
    'desktop': (l) async {
      l.size(1000, 700);
      debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
      try {
        await l.open(_chat(l.photo));
        await settle(l.tester);
        await tap(l.tester, find.byKey(const ValueKey('chat-main')));
        await l.shot('desktop');
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    },
    'game': (l) async {
      await l.alone(
        GameBoardScreen(core: _chat(l.photo), chatId: 0, gameId: _gameId),
      );
      await l.shot('game');
    },
    'kit': (l) async {
      l.size(390, 2400);
      await l.alone(const _Kit());
      await l.shot('kit');
      await l.tester.tap(find.byType(TextField).first);
      await settle(l.tester);
      await l.shot('kit-focus');
      final context = l.tester.element(find.byType(_Kit));
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(const SnackBar(content: Text('Snack')));
      await settle(l.tester);
      await l.shot('kit-snack');
      showDialog<void>(
        context: context,
        builder: (_) => AlertDialog(
          title: const Text('Sure?'),
          content: const TextField(decoration: InputDecoration(labelText: 'Why')),
          actions: [TextButton(onPressed: () {}, child: const Text('Yes'))],
        ),
      ).ignore();
      await settle(l.tester);
      await l.shot('kit-dialog');
    },
    'sticker': (l) async {
      await l.alone(
        Builder(
          builder: (context) => TextButton(
            onPressed: () => editStickerText(
              context,
              preview: const ColoredBox(color: Colors.teal),
            ),
            child: const Text('open'),
          ),
        ),
      );
      await l.tester.tap(find.text('open'));
      await settle(l.tester);
      await l.shot('sticker');
    },
    'cue': (l) async {
      final banners = CueBanners();
      addTearDown(banners.dispose);
      await l.alone(
        Scaffold(
          body: CueBannerOverlay(
            banners: banners,
            onOpen: (_) {},
            child: const SizedBox.expand(),
          ),
        ),
      );
      banners.show(const InAppCue(chatId: 7, sender: 'Bobby', text: '2 new in Work'));
      await settle(l.tester);
      await l.shot('cue');
      banners.dismiss(7);
      await settle(l.tester);
    },
  };

  for (final theme in AppTheme.values) {
    for (final mode in [
      if (!theme.alwaysDark) ThemeMode.light,
      ThemeMode.dark,
    ]) {
      for (final MapEntry(key: name, value: scene) in scenes.entries) {
        testWidgets('${theme.name} ${mode.name} $name', (tester) async {
          await tester.runAsync(() async => photo = await _photo());
          final look = _Look(tester, theme, mode, photo)
            ..size(390, 844)
            ..still(true);
          addTearDown(tester.view.reset);
          addTearDown(
            tester.platformDispatcher.clearAccessibilityFeaturesTestValue,
          );
          fire.restart(1);
          spriteClock.elapsed = Duration.zero;
          wind.elapsed = Duration.zero;
          await scene(look);
          await tester.pumpWidget(const SizedBox());
        });
      }
    }
  }
}
