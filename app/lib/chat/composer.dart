// app-ui: Composer limit. Text whose encoded content is over the core's
// MAX_CONTENT_BYTES is refused before sending (`textFits`); the text stays
// in the composer. Once this device was removed from the group the
// composer is disabled (app-ui: Notices in the chat, "Bob is removed").
//
// app-ui: Mention picker. Typing "@" at the start or after a space lists the
// other members and everyone; picking one inserts "@" + its name and
// records the mention by user id. app-ui: Reply to a message: while
// replying, the quote shows above the box with a cancel button.
//
// app-ui: Compose tray. The attach button picks photos and videos, which stage
// as thumbnails above the box with a "+" to add more; the text box holds the one
// caption (with the same mention picker) and Send hands each staged item to the
// core as a separate message, in order, the caption on the last. A just-picked
// video shows a "processing video…" tile while the native normalize runs and
// Send waits until it is ready. Nothing here reads the media's pixels. The
// sticker cutout keeps its own single-send preview, apart from the tray.
//
// app-ui: Record a voice message. With nothing typed the Send button is a
// microphone: press and hold to record, release to stop and get a preview (play,
// delete, send), slide left while holding to cancel. The recorder writes a WAV
// file and Send hands its bytes to the core, which makes the OGG/Opus; nothing
// here encodes or uploads audio. The temporary file is deleted once the clip is
// sent or thrown away.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/errors.dart';
import '../app/platform.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'attach_grid.dart';
import 'audio_bubble.dart';
import 'mentions.dart';
import 'new_card_screen.dart';
import 'picture_picker.dart';
import 'sticker_batch.dart';
import 'sticker_batch_screen.dart';
import 'sticker_library.dart';
import 'sticker_plugins.dart';
import 'sticker_preview.dart';
import 'sticker_screens.dart';
import 'sticker_text.dart';
import 'video_plugins.dart';
import 'video_sticker_screen.dart';
import 'voice_playback.dart';
import 'voice_plugins.dart';

/// One item staged in the compose tray: an image (its picked bytes) or a
/// normalized video (app-ui: Compose tray). Exactly one of the two is set.
class StagedMedia {
  const StagedMedia.image(Uint8List bytes) : image = bytes, video = null;
  const StagedMedia.video(NormalizedVideo clip) : image = null, video = clip;

  /// The picked image bytes, for an image item.
  final Uint8List? image;

  /// The normalized clip, for a video item.
  final NormalizedVideo? video;

  /// Whether this staged item is a video.
  bool get isVideo => video != null;
}

/// The reply the composer is writing: who and what it answers.
class ReplyDraft {
  const ReplyDraft({
    required this.id,
    required this.name,
    required this.quote,
    this.kind = ReplyKind.text,
    this.durationMs = 0,
    this.thumbhash = const [],
  });

  /// The original's local id.
  final int id;

  /// How to show its sender.
  final String name;

  /// Its text, cut for the bar (empty for a voice original).
  final String quote;

  /// What the original was, so the bar previews a voice or picture original
  /// (message-content: Reply quote describes the original's kind).
  final ReplyKind kind;

  /// For a voice original, its length in milliseconds (0 otherwise).
  final int durationMs;

  /// For a picture original, its ThumbHash bytes (empty otherwise), decoded to
  /// a blurred thumbnail in the reply bar.
  final List<int> thumbhash;
}

/// What the composer says about text that does not fit.
const tooLongText = 'Too long to send. Make it shorter.';

/// The longest voice message the app records: the core's two-minute limit
/// (`MAX_AUDIO_DURATION_MS`) less a second for what the recorder keeps
/// beyond the timer.
const voiceLimit = Duration(seconds: 119);

/// audio-messages: Voice recording haptics. A felt signal, fired and forgotten:
/// it never gates, delays or alters the capture, and a device without a haptic
/// engine (or a failing channel) is simply silent.
void _haptic(Future<void> Function() feel) {
  unawaited(feel().catchError((Object _) {}));
}

/// A recording shorter than this is a stray tap, not a message.
const voiceMinimum = Duration(seconds: 1);

/// How far left the finger slides to cancel a recording.
const voiceCancelDistance = 80.0;

/// What the composer says after a tap on the microphone.
const voiceHoldHint = 'Hold the microphone to record a voice message.';

/// What the composer says when the app may not use the microphone.
const microphoneDeniedText =
    'Allow the microphone in Settings to record a voice message.';

/// What the composer says when segmentation finds no subject (app-ui: Create a
/// sticker, "No subject").
const noSubjectText = 'No subject found. Try a photo with a clear subject.';

/// What the composer says when the OS has no subject segmentation (app-ui:
/// Create a sticker, "Not supported").
const stickerUnsupportedText = "This phone can't make stickers.";

/// The message box and Send button.
class Composer extends StatefulWidget {
  const Composer({
    super.key,
    required this.core,
    required this.send,
    this.chatId = 0,
    this.choices,
    this.reply,
    this.onCancelReply,
    this.pickImage,
    this.captureImage,
    this.pickImages,
    this.sendImage,
    this.sendAudio,
    this.segmenter,
    this.sendSticker,
    this.stickerClips,
    this.sendVideoSticker,
    this.pickVideos,
    this.sendVideo,
    this.onNewCard,
    this.offerCard,
    this.onStartGame,
    this.gameDisabledReason,
    this.onOtherSound,
    this.playSend,
    this.sendKey,
    this.enterSends,
  });

  final CoreService core;

  /// The conversation this composer sends into (0 = the lobby), so a saved
  /// sticker goes to the current chat through the sticker library.
  final int chatId;

  /// Sends the text with its mentions (stores it in the core).
  final Future<void> Function(String text, List<MentionSpan> mentions) send;

  /// Lets the user choose a picture from the gallery; its file bytes, or null
  /// for none. No attach button when unset.
  final Future<Uint8List?> Function()? pickImage;

  /// Captures a photo with the in-app camera; its file bytes, or null for none.
  /// When unset (or equal to [pickImage]'s source), the Photo attachment goes
  /// straight to the gallery with no capture/pick chooser.
  final Future<Uint8List?> Function()? captureImage;

  /// Picks one or more pictures from the gallery; their bytes in order. One
  /// picked picture goes to the preview-and-caption flow; several are sent at
  /// once, each as its own message (app-ui: Send an image — multiple from the
  /// gallery). When unset, the gallery picks a single picture via [pickImage].
  final Future<List<Uint8List>> Function()? pickImages;

  /// Sends the picked picture with its caption and the caption's mentions.
  final Future<void> Function(
    Uint8List picture,
    String? caption,
    List<MentionSpan> mentions,
  )?
  sendImage;

  /// Sends a recorded voice message: the WAV file's bytes, which the core
  /// encodes. No microphone button when unset.
  final Future<void> Function(Uint8List wav, {int? replyTo})? sendAudio;

  /// The platform's on-device subject segmentation (app-ui: Create a sticker).
  /// No "New" in the sticker tray when unset.
  final Segmenter? segmenter;

  /// Sends a subject cutout as a sticker; the core encodes and uploads it.
  final Future<void> Function(Cutout cutout)? sendSticker;

  /// Where a video sticker's clip comes from (app-ui: Make a video sticker). No
  /// "From a video" in the sticker tray when unset.
  final StickerClips? stickerClips;

  /// Sends a video sticker; the core encodes and uploads it.
  final Future<void> Function(ClipFrames frames)? sendVideoSticker;

  /// Picks one or more videos for the tray: the chat screen shows the
  /// Record / gallery sub-sheet, runs the native normalize (the slow step the
  /// tray shows a "processing video…" state for), and returns the normalized
  /// clips in order, or empty if the user backed out. Owned by the chat screen so
  /// the composer stays free of the camera, picker and native plugin. No "Video"
  /// entry in the attachment sheet when unset (app-ui: Send a video).
  final Future<List<NormalizedVideo>> Function()? pickVideos;

  /// Sends one staged video with an optional caption and the caption's mentions
  /// (stores it in the core). The composer calls it once per staged video on
  /// Send, with the caption only on the last staged item (app-ui: Compose tray).
  final Future<void> Function(
    NormalizedVideo clip,
    String? caption,
    List<MentionSpan> mentions,
  )?
  sendVideo;

  /// Opens the New card screen (polaroid-cards: Post a card in a channel). No
  /// "Card" entry in the attachment sheet when unset.
  final VoidCallback? onNewCard;

  /// Offers a text with one link as a card (app-ui: A link is sent as a card)
  /// and says how the user left it. Texts are sent as they are when unset.
  final Future<NewCardResult?> Function(CardStart card)? offerCard;

  /// Opens the new-game flow (la-pipopipette: a "new game" entry point). The
  /// chat screen owns the dialog and the core call, so the composer stays free
  /// of game UI. No "Game" entry in the attachment sheet when unset.
  final VoidCallback? onStartGame;

  /// no-games: why "Game" is offered but disabled (a DM peer who plays none);
  /// the entry shows this instead of starting a game.
  final String? gameDisabledReason;

  /// A recording began or a clip is about to be cut: the chat stops what is playing.
  final VoidCallback? onOtherSound;

  /// arcade-sounds: plays the outgoing send sound (already gated on the toggle
  /// and the Arcade theme). Fired once per successful send; unset = silent.
  final VoidCallback? playSend;

  /// Finds the send button's place (app-ui: Arcade power ball).
  final GlobalKey? sendKey;

  /// Whether Enter sends and Shift+Enter starts a new line (desktop-macos-shell:
  /// Enter sends on desktop). Unset: on macOS only; on a phone the keyboard's
  /// return key starts a new line.
  final bool? enterSends;

  /// What the mention picker offers; no picker when unset.
  final List<MentionChoice> Function()? choices;

  /// The reply being written, if any.
  final ReplyDraft? reply;

  /// Drops [reply].
  final VoidCallback? onCancelReply;

  @override
  State<Composer> createState() => _ComposerState();
}

class _ComposerState extends State<Composer> {
  final _text = TextEditingController();
  late final _focus = FocusNode(onKeyEvent: _key);

  /// Enter (not Shift+Enter, not while an input method is composing, not while
  /// the mention list is open) sends, where [Composer.enterSends] holds.
  KeyEventResult _key(FocusNode node, KeyEvent event) {
    if (!(widget.enterSends ?? isDesktop)) return KeyEventResult.ignored;
    final enter =
        event.logicalKey == LogicalKeyboardKey.enter ||
        event.logicalKey == LogicalKeyboardKey.numpadEnter;
    if (!enter || event is KeyUpEvent) return KeyEventResult.ignored;
    if (HardwareKeyboard.instance.isShiftPressed ||
        _text.value.composing.isValid ||
        _query != null) {
      return KeyEventResult.ignored;
    }
    if (!_sending && !_addingVideos && !widget.core.removed.value) _send();
    return KeyEventResult.handled;
  }

  final _mentions = ComposerMentions();
  String? _error;
  bool _sending = false;
  ({int at, String sigil, String query})? _query;

  /// The media staged in the compose tray, in order (app-ui: Compose tray). The
  /// text box holds the one caption for the batch; on Send the items go as
  /// separate messages, the caption on the last.
  final List<StagedMedia> _tray = [];

  /// Whether a video add is in flight (its native normalize running): the tray
  /// shows a "processing video…" tile and Send is disabled until it is ready
  /// (app-ui: Video send progress).
  bool _addingVideos = false;

  /// The subject cutout waiting in the sticker preview, if any.
  Cutout? _sticker;

  /// What is written on [_sticker].
  StickerWords? _stickerWords;

  /// Whether photos for stickers are being picked or cut out, so the composer
  /// shows progress and a second tap is ignored.
  bool _segmenting = false;

  /// Whether a save-cutout-to-library call is in flight, so a second tap on
  /// "Add to my stickers" is ignored (app-ui: Save a sticker).
  bool _savingSticker = false;

  /// A pick is in flight: the composer shows a placeholder at once so choosing
  /// a picture feels immediate even while the platform prepares its bytes.
  bool _attaching = false;

  // Voice recording (app-ui: Record a voice message).
  VoiceRecorder? _recorder;
  bool _held = false;
  bool _starting = false;
  bool _recording = false;
  double _slide = 0;
  Duration _elapsed = Duration.zero;
  Timer? _ticker;
  Offset _downAt = Offset.zero;

  /// The finished recording waiting in the preview, and its player.
  VoiceClip? _clip;
  VoicePlayback? _preview;

  bool get _willCancel => _slide >= voiceCancelDistance;

  void _changed(String text) {
    _mentions.edited(text);
    final cursor = _text.selection.baseOffset;
    final query = widget.choices == null
        ? null
        : mentionQuery(text, cursor < 0 ? text.length : cursor);
    setState(() {
      _query = query;
      _error = null;
    });
  }

  void _pick(MentionChoice choice) {
    final query = _query;
    if (query == null) return;
    final cursor = _text.selection.baseOffset < 0
        ? _text.text.length
        : _text.selection.baseOffset;
    final result = _mentions.insert(_text.text, query.at, cursor, choice);
    _text.value = TextEditingValue(
      text: result.text,
      selection: TextSelection.collapsed(offset: result.cursor),
    );
    setState(() => _query = null);
  }

  Widget _picker(BuildContext context) {
    final query = _query;
    final all = widget.choices;
    if (query == null || all == null) return const SizedBox.shrink();
    final choices = filterChoices(all(), query.sigil, query.query);
    if (choices.isEmpty) return const SizedBox.shrink();
    return ConstrainedBox(
      key: const Key('mention-picker'),
      constraints: const BoxConstraints(maxHeight: 220),
      child: Material(
        color: Theme.of(context).colorScheme.surfaceContainer,
        child: ListView(
          shrinkWrap: true,
          padding: EdgeInsets.zero,
          children: [
            for (final c in choices)
              ListTile(
                dense: true,
                leading: Icon(switch (c.target) {
                  MentionTarget_User() => Icons.alternate_email,
                  MentionTarget_Everyone() => Icons.groups,
                  MentionTarget_Channel() => Icons.tag,
                }),
                title: Text(c.label, style: asTyped(context)),
                subtitle: switch (c.detail) {
                  final String detail => Text(detail, style: asTyped(context)),
                  null => null,
                },
                onTap: () => _pick(c),
              ),
          ],
        ),
      ),
    );
  }

  Widget _replyBar(BuildContext context, ReplyDraft reply) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Container(
      key: const Key('reply-bar'),
      margin: const EdgeInsets.fromLTRB(12, 4, 8, 0),
      padding: const EdgeInsets.only(left: 8),
      decoration: !context.look.boxes.drawsLines
          ? BoxDecoration(
              color: context.arcade.bar,
              borderRadius: BorderRadius.circular(context.arcade.radius!),
            )
          : ShapeDecoration(
              shape: SketchEdgeBorder(
                color: scheme.primary,
                width: 3,
                left: true,
                rough: context.arcade.rough,
              ),
            ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  'Replying to ${reply.name}',
                  style: asTyped(
                    context,
                    text.labelSmall?.copyWith(color: scheme.primary),
                  ),
                ),
                _replyPreview(context, reply),
              ],
            ),
          ),
          IconButton(
            tooltip: 'Cancel reply',
            onPressed: widget.onCancelReply,
            icon: const Icon(Icons.close),
          ),
        ],
      ),
    );
  }

  /// The one-line preview of what a reply answers: a mic glyph and the duration
  /// for a voice original, the quoted text otherwise (message-content: Reply
  /// quote describes the original's kind).
  Widget _replyPreview(BuildContext context, ReplyDraft reply) {
    final style = Theme.of(context).textTheme.bodySmall;
    switch (reply.kind) {
      case ReplyKind.audio:
        final length = clipLengthText(Duration(milliseconds: reply.durationMs));
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.mic, size: 16),
            const SizedBox(width: 4),
            Text('Voice message · $length', style: style),
          ],
        );
      case ReplyKind.video:
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.videocam, size: 16),
            const SizedBox(width: 4),
            Text('Video', style: style),
          ],
        );
      case ReplyKind.image:
        final blur = reply.thumbhash.isEmpty
            ? null
            : widget.core.thumbhashPreview(Uint8List.fromList(reply.thumbhash));
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (blur != null)
              ClipRRect(
                borderRadius: BorderRadius.zero,
                child: Image.memory(
                  blur,
                  width: 20,
                  height: 20,
                  fit: BoxFit.cover,
                ),
              )
            else
              const Icon(Icons.photo, size: 16),
            const SizedBox(width: 4),
            Flexible(
              child: Text(
                reply.quote.isEmpty ? 'Picture' : reply.quote,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: reply.quote.isEmpty ? style : asTyped(context, style),
              ),
            ),
          ],
        );
      case ReplyKind.text:
        return Text(
          reply.quote,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: asTyped(context, style),
        );
    }
  }

  @override
  void didUpdateWidget(Composer old) {
    super.didUpdateWidget(old);
    // Swipe-to-reply (and the reply bar appearing) should raise the keyboard
    // and keep it up: when a reply begins, re-assert focus on the text box so
    // the user can answer the quote straight away instead of the keyboard
    // dropping as the bar slides in above it.
    if (widget.reply != null && old.reply == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && !widget.core.removed.value) _focus.requestFocus();
      });
    }
  }

  @override
  void dispose() {
    _ticker?.cancel();
    _text.dispose();
    _focus.dispose();
    _preview?.dispose();
    final recorder = _recorder;
    if (recorder != null) {
      // Leaving mid-recording throws it away; a preview left behind goes too.
      unawaited(
        (_recording || _starting ? recorder.cancel() : Future<void>.value())
            .then((_) => recorder.dispose()),
      );
    }
    final clip = _clip;
    if (clip != null) unawaited(clip.delete());
    super.dispose();
  }

  // --- Voice ---

  void _micDown(PointerDownEvent event) {
    if (_recording || _starting || _sending) return;
    _held = true;
    _downAt = event.position;
    unawaited(_startRecording());
  }

  void _micMove(PointerMoveEvent event) {
    if (!_recording) return;
    final slide = (_downAt.dx - event.position.dx).clamp(0.0, 400.0);
    if (slide != _slide) setState(() => _slide = slide);
  }

  void _micUp(PointerUpEvent event) => _released(cancel: false);

  void _micCancel(PointerCancelEvent event) => _released(cancel: true);

  void _released({required bool cancel}) {
    _held = false;
    if (_recording) unawaited(_finishRecording(cancel: cancel || _willCancel));
  }

  Future<void> _startRecording() async {
    _starting = true;
    setState(() => _error = null);
    final recorder = _recorder ??= VoiceScope.of(context).newRecorder();
    try {
      if (!await recorder.hasPermission()) {
        if (mounted) setState(() => _error = microphoneDeniedText);
        return;
      }
      // The firmer start buzz goes out just before capture opens (iOS mutes
      // haptics while the microphone is live) and is not waited for.
      _haptic(HapticFeedback.mediumImpact);
      await recorder.start();
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
      return;
    } finally {
      _starting = false;
    }
    if (!mounted) return;
    widget.onOtherSound?.call();
    setState(() {
      _recording = true;
      _slide = 0;
      _elapsed = Duration.zero;
    });
    const tick = Duration(milliseconds: 100);
    _ticker = Timer.periodic(tick, (_) {
      if (!_recording) return;
      setState(() => _elapsed += tick);
      if (_elapsed >= voiceLimit && _held) {
        // The longest message: it stops by itself and goes to the preview.
        _held = false;
        unawaited(_finishRecording(cancel: false));
      }
    });
    // Released while the recorder was starting (the permission prompt, say).
    if (!_held) unawaited(_finishRecording(cancel: _willCancel));
  }

  Future<void> _finishRecording({required bool cancel}) async {
    if (!_recording) return;
    _ticker?.cancel();
    final recorder = _recorder;
    if (recorder == null) return;
    setState(() {
      _recording = false;
      _slide = 0;
    });
    try {
      if (cancel) {
        await recorder.cancel();
        return;
      }
      final clip = await recorder.stop();
      if (clip == null || clip.length < voiceMinimum) {
        if (clip != null) await clip.delete();
        if (mounted) setState(() => _error = voiceHoldHint);
        return;
      }
      if (!mounted) {
        await clip.delete();
        return;
      }
      _preview?.dispose();
      setState(() {
        _clip = clip;
        _preview = VoicePlayback(VoiceScope.of(context).newPlayer);
      });
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      // A lighter tick on every way a recording ends: a release, a slide to
      // cancel, and the auto-stop at [voiceLimit]. After the recorder has
      // stopped, so it is felt and never delays the stop.
      _haptic(HapticFeedback.lightImpact);
    }
  }

  /// Throws the previewed recording away.
  Future<void> _deleteClip() async {
    final clip = _clip;
    if (clip == null) return;
    final preview = _preview;
    setState(() {
      _clip = null;
      _preview = null;
    });
    preview?.dispose();
    await clip.delete();
  }

  /// Hands the previewed recording to the core.
  Future<void> _sendClip() async {
    final clip = _clip;
    final sendAudio = widget.sendAudio;
    if (clip == null || sendAudio == null || _sending) return;
    setState(() {
      _error = null;
      _sending = true;
    });
    try {
      // Carry the pending reply, if any, so the voice message answers it
      // (message-content: Voice replies). The parent clears the reply bar.
      await sendAudio(await clip.read(), replyTo: widget.reply?.id);
      await _deleteClip();
    } catch (error) {
      // The preview stays, so the clip can be sent again or deleted.
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  /// The attachment sheet (app-shell: Conversation screen). Picked photos and
  /// videos land in the compose tray (app-ui: Compose tray); the sticker cutout
  /// keeps its own single-send flow.
  Future<void> _openAttachments() async {
    if (_sending || _attaching || _addingVideos || _segmenting) return;
    final hasLibrary = StickerLibraryScope.maybeOf(context) != null;
    final choice = await showModalBottomSheet<String>(
      context: context,
      isScrollControlled: true,
      builder: (_) => AttachGrid(
        key: const Key('attachment-sheet'),
        tiles: [
          if (widget.pickImage != null)
            const AttachTile(
              key: Key('attach-photo'),
              choice: 'photo',
              icon: Icons.image_outlined,
              label: 'Photo',
            ),
          if (widget.pickVideos != null)
            const AttachTile(
              key: Key('attach-video'),
              choice: 'video',
              icon: Icons.videocam_outlined,
              label: 'Video',
            ),
          if (hasLibrary)
            const AttachTile(
              key: Key('attach-saved-sticker'),
              choice: 'stickers',
              icon: Icons.auto_awesome_outlined,
              label: 'Stickers',
            ),
          if (widget.onNewCard != null)
            const AttachTile(
              key: Key('attach-card'),
              choice: 'card',
              icon: Icons.filter_frames_outlined,
              label: 'Card',
            ),
          if (widget.onStartGame != null)
            AttachTile(
              key: const Key('attach-game'),
              choice: 'game',
              icon: Icons.grid_4x4_outlined,
              label: 'Game',
              disabledReason: widget.gameDisabledReason,
            ),
        ],
      ),
    );
    if (choice == 'photo') await _attachPhoto();
    if (choice == 'video') await _addVideos();
    if (choice == 'stickers') await _openStickers();
    if (choice == 'card') widget.onNewCard?.call();
    if (choice == 'game') widget.onStartGame?.call();
  }

  /// Opens the sticker tray (app-ui: Send a saved sticker): sends the sticker
  /// the user taps, or makes new ones on "New", which is offered only where the
  /// device can cut a subject out (app-ui: Create a sticker). The tray shows
  /// [note], what was just saved.
  Future<void> _openStickers({String? note}) async {
    final segmenter = widget.segmenter;
    final canMake = segmenter != null && await segmenter.available();
    if (!mounted) return;
    final choice = await showStickerTray(
      context,
      canMake: canMake,
      canMakeVideo:
          widget.stickerClips != null && widget.sendVideoSticker != null,
      note: note,
    );
    switch (choice) {
      case SendSticker(:final id):
        await _sendSavedSticker(id);
      case MakeStickers():
        await _makeStickers();
      case MakeVideoSticker():
        await _makeVideoSticker();
      case null:
    }
  }

  /// Sends saved sticker [id] into this conversation through the library (the
  /// core's `send_saved_sticker`), as an ordinary image with no re-encode
  /// (app-ui: Send a saved sticker).
  Future<void> _sendSavedSticker(int id) async {
    if (_sending || !mounted) return;
    final library = StickerLibraryScope.maybeOf(context);
    if (library == null) return;
    setState(() {
      _error = null;
      _sending = true;
    });
    try {
      await library.send(id, chatId: widget.chatId);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  /// The Photo attachment: when the in-app camera is available, offers the same
  /// Take photo / Choose from gallery chooser the video flow uses (app-ui: Send
  /// an image — capture or pick), then attaches from the chosen source. With no
  /// camera it goes straight to the gallery, as before.
  Future<void> _attachPhoto() async {
    if (widget.captureImage == null) {
      await _attachGallery();
      return;
    }
    final source = await showModalBottomSheet<String>(
      context: context,
      builder: (sheet) => SafeArea(
        child: Column(
          key: const Key('photo-source-sheet'),
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              key: const Key('photo-camera'),
              leading: const Icon(Icons.photo_camera_outlined),
              title: const Text('Take photo'),
              onTap: () => Navigator.of(sheet).pop('camera'),
            ),
            ListTile(
              key: const Key('photo-gallery'),
              leading: const Icon(Icons.photo_library_outlined),
              title: const Text('Choose from gallery'),
              onTap: () => Navigator.of(sheet).pop('gallery'),
            ),
          ],
        ),
      ),
    );
    if (source == null) return;
    if (source == 'camera') {
      await _attach(widget.captureImage);
    } else {
      await _attachGallery();
    }
  }

  /// Picks one or more pictures from the gallery into the compose tray (app-ui:
  /// Compose tray). Falls back to a single [Composer.pickImage] when no
  /// multi-picker is wired.
  Future<void> _attachGallery() async {
    final pickMany = widget.pickImages;
    if (pickMany == null) {
      await _attach(widget.pickImage);
      return;
    }
    if (_sending || _attaching) return;
    setState(() {
      _attaching = true;
      _error = null;
    });
    try {
      final picked = await pickMany();
      if (!mounted || picked.isEmpty) return;
      setState(() => _tray.addAll(picked.map(StagedMedia.image)));
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _attaching = false);
    }
  }

  /// "New" in the sticker tray. One picked photo is cut out and waits in the
  /// preview (app-ui: Create a sticker); several go to the review screen
  /// (app-ui: Make several stickers at once), and the tray opens again on what
  /// was saved there.
  Future<void> _makeStickers() async {
    final segmenter = widget.segmenter;
    if (segmenter == null || !mounted || _sending || _segmenting) return;
    final picker = PicturePickerScope.of(context);
    setState(() {
      _error = null;
      _segmenting = true;
    });
    String? saved;
    PickedPhotos? picked;
    try {
      picked = await picker.pickPhotos(limit: maxStickerPhotos);
      final photos = picked.readers;
      if (photos.isEmpty || !mounted) return;
      if (photos.length == 1) {
        final cutout = await segmenter.cutout(await photos.single());
        if (mounted) setState(() => _setSticker(cutout));
      } else {
        saved = await reviewStickers(context, photos, segmenter);
      }
    } on SegmentException catch (error) {
      if (mounted) {
        setState(
          () => _error = error.reason == SegmentError.unsupported
              ? stickerUnsupportedText
              : noSubjectText,
        );
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      await picked?.discard();
      if (mounted) setState(() => _segmenting = false);
    }
    if (saved != null && mounted) await _openStickers(note: saved);
  }

  /// "From a video" in the sticker tray (app-ui: Make a video sticker).
  Future<void> _makeVideoSticker() async {
    final clips = widget.stickerClips;
    final send = widget.sendVideoSticker;
    if (clips == null || send == null || !mounted || _sending) return;
    setState(() => _error = null);
    try {
      widget.onOtherSound?.call();
      await makeVideoSticker(context, clips, send);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  void _setSticker(Cutout? sticker) {
    _sticker = sticker;
    _stickerWords = null;
  }

  Future<Cutout> _written(Cutout sticker) async =>
      sticker.withText(await _stickerWords?.layer(stickerEdge));

  Future<void> _writeOnSticker(Cutout sticker) async {
    final words = await editStickerText(
      context,
      preview: LayoutBuilder(
        builder: (context, box) =>
            StickerPreview(cutout: sticker, size: box.maxWidth),
      ),
      words: _stickerWords,
    );
    if (words != null && mounted) {
      setState(() => _stickerWords = words.isEmpty ? null : words);
    }
  }

  /// Hands the previewed cutout to the core, which encodes and sends it.
  Future<void> _sendSticker() async {
    final sticker = _sticker;
    final sendSticker = widget.sendSticker;
    if (sticker == null || sendSticker == null || _sending) return;
    setState(() {
      _error = null;
      _sending = true;
    });
    try {
      await sendSticker(await _written(sticker));
      if (mounted) setState(() => _setSticker(null));
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  /// Saves the previewed cutout to the sticker library through the core, so it
  /// can be reused later; the cutout stays in the preview to send too (app-ui:
  /// Save a sticker). A full library is reported and nothing is saved.
  Future<void> _saveCutout() async {
    final sticker = _sticker;
    final library = StickerLibraryScope.maybeOf(context);
    if (sticker == null || library == null || _sending || _savingSticker) {
      return;
    }
    final messenger = ScaffoldMessenger.of(context);
    setState(() {
      _error = null;
      _savingSticker = true;
    });
    try {
      await library.saveCutout(await _written(sticker));
      messenger.showSnackBar(const SnackBar(content: Text(savedStickerText)));
    } on StickerSaveException catch (e) {
      if (mounted) {
        setState(
          () => _error = e.reason == StickerSaveError.full
              ? fullLibraryText
              : badStickerText,
        );
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _savingSticker = false);
    }
  }

  Widget _stickerBar(BuildContext context, Cutout sticker) {
    final scheme = Theme.of(context).colorScheme;
    final hasLibrary = StickerLibraryScope.maybeOf(context) != null;
    return Container(
      key: const Key('sticker-preview-bar'),
      margin: const EdgeInsets.fromLTRB(12, 4, 8, 8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(error, style: asTyped(context, TextStyle(color: scheme.error))),
            ),
          Row(
            children: [
              StickerWordsOver(
                words: _stickerWords,
                child: StickerPreview(cutout: sticker, size: 72),
              ),
              const SizedBox(width: 12),
              const Expanded(child: Text('Sticker to send')),
              IconButton(
                key: const Key('write-on-sticker'),
                tooltip: stickerTextLabel(_stickerWords),
                onPressed: (_sending || _savingSticker)
                    ? null
                    : () => _writeOnSticker(sticker),
                icon: const Icon(Icons.title),
              ),
              if (hasLibrary)
                IconButton(
                  key: const Key('save-cutout-sticker'),
                  tooltip: 'Add to my stickers',
                  onPressed: (_sending || _savingSticker) ? null : _saveCutout,
                  icon: const Icon(Icons.bookmark_add_outlined),
                ),
              IconButton(
                key: const Key('remove-sticker'),
                tooltip: 'Remove the sticker',
                onPressed: _sending
                    ? null
                    : () => setState(() => _setSticker(null)),
                icon: const Icon(Icons.close),
              ),
              IconButton.filled(
                key: const Key('send-sticker'),
                tooltip: 'Send sticker',
                onPressed: _sending ? null : _sendSticker,
                icon: const Icon(Icons.send),
              ),
            ],
          ),
        ],
      ),
    );
  }

  /// Picks one or more videos into the tray through [Composer.pickVideos] (the
  /// chat screen shows the Record / gallery sub-sheet and runs the native
  /// normalize). While that runs the tray shows a "processing video…" tile and
  /// Send is disabled (app-ui: Video send progress).
  Future<void> _addVideos() async {
    final pick = widget.pickVideos;
    if (pick == null || _sending || _addingVideos) return;
    setState(() {
      _addingVideos = true;
      _error = null;
    });
    try {
      final clips = await pick();
      if (!mounted || clips.isEmpty) return;
      setState(() => _tray.addAll(clips.map(StagedMedia.video)));
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _addingVideos = false);
    }
  }

  Future<void> _attach(Future<Uint8List?> Function()? source) async {
    final pick = source;
    if (pick == null || _sending || _attaching) return;
    // Show the placeholder before awaiting the pick, so the tray fills the
    // instant the user chooses rather than after the bytes are ready.
    setState(() {
      _attaching = true;
      _error = null;
    });
    try {
      final picked = await pick();
      if (picked != null && mounted) {
        setState(() => _tray.add(StagedMedia.image(picked)));
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _attaching = false);
    }
  }

  /// The compose tray: the staged images and videos as thumbnails, a tile while
  /// a pick or normalize is in flight, and a **+** to add more (app-ui: Compose
  /// tray). Removing the last item dismisses the tray.
  Widget _trayBar(BuildContext context) {
    return Container(
      key: const Key('compose-tray'),
      margin: const EdgeInsets.fromLTRB(12, 4, 8, 4),
      height: 68,
      child: ListView(
        scrollDirection: Axis.horizontal,
        children: [
          for (var i = 0; i < _tray.length; i++) _trayThumb(context, i),
          if (_attaching || _addingVideos) _trayProcessing(context),
          _trayAddButton(context),
        ],
      ),
    );
  }

  /// One staged item's thumbnail with a remove button: the picture for an image,
  /// a play glyph for a video (its first frame is not decoded here).
  Widget _trayThumb(BuildContext context, int index) {
    final scheme = Theme.of(context).colorScheme;
    final item = _tray[index];
    final Widget thumb = item.isVideo
        ? Container(
            width: 56,
            height: 56,
            color: scheme.surfaceContainerHighest,
            child: const Center(child: Icon(Icons.play_circle_outline)),
          )
        : Image.memory(
            item.image!,
            width: 56,
            height: 56,
            fit: BoxFit.cover,
            cacheWidth: 112,
            errorBuilder: (_, _, _) => Container(
              width: 56,
              height: 56,
              color: scheme.surfaceContainerHighest,
              child: const Icon(Icons.image),
            ),
          );
    return Padding(
      key: ValueKey('staged-$index'),
      padding: const EdgeInsets.only(right: 8),
      child: SizedBox(
        width: 56,
        height: 56,
        child: Stack(
          children: [
            ClipRRect(borderRadius: BorderRadius.zero, child: thumb),
            Positioned(
              top: 0,
              right: 0,
              child: GestureDetector(
                key: ValueKey('remove-staged-$index'),
                onTap: _sending ? null : () => _removeStaged(index),
                child: Tooltip(
                  message: 'Remove',
                  child: CircleAvatar(
                    radius: 11,
                    backgroundColor: scheme.surface,
                    child: Icon(Icons.close, size: 14, color: scheme.onSurface),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// The tile shown while a pick or a video normalize is in flight: a spinner
  /// and, for a video, "Processing video…" (app-ui: Video send progress).
  Widget _trayProcessing(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      key: const Key('tray-processing'),
      padding: const EdgeInsets.only(right: 8),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 56,
            height: 56,
            color: scheme.surfaceContainerHighest,
            child: const Center(
              child: SizedBox(
                width: 22,
                height: 22,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
            ),
          ),
          const SizedBox(width: 8),
          Text(_addingVideos ? 'Processing video…' : 'Adding picture…'),
          const SizedBox(width: 8),
        ],
      ),
    );
  }

  /// The **+** tile that reopens the attachment sheet to add more.
  Widget _trayAddButton(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final enabled = !_sending && !_attaching && !_addingVideos;
    return GestureDetector(
      key: const Key('tray-add'),
      onTap: enabled ? _openAttachments : null,
      child: Tooltip(
        message: 'Add more',
        child: Container(
          width: 56,
          height: 56,
          decoration: context.arcade.fills != null
              ? BoxDecoration(
                  color: context.arcade.glass,
                  borderRadius: BorderRadius.circular(context.arcade.radius!),
                )
              : context.look.boxes == BoxLook.round
              ? BoxDecoration(border: Border.all(color: scheme.outline))
              : sketchBox(
                  border: scheme.outline,
                  width: context.arcade.lineWidth,
                  rough: context.arcade.rough,
                  seed: 49,
                ),
          child: const Center(child: Icon(Icons.add)),
        ),
      ),
    );
  }

  /// Removes the staged item at [index]; the last removal dismisses the tray.
  void _removeStaged(int index) {
    setState(() {
      if (index >= 0 && index < _tray.length) _tray.removeAt(index);
    });
  }

  /// arcade-sounds: felt + heard feedback the instant a message goes. Like the
  /// voice haptics, fire-and-forget: never gates, delays or alters the send.
  void _sentFeedback() {
    widget.playSend?.call();
    _haptic(HapticFeedback.selectionClick);
  }

  Future<void> _send() async {
    final text = _text.text;
    final hasText = text.trim().isNotEmpty;
    if ((_tray.isEmpty && !hasText) || _sending || _addingVideos) return;
    // The caption (and a plain text message) is limited like any text.
    if (hasText && !widget.core.textFits(text)) {
      setState(() => _error = tooLongText);
      return;
    }
    setState(() {
      _error = null;
      _sending = true;
    });
    try {
      if (_tray.isNotEmpty) {
        await _sendTray(hasText ? text : null);
      } else {
        final offered = await _offerCard(text);
        if (offered == null) return;
        if (offered == NewCardResult.plainText) {
          await widget.send(text, _mentions.spans);
        }
        _sentFeedback();
        _text.clear();
        _mentions.clear();
        if (mounted) setState(() => _query = null);
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  /// How [text] goes out: as the card the user posted, as plain text, or, when
  /// they went back, not at all (null). A reply and a mention stay text, as a
  /// card carries neither.
  Future<NewCardResult?> _offerCard(String text) async {
    final offer = widget.offerCard;
    final card =
        offer == null || widget.reply != null || _mentions.spans.isNotEmpty
        ? null
        : cardStart(text);
    return card == null ? NewCardResult.plainText : offer!(card);
  }

  /// Sends the staged items as separate messages in order, the one [caption]
  /// (and its mentions) on the last item only (app-ui: Compose tray). The
  /// successfully-sent items are dropped from the tray; a failure leaves the
  /// rest staged to retry.
  Future<void> _sendTray(String? caption) async {
    final sendImage = widget.sendImage;
    final sendVideo = widget.sendVideo;
    final items = List<StagedMedia>.of(_tray);
    final mentions = caption == null ? const <MentionSpan>[] : _mentions.spans;
    var sent = 0;
    try {
      for (var i = 0; i < items.length; i++) {
        final isLast = i == items.length - 1;
        final itemCaption = isLast ? caption : null;
        final itemMentions = isLast ? mentions : const <MentionSpan>[];
        final item = items[i];
        if (item.isVideo) {
          if (sendVideo == null) break;
          await sendVideo(item.video!, itemCaption, itemMentions);
        } else {
          if (sendImage == null) break;
          await sendImage(item.image!, itemCaption, itemMentions);
        }
        sent++;
      }
      if (sent > 0) _sentFeedback();
      _text.clear();
      _mentions.clear();
      if (mounted) {
        setState(() {
          _tray.clear();
          _query = null;
        });
      }
    } catch (error) {
      // Drop the ones that went; keep the rest (the caption still rides the
      // last) so Send retries only the unsent.
      if (mounted) {
        setState(() {
          _tray.removeRange(0, sent.clamp(0, _tray.length));
          _error = errorText(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<bool>(
    valueListenable: widget.core.removed,
    builder: (context, removed, _) => _box(context, removed),
  );

  Widget _box(BuildContext context, bool removed) => SafeArea(
    top: false,
    child: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        _picker(context),
        if (widget.reply case final ReplyDraft reply when !removed)
          _replyBar(context, reply),
        if ((_tray.isNotEmpty || _attaching || _addingVideos) && !removed)
          _trayBar(context),
        if (_segmenting && !removed)
          const Padding(
            key: Key('making-stickers'),
            padding: EdgeInsets.fromLTRB(12, 4, 12, 4),
            child: Row(
              children: [
                SizedBox(
                  width: 18,
                  height: 18,
                  child: CircularProgressIndicator(strokeWidth: 2),
                ),
                SizedBox(width: 10),
                Expanded(child: Text('Getting your photos ready…')),
              ],
            ),
          ),
        if (_sticker case final Cutout sticker when !removed)
          _stickerBar(context, sticker),
        if (_sticker == null) _field(context, removed),
      ],
    ),
  );

  /// Whether the last button is the microphone: nothing typed or staged. A
  /// reply may be pending — a voice message can answer one (message-content:
  /// Voice replies), so the mic stays while the text field is empty.
  bool get _micShown =>
      widget.sendAudio != null &&
      _text.text.isEmpty &&
      _tray.isEmpty &&
      !_attaching &&
      !_addingVideos;

  Widget _field(BuildContext context, bool removed) {
    if (_clip != null && !removed) return _previewRow(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 4, 8, 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          if (_recording)
            Expanded(child: _recordingInfo(context))
          else ...[
            // The attach button stays while a reply is being written, so the
            // affordance never vanishes on swipe-to-reply. Picked media stage in
            // the tray; they do not become the reply itself.
            if (widget.pickImage != null ||
                widget.pickVideos != null ||
                widget.onStartGame != null)
              IconButton(
                key: const Key('attach-image'),
                tooltip: 'Attach',
                onPressed:
                    _sending ||
                        _attaching ||
                        _addingVideos ||
                        _segmenting ||
                        removed
                    ? null
                    : _openAttachments,
                icon: const Icon(Icons.attach_file),
              ),
            Expanded(
              child: TextField(
                key: const Key('composer'),
                controller: _text,
                focusNode: _focus,
                enabled: !removed,
                minLines: 1,
                maxLines: 6,
                textCapitalization: TextCapitalization.sentences,
                decoration: InputDecoration(
                  hintText: removed
                      ? 'Removed from the group'
                      : _tray.isNotEmpty
                      ? 'Add a caption'
                      : 'Message',
                  border: const OutlineInputBorder(),
                  fillColor: context.look.boxes == BoxLook.round
                      ? context.arcade.bar
                      : null,
                  contentPadding: !context.look.boxes.drawsLines
                      ? const EdgeInsets.symmetric(horizontal: 17, vertical: 13)
                      : null,
                  isDense: true,
                  errorText: _error,
                  errorMaxLines: 3,
                ),
                onChanged: _changed,
              ),
            ),
          ],
          const SizedBox(width: 6),
          // Hand-drawn look: the button is smaller than the field, sits a
          // little high and a little turned, so the row never looks ruled.
          BallPop(
            key: widget.sendKey,
            of: (_micShown && !removed) || _recording,
            child: (_micShown && !removed) || _recording
            ? _micButton(context, removed)
            : Padding(
              padding: EdgeInsets.only(bottom: context.look.askew ? 5 : 0),
              child: Askew(
                seed: 3,
                degrees: 3,
                shift: 0,
                child: IconButton.filled(
                  key: const Key('composer-send'),
                  tooltip: 'Send',
                  style: sendButtonStyle(context, seed: 3),
                  // Send is disabled while a video is still normalizing
                  // (app-ui: Video send progress).
                  onPressed: _sending || _addingVideos || removed
                      ? null
                      : _send,
                  icon: const Icon(Icons.send, size: 18),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  /// The microphone: held to record. It keeps its place in the row while
  /// recording, so the finger that holds it keeps its pointer.
  Widget _micButton(BuildContext context, bool removed) {
    final scheme = Theme.of(context).colorScheme;
    final active = _recording;
    return Listener(
      key: const Key('record-voice'),
      onPointerDown: removed || _sending ? null : _micDown,
      onPointerMove: _micMove,
      onPointerUp: _micUp,
      onPointerCancel: _micCancel,
      child: Semantics(
        label: 'Hold to record a voice message',
        button: true,
        child: Container(
          // Irregular boxes: smaller than the field and off its line; a theme
          // that sets nothing askew lines it up with the field.
          width: _composerButtonSize(context.arcade),
          height: _composerButtonSize(context.arcade),
          margin: context.look.askew
              ? const EdgeInsets.only(bottom: 7, right: 3)
              : EdgeInsets.zero,
          decoration: sketchBox(
            rough: context.arcade.rough,
            radius: context.look.boxes.drawsLines
                ? null
                : composerButtonBallSize / 2,
            border: scheme.outline,
            fill: active
                ? (_willCancel ? scheme.error : scheme.primary)
                : scheme.primary,
            width: context.arcade.lineWidth,
            shadow: buttonShadow * context.arcade.shadowScale,
            shadowColor: scheme.shadow,
            seed: 6,
          ),
          child: Icon(
            active && _willCancel ? Icons.delete : Icons.mic,
            color: scheme.onPrimary,
          ),
        ),
      ),
    );
  }

  /// The strip shown while the mic is held: a red dot, the time, and the
  /// slide-to-cancel hint, which follows the finger.
  Widget _recordingInfo(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final cancelling = _willCancel;
    return SizedBox(
      key: const Key('recording-bar'),
      height: 48,
      child: Row(
        children: [
          Icon(Icons.fiber_manual_record, color: scheme.error, size: 16),
          const SizedBox(width: 8),
          Text(
            key: const Key('recording-time'),
            clipLengthText(_elapsed),
            style: Theme.of(context).textTheme.titleMedium,
          ),
          Expanded(
            child: Transform.translate(
              offset: Offset(-_slide.clamp(0.0, voiceCancelDistance), 0),
              child: Text(
                cancelling ? 'Release to cancel' : '‹ Slide to cancel',
                key: const Key('slide-to-cancel'),
                textAlign: TextAlign.center,
                style: TextStyle(
                  color: cancelling ? scheme.error : scheme.onSurfaceVariant,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  /// The finished recording: play it, delete it, or send it.
  Widget _previewRow(BuildContext context) {
    final clip = _clip!;
    final preview = _preview!;
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(4, 4, 8, 8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(error, style: asTyped(context, TextStyle(color: scheme.error))),
            ),
          Row(
            key: const Key('voice-preview'),
            children: [
              IconButton(
                key: const Key('preview-delete'),
                tooltip: 'Delete the recording',
                onPressed: _sending ? null : _deleteClip,
                icon: const Icon(Icons.delete_outline),
              ),
              AnimatedBuilder(
                animation: preview,
                builder: (context, _) {
                  final playing = preview.isPlaying(0);
                  final position = preview.positionOf(0);
                  final progress = clip.length.inMilliseconds == 0
                      ? 0.0
                      : (position.inMilliseconds / clip.length.inMilliseconds)
                            .clamp(0.0, 1.0);
                  return Expanded(
                    child: Row(
                      children: [
                        IconButton(
                          key: const Key('preview-play'),
                          tooltip: playing ? 'Pause' : 'Play',
                          onPressed: () => _previewToggle(preview, clip),
                          icon: Icon(playing ? Icons.pause : Icons.play_arrow),
                        ),
                        Expanded(
                          child: LinearProgressIndicator(value: progress),
                        ),
                        const SizedBox(width: 8),
                        Text(
                          key: const Key('preview-length'),
                          clipLengthText(
                            position > Duration.zero ? position : clip.length,
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
              const SizedBox(width: 4),
              Askew(
                seed: 4,
                degrees: 3,
                shift: 0,
                child: IconButton.filled(
                  key: const Key('send-voice'),
                  tooltip: 'Send voice message',
                  style: sendButtonStyle(context, seed: 4),
                  onPressed: _sending ? null : _sendClip,
                  icon: const Icon(Icons.send, size: 18),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Future<void> _previewToggle(VoicePlayback preview, VoiceClip clip) async {
    try {
      await preview.toggle(0, () async => clip.path);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }
}

/// The send and mic buttons' size under a theme without lines: the field's
/// height.
const double composerButtonBallSize = 46;

double _composerButtonSize(ArcadeTokens t) =>
    t.look.askew ? 36 : composerButtonBallSize;

/// The send button's look: the accent fill with the accent's own text colour
/// (never the white of plain icons), a
/// hand-drawn box with the button shadow, and a size a little under the
/// field's.
ButtonStyle sendButtonStyle(BuildContext context, {int seed = 0}) {
  final scheme = Theme.of(context).colorScheme;
  final size = _composerButtonSize(context.arcade);
  final style = IconButton.styleFrom(
    backgroundColor: scheme.primary,
    foregroundColor: scheme.onPrimary,
    disabledBackgroundColor: scheme.primary.withValues(alpha: 0.5),
    disabledForegroundColor: scheme.onPrimary.withValues(alpha: 0.7),
    fixedSize: Size(size, size),
    minimumSize: Size(size, size),
    padding: EdgeInsets.zero,
    tapTargetSize: MaterialTapTargetSize.padded,
    shape: ArcadeBorder(
      color: scheme.outline,
      width: context.arcade.lineWidth,
      shadow: buttonShadow * context.arcade.shadowScale,
      shadowColor: scheme.shadow,
      seed: seed,
      rough: context.arcade.rough,
      radius: context.look.boxes.drawsLines
                ? null
                : composerButtonBallSize / 2,
    ),
  );
  if (context.arcade.fills == null) return style;
  final colors = iconButtonColors(
    context.arcade,
    fill: scheme.primary,
    icon: scheme.onPrimary,
  );
  return style.copyWith(
    backgroundColor: colors.fill,
    foregroundColor: colors.icon,
  );
}
