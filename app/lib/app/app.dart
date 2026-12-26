// The app shell: theme, lifecycle, the named routes (flutter-app design D3)
// and the first screen, which follows the core's state: join or link when
// this device has no user yet, the group (create, wait or chat) once it has.
import 'dart:async';

import 'package:flutter/material.dart';

import '../chat/chat_model.dart';
import '../chat/gallery.dart';
import '../chat/group_gate.dart';
import '../chat/picture_picker.dart';
import '../chat/sticker_library.dart';
import '../chat/sticker_plugins.dart';
import '../chat/video_plugins.dart';
import '../chat/voice_plugins.dart';
import '../core/core_service.dart';
import '../onboarding/onboarding_screen.dart';
import '../shell/removed_screen.dart';
import '../update/update_gate.dart';
import '../push/push_platform.dart';
import 'background_task.dart';
import '../push/notification_service.dart';
import '../push/open_conversation.dart';
import '../push/push_service.dart';
import 'errors.dart';
import 'lifecycle.dart';
import 'routes.dart';
import 'share_intake.dart';
import 'shell_app_bar.dart';
import 'arcade/app_theme.dart';
import 'arcade/tokens.dart';
import '../chat/game_sounds.dart';
import '../chat/send_sound.dart';
import '../push/cue_banner.dart';
import 'theme.dart';
import 'theme_mode.dart';

/// The app, over [core]. Pump it before opening the core: its chat model
/// follows the core's events from the start.
class VyajenaApp extends StatefulWidget {
  const VyajenaApp({
    super.key,
    required this.core,
    this.networkChanges,
    this.push,
    this.background,
    this.pictures = const GalleryPicker(),
    this.voice = const DeviceVoicePlugins(),
    this.segmenter = const DeviceSegmenter(),
    this.video = const DeviceVideoSource(),
    this.gallery = const DevicePhoneGallery(),
    this.stickerClips = const DeviceStickerClips(),
    this.themeStore = const DeviceThemeModeStore(),
    this.keptLook,
    this.sendSound,
    this.cueSound,
  });

  final CoreService core;

  /// Where the Auto/Light/Dark choice is kept (app-ui: Arcade look); the
  /// phone's store, or a memory one in widget tests.
  final ThemeModeStore themeStore;

  /// What [themeStore] holds, when it was read before the first frame.
  final KeptLook? keptLook;

  /// Where a picture to send comes from (app-ui: Send an image); the
  /// gallery, or a fake in widget tests.
  final PicturePicker pictures;

  /// The microphone and speaker for voice messages (app-ui: Record a voice
  /// message; Play a voice message); the phone's, or fakes in widget tests.
  final VoicePlugins voice;

  /// The platform's on-device subject segmentation for stickers (app-ui:
  /// Create a sticker); the phone's, or a fake in widget tests.
  final Segmenter segmenter;

  /// Where a video to send comes from and how it is normalized (app-ui: Send a
  /// video); the phone's camera/gallery and native plugin, or a fake in tests.
  final VideoSource video;

  /// The phone's gallery, which photos and videos are saved to (app-ui: Save a
  /// photo or video); a fake in widget tests.
  final PhoneGallery gallery;

  /// Where a video sticker's clip comes from (app-ui: Make a video sticker); the
  /// phone's gallery and media framework, or a fake in widget tests.
  final StickerClips stickerClips;

  /// arcade-sounds: the outgoing send sound; the phone's speaker by default, a
  /// fake in widget tests. When null the app uses [DeviceSendSound].
  final SendSound? sendSound;

  /// The in-app message cue's sound (change `inapp-message-cue`); the phone's
  /// speaker by default, a fake in widget tests.
  final SendSound? cueSound;

  /// The phone's network changes (see [CoreLifecycle.networkChanges]).
  final Stream<bool>? networkChanges;

  /// The phone's push service (app-ui: Push notifications); none in most
  /// widget tests.
  final PushPlatformApi? push;

  /// The phone's short background time for finishing a send (app-ui: Finish
  /// sends in the background); none in most widget tests.
  final BackgroundTaskApi? background;

  @override
  State<VyajenaApp> createState() => _VyajenaAppState();
}

class _VyajenaAppState extends State<VyajenaApp> {
  late final ChatModel _chat = ChatModel(widget.core);
  late final StickerLibrary _stickerLibrary = CoreStickerLibrary(widget.core);
  late final ThemeModeController _theme = ThemeModeController(
    widget.themeStore,
    widget.keptLook,
  );

  /// Each theme's sounds, loaded when that theme first plays one.
  final Map<String, SendSound> _players = {};
  final CueBanners _cues = CueBanners();

  SendSound? _player(String? asset, SendSound? injected) => asset == null
      ? null
      : injected ??
            _players.putIfAbsent(asset, () => DeviceSendSound(asset: asset));

  SendSound? get _sendSound => _player(_theme.sounds.send, widget.sendSound);

  SendSound? get _receiveSound =>
      _player(_theme.sounds.receive, widget.cueSound);

  /// Loads the theme's sounds, so the first one is not late.
  void _loadSounds() {
    _sendSound;
    _receiveSound;
  }

  /// arcade-sounds: play the theme's send sound, if it has one.
  void _playSend() => _sendSound?.playSend();

  /// arcade-sounds: play the theme's receive sound, if it has one.
  void _playReceive() => _receiveSound?.playSend();

  late final GameSounds _gameSounds = GameSounds(
    core: widget.core,
    playReceive: _playReceive,
  );

  /// arcade-sounds: Sounds follow the theme. Saves the theme's
  /// notification sound for the iOS extension and the Android wake.
  void _saveNotificationSound() {
    final api = widget.push;
    if (api == null) return;
    unawaited(
      api
          .saveNotificationSound(_theme.sounds)
          .catchError((Object _) {}),
    );
  }

  PushService? _push;
  NotificationService? _notifications;

  /// The app's navigator and messenger, so an inbound share (which can arrive
  /// while no chat is on screen) can open the picker and show a snackbar from
  /// the app root (change `message-actions-share`).
  final _navigatorKey = GlobalKey<NavigatorState>();
  final _messengerKey = GlobalKey<ScaffoldMessengerState>();
  late final ShareIntake _shareIntake = ShareIntake(
    core: widget.core,
    navigatorKey: _navigatorKey,
    messengerKey: _messengerKey,
  );

  @override
  void initState() {
    super.initState();
    unawaited(_theme.restore().then((_) {
        _loadSounds();
        _saveNotificationSound();
      }));
    _theme.theme
      ..addListener(_saveNotificationSound)
      ..addListener(_loadSounds);
    _gameSounds.start();
    final api = widget.push;
    if (api != null) {
      _push = PushService(core: widget.core, api: api)..start();
      _notifications = NotificationService(
        core: widget.core,
        api: api,
        onOpen: _open,
        storeReadable: widget.background?.protectedDataAvailable,
        // arcade-sounds: the live theme in the foreground; the headless wake
        // uses the default that reads the phone's store.
        sounds: () async => _theme.sounds,
        senderName: (user) async {
          await _chat.names.load([user]);
          return _chat.names.of(user);
        },
        onCue: (cue, {required sound}) {
          _cues.show(cue);
          if (sound) _playReceive();
        },
      )..start();
    }
    _shareIntake.start();
  }

  /// A tapped notification: once the core is open, the conversation it names.
  Future<void> _open(NotificationTap tap) async {
    final core = widget.core;
    if (core.state.value == CoreState.opening) {
      final ready = Completer<void>();
      void listener() {
        if (core.state.value != CoreState.opening && !ready.isCompleted) {
          ready.complete();
        }
      }

      core.state.addListener(listener);
      await ready.future;
      core.state.removeListener(listener);
    }
    final navigator = _navigatorKey.currentState;
    if (core.state.value != CoreState.ready || navigator == null) return;
    await openTappedConversation(
      navigator: navigator,
      core: core,
      chat: _chat,
      tap: tap,
    );
  }

  @override
  void dispose() {
    _notifications?.dispose();
    _theme.theme
      ..removeListener(_saveNotificationSound)
      ..removeListener(_loadSounds);
    unawaited(_gameSounds.dispose());
    _shareIntake.stop();
    _push?.dispose();
    _chat.dispose();
    _theme.dispose();
    for (final player in [
      ..._players.values,
      ?widget.sendSound,
      ?widget.cueSound,
    ]) {
      unawaited(player.dispose());
    }
    _cues.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => CoreLifecycle(
    core: widget.core,
    networkChanges: widget.networkChanges,
    push: widget.push,
    background: widget.background,
    child: PicturePickerScope(
      picker: widget.pictures,
      child: VoiceScope(
        plugins: widget.voice,
        child: SegmenterScope(
          segmenter: widget.segmenter,
          child: VideoScope(
            source: widget.video,
            stickerClips: widget.stickerClips,
            child: GalleryScope(
              gallery: widget.gallery,
              child: StickerLibraryScope(
              library: _stickerLibrary,
              child: ThemeModeScope(
                controller: _theme,
                child: SendSoundScope(
                  play: _playSend,
                  // app-ui: Theme choice. The theme gives both palettes; the
                  // Auto/Light/Dark choice picks between them.
                  child: ListenableBuilder(
                    listenable: Listenable.merge([_theme, _theme.theme]),
                    builder: (context, _) => MaterialApp(
                      title: 'Vyajena',
                      navigatorKey: _navigatorKey,
                      scaffoldMessengerKey: _messengerKey,
                      // Never the debug banner, also in profile builds and screenshots
                      // (app-release design D7).
                      debugShowCheckedModeBanner: false,
                      theme: themeFor(_theme.theme.value, Brightness.light),
                      darkTheme: themeFor(_theme.theme.value, Brightness.dark),
                      themeMode: _theme.value,
                      // The text scale is capped (app-ui: Arcade motion).
                      builder: (context, child) => MediaQuery(
                        data: MediaQuery.of(context).copyWith(
                          textScaler: MediaQuery.textScalerOf(
                            context,
                          ).clamp(maxScaleFactor: maxTextScale),
                          // Calm stillness: Calm counts as reduced motion.
                          disableAnimations:
                              _theme.theme.value == AppTheme.calm ||
                              MediaQuery.disableAnimationsOf(context),
                        ),
                        // app-ui: Update nudge. The blocking "please update"
                        // screen covers the whole navigator, whatever screen
                        // is open.
                        child: MustUpdateCover(
                          core: widget.core,
                          child: CueBannerOverlay(
                            banners: _cues,
                            onOpen: (chatId) => unawaited(
                              _open(NotificationTap(chatId: chatId)),
                            ),
                            child: child!,
                          ),
                        ),
                      ),
                      // app-ui: Update nudge. The dismissible "update available"
                      // banner above the home, from the core's update-nudge
                      // state.
                      home: UpdateGate(
                        core: widget.core,
                        child: HomeScreen(
                          core: widget.core,
                          chat: _chat,
                          push: widget.push,
                        ),
                      ),
                      routes: appRoutes(widget.core),
                    ),
                  ),
                ),
                ),
              ),
            ),
          ),
        ),
      ),
    ),
  );
  // Scopes (outer→inner): CoreLifecycle > PicturePicker > Voice > Segmenter >
  // Video > Gallery > StickerLibrary > ThemeMode > SendSound > ListenableBuilder >
  // MaterialApp.
}

/// The first screen: what the core's state allows.
class HomeScreen extends StatelessWidget {
  const HomeScreen({
    super.key,
    required this.core,
    required this.chat,
    this.push,
  });

  final CoreService core;

  /// The phone's notifications, for the opt-in pet nudges.
  final PushPlatformApi? push;

  /// The app-level chat model.
  final ChatModel chat;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<CoreState>(
    valueListenable: core.state,
    builder: (context, state, _) => switch (state) {
      CoreState.opening => Scaffold(
        appBar: shellAppBar(core),
        body: const Center(child: CircularProgressIndicator()),
      ),
      CoreState.failed => Scaffold(
        appBar: shellAppBar(core),
        body: Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Text(
              'The app could not open its data: '
              '${core.openError == null ? '' : errorText(core.openError!)}',
              textAlign: TextAlign.center,
              style: asTyped(context),
            ),
          ),
        ),
      ),
      CoreState.unregistered => OnboardingScreen(core: core),
      // Once this device is removed from the group (revoked or evicted), the
      // core emits `Removed` and stops reconnecting; the app swaps the chat for
      // the set-up-again screen rather than leaving a stale offline chat up
      // (app-ui: This device was removed — set up again). The local history is
      // not wiped until the user taps Set up again.
      CoreState.ready => ValueListenableBuilder<bool>(
        valueListenable: core.removed,
        builder: (context, removed, _) => removed
            ? RemovedScreen(core: core)
            : GroupGate(core: core, chat: chat, push: push),
      ),
    },
  );
}
