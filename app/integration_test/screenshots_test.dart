// Store screenshots (app-release: Store listing and icons; design D15). The
// app runs on the FAKE core with sample users and text, never a real group or
// a real server. Run with app/store/screenshots.sh <device id> <ios|android> on a
// throwaway simulator or emulator.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:vyajena/app/app.dart';
import 'package:vyajena/app/arcade/app_theme.dart';
import 'package:vyajena/app/theme_mode.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/src/rust/api/core.dart' as rust;
import 'package:vyajena/src/rust/frb_generated.dart' show RustLib;

import '../test/chat/chat_list_redesign_test.dart' as rows;
import '../test/chat/groups_test.dart' as groups;
import '../test/support/app.dart' show openAppearance, openProfileTab;
import '../test/support/fake_core_service.dart';
import '../test/support/themes.dart';

const ammu = UserRef(username: 'ammu', serverId: 'home');
const appu = UserRef(username: 'appu', serverId: 'home');
const me = UserRef(username: 'akira', serverId: 'home');

/// When the sample chat happened: [minutes] before the picture is taken.
int ago(int minutes) =>
    DateTime.now().subtract(Duration(minutes: minutes)).millisecondsSinceEpoch;

ChatMessage text(
  int id,
  UserRef from,
  String body, {
  bool mine = false,
  int minutes = 1,
}) => ChatMessage(
  id: id,
  chatId: 0,
  sender: from,
  senderDevice: mine ? 'aa11' : 'bb${id}2',
  outgoing: mine,
  ownUser: mine,
  body: ChatBody.text(text: body),
  mentions: const [],
  mentionsMe: false,
  acceptedAtMs: ago(minutes),
  status: mine ? const SendState.accepted() : null,
);

/// The fake core with the real pictures of the pets.
class _SampleCore extends FakeCoreService {
  _SampleCore() : super(storedUser: me);

  @override
  PetSprite petSprite(PetSpecies species, PetAnimation animation) =>
      rust.petSprite(species: species, animation: animation);
}

/// The sample group: three people, a short family chat.
FakeCoreService sampleCore() => _SampleCore()
  ..pet = const PetView(
    status: PetStatus.alive,
    species: PetSpecies.raccoon,
    name: 'Noodle',
    animation: PetAnimation.idle,
    fullness: 0.7,
  )
  ..profiles = {
    'ammu@home': const ProfileInfo(
      displayName: 'Amma',
      pet: MemberPetView(species: PetSpecies.canary, name: 'Tweety'),
    ),
    'appu@home': const ProfileInfo(
      displayName: 'Appu',
      pet: MemberPetView(species: PetSpecies.axolotl, name: 'Pip'),
    ),
  }
  ..dmChats = [
    rows.dm(102, ammu, at: ago(40), unread: 1),
    rows.dm(103, appu, at: ago(95)),
  ]
  ..admin = true
  ..displayNames = {
    'ammu@home': 'Amma',
    'appu@home': 'Appu',
    'akira@home': 'Akira',
  }
  ..memberDevices = [
    const MemberDevice(user: me, device: 'aa11'),
    const MemberDevice(user: me, device: 'aa22'),
    const MemberDevice(user: ammu, device: 'bb12'),
    const MemberDevice(user: appu, device: 'cc13'),
  ]
  ..groupChats = [
    groups.group(100, 'Weekend', unread: 2),
    groups.group(101, 'Book club'),
  ]
  ..messages = [
    text(1, ammu, 'Did everyone reach home?', minutes: 30),
    text(2, appu, 'Yes, just now 🙂', minutes: 25),
    text(3, appu, 'The train was late again', minutes: 25),
    text(
      4,
      me,
      'Reached. Traffic was bad near the bridge.',
      mine: true,
      minutes: 20,
    ),
    text(5, ammu, 'Good. Lunch at ours on Sunday?', minutes: 12),
    text(6, ammu, 'I am making biryani', minutes: 12),
    text(7, appu, "I'll bring the payasam", minutes: 8),
    text(8, me, 'Count me in!', mine: true, minutes: 2),
    text(9, me, 'Shall I bring anything?', mine: true, minutes: 2),
  ];

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  var converted = false;
  setUpAll(() async {
    await RustLib.init();
    await AppTheme.load();
  });

  Future<void> shot(WidgetTester tester, String name) async {
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // Android draws to an image for screenshots; convert the surface once.
    if (Platform.isAndroid && !converted) {
      await binding.convertFlutterSurfaceToImage();
      converted = true;
    }
    // The Arcade theme runs perpetual sprite motion, so pumpAndSettle never
    // settles; pump a bounded duration to render the frame instead.
    await tester.pump(const Duration(milliseconds: 700));
    await binding.takeScreenshot(name);
  }

  // spec: app-release/store-listing-and-icons
  testWidgets('Screenshots show no real chat: the fake core\'s sample group '
      'only', (tester) async {
    Future<void> start(AppTheme theme, ThemeMode mode) async {
      final core = sampleCore();
      await tester.pumpWidget(const SizedBox());
      await tester.pumpWidget(
        VyajenaApp(
          key: UniqueKey(),
          core: core,
          themeStore: MemoryThemeModeStore(mode, theme),
        ),
      );
      await core.open();
      core.emit(const CoreEvent.connection(status: ConnectionStatus.connected));
      for (var i = 0; i < 15; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Future<void> openChat() async {
      await tester.tap(find.byKey(const ValueKey('chat-main')));
      await tester.pump();
    }

    await start(Themes.lavender, ThemeMode.light);
    await openChat();
    await shot(tester, '1-lavender-chat');

    await start(Themes.arcadeMax, ThemeMode.dark);
    await openChat();
    await shot(tester, '2-arcade-max-chat');

    await start(Themes.lavender, ThemeMode.light);
    await shot(tester, '3-chats');
    await openProfileTab(tester);
    await openAppearance(tester);
    await shot(tester, '4-looks');

    await start(Themes.lavender, ThemeMode.dark);
    await openChat();
    await shot(tester, '5-lavender-dark');

    await start(Themes.arcadeMax, ThemeMode.dark);
    await shot(tester, '6-arcade-max-chats');
  });
}
