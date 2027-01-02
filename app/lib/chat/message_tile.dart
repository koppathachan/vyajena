// app-ui: Chat screen. One message. Another user's message shows its sender
// as "Ali (alice)" and sits on the left. A message from this user (any of
// their devices, `ownUser`) sits on the right, sized to its text, with no
// sender label; one this device sent (`outgoing`) also shows its send
// status inline at the end of the bubble: ⏳ sending, ✓ accepted, or failed
// with the reason (qa-fixes design D1). A body this version does not know
// shows a placeholder.
//
// app-ui: Mentions of me; Reply to a message (change `mentions`). Mentions
// are drawn with the reader's name for their target, mentions of this user
// highlighted. A reply shows who and what it answers above its text; the
// quote is tappable. Swiping right or long-pressing offers Reply.
//
// app-ui: Play a voice message. A voice message is a bubble with a play button
// and the waveform (audio_bubble.dart).
import 'dart:typed_data';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/cabinet.dart';
import '../app/arcade/fire.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';

import '../core/core_service.dart';
import '../vyrds/vyrds_card.dart';
import 'audio_bubble.dart';
import 'emoji.dart';
import 'gallery.dart';
import 'game_card.dart';
import 'image_bubble.dart';
import 'links.dart';
import 'mentions.dart';
import 'polaroid.dart';
import 'reactions.dart';
import 'time_text.dart';
import 'video_bubble.dart';
import 'sticker_sound.dart';
import 'voice_playback.dart';

/// Placeholder for a message body this version does not know.
const unsupportedText =
    'This message needs a newer version of the app to be shown.';

/// The status mark of an own message.
String statusText(SendState status) => switch (status) {
  SendState_Sending() => '⏳',
  SendState_Accepted() => '✓',
  SendState_Failed(:final reason) => failureText(reason),
  // Held while the chat is out of sync: kept and re-sent on re-sync, shown
  // distinctly from a silent ⏳ (app-ui: Out-of-sync re-sync affordance).
  SendState_OutOfSync() => '⟳ out of sync',
};

/// What a failed send says, in words: the server's rejection names and the
/// core's own reasons become plain text; anything else is shown as it came.
String failureText(String reason) => 'Not sent: ${failureReason(reason)}';

/// Why the server or the core refused, in plain words.
String failureReason(String reason) {
  final known = switch (reason) {
    'REJECTION_REASON_POLICY_VIOLATION' => 'the server refused it',
    'REJECTION_REASON_TOO_LARGE' => 'too large for the server',
    'REJECTION_REASON_MALFORMED' => 'the server could not read it',
    'REJECTION_REASON_DUPLICATE_MISMATCH' => 'the server saw it twice',
    'REJECTION_REASON_GROUP_CLOSED' => 'this chat is closed',
    'REJECTION_REASON_STALE_EPOCH' => 'the group changed, try again',
    'REJECTION_REASON_UNSPECIFIED' => 'the server refused it',
    _ => null,
  };
  return known ?? reason;
}

/// What the long-press sheet's reply entry says.
const replyLabel = 'Reply';

/// What the long-press sheet's Copy entry says (message-actions: Copy a
/// message).
const copyLabel = 'Copy';

/// What the long-press sheet's Forward entry says (message-actions: Forward a
/// message).
const forwardLabel = 'Forward';

/// What a reply to a picture without a caption quotes.
const pictureQuote = 'Picture';

/// What a reply to a voice message quotes.
const voiceQuote = 'Voice message';

/// What the long-press sheet's entry for sending a picture again says.
const resendPictureLabel = 'Resend picture';

/// What the long-press sheet's entry for sending a voice message again says.
const resendVoiceLabel = 'Resend voice message';

/// What the long-press sheet's entry for sending a video again says.
const resendVideoLabel = 'Resend video';

/// What the sheet's entry for sending a failed text message again says.
const retryTextLabel = 'Retry';

/// What a reply to a video quotes.
const videoQuote = 'Video';

/// What the long-press sheet's Delete entry says (message-deletion).
const deleteLabel = 'Delete';

/// What the entry says on an own delete still waiting to be sent, whose message
/// stays when it is cancelled (app-ui: An unsent message always offers Delete).
const cancelDeleteLabel = 'Cancel delete';

/// What the long-press sheet's Report entry says (moderation: Report a message).
const reportLabel = 'Report';

/// What the long-press sheet's Block entry says (moderation: Block a user).
const blockLabel = 'Block';

/// What the long-press sheet's save-to-library entry says for a received image
/// (sticker-library: Save a sticker).
const saveStickerLabel = 'Save to my stickers';

/// What the long-press sheet of a downloaded still sticker says.
const viewStickerLabel = 'View full screen';

/// The tombstone of a deleted message (message-deletion: Tombstone, not
/// erasure).
const deletedText = 'This message was deleted';

/// The tombstone of a message an admin deleted in a group.
const deletedByAdminText = 'This message was deleted by the admin';

/// What a reply to a deleted message quotes (message-deletion: Deleting media
/// and replies).
const deletedQuote = 'deleted message';

/// How close in time, in ms, two messages from one sender must be to share a
/// run (app-ui: Compact message runs).
const runGapMs = 2 * 60 * 1000;

/// Whether [b], the message after [a], continues [a]'s run: the same sender
/// within [runGapMs].
bool sameRun(ChatMessage a, ChatMessage b) {
  if (a.sender != b.sender || a.ownUser != b.ownUser) return false;
  final ta = (a.sentAtMs ?? a.acceptedAtMs)?.toInt();
  final tb = (b.sentAtMs ?? b.acceptedAtMs)?.toInt();
  if (ta == null || tb == null) return false;
  return (tb - ta).abs() <= runGapMs;
}

/// Whether [message] is a transparent image — a sticker — with no caption and no
/// reply, which is drawn without an opaque bubble fill, so its transparency reads
/// against the chat (photo-sticker: Sticker is an image; app-ui: Create a
/// sticker). A sticker is indistinguishable on the wire from any transparent
/// image, so this keys off the ThumbHash the core decodes, not a wire flag.
bool isSticker(ChatMessage message, CoreService? core) =>
    switch (message.body) {
      ChatBody_Image(:final image) =>
        message.reply == null &&
            (image.caption?.isEmpty ?? true) &&
            (core?.thumbhashIsTransparent(image.thumbhash) ?? false),
      _ => false,
    };

/// Whether saving [message] gives a still picture of what may be a video sticker
/// (app-ui: Save a photo or video).
bool savesStill(ChatMessage message, CoreService? core) =>
    isSticker(message, core) &&
    switch (message.body) {
      ChatBody_Image(:final image) => isVideoStickerShape(image),
      _ => false,
    };

/// One message row.
class MessageTile extends StatelessWidget {
  const MessageTile({
    super.key,
    required this.message,
    required this.sender,
    this.mentionLabel,
    this.onMention,
    this.me,
    this.replyTo,
    this.onReply,
    this.onCopy,
    this.onForward,
    this.onSave,
    this.onQuoteTap,
    this.core,
    this.onResendImage,
    this.onResendAudio,
    this.onResendVideo,
    this.onRetryText,
    this.onReact,
    this.reactorName,
    this.onDelete,
    this.onReport,
    this.onBlock,
    this.onSaveSticker,
    this.playback,
    this.stickerSound,
    this.showSender = true,
    this.firstInRun = true,
    this.lastInRun = true,
    this.joined = false,
  });

  final ChatMessage message;

  /// Whether this bubble opens a run of one sender's messages (it names the
  /// sender) and whether it closes it (it shows the time and the hard shadow).
  /// A lone message is both (app-ui: Compact message runs).
  final bool firstInRun;
  final bool lastInRun;

  /// Whether it lies in the one box of its run's texts ([JoinedTexts]) and so
  /// draws none.
  final bool joined;

  /// Whether another user's bubble names its sender: in the lobby and named
  /// groups only, never in a DM (app-shell: Conversation screen).
  final bool showSender;

  /// How to show the sender, "Ali (alice)".
  final String sender;

  /// The name drawn after a mention's "@" or "#"; the username when unset, and
  /// null for a channel this device does not know.
  final String? Function(MentionTarget target)? mentionLabel;

  /// A mention of a user or a channel was tapped.
  final void Function(MentionTarget target)? onMention;

  /// This device's user, whose mentions are highlighted.
  final UserRef? me;

  /// How to show the user a reply answers.
  final String? replyTo;

  /// Starts a reply to this message (swipe right, or long-press → Reply).
  final VoidCallback? onReply;

  /// Copies this message's text to the clipboard (long-press → Copy). The sheet
  /// shows Copy only when this is set: the owner sets it for a text body or a
  /// captioned image (message-actions: Copy a message).
  final VoidCallback? onCopy;

  /// Forwards this message's text, photo or video to another chat (long-press →
  /// Forward, or the full-screen viewer, whose context it is given). The sheet
  /// shows Forward only when this is set (app-ui: Forward a message).
  final void Function(BuildContext context)? onForward;

  /// Saves this message's photo or video to the phone's gallery (long-press →
  /// "Save to gallery", or the full-screen viewer), shown only when this is set
  /// (app-ui: Save a photo or video).
  final void Function(BuildContext context)? onSave;

  /// The reply's quote was tapped.
  final VoidCallback? onQuoteTap;

  /// The core, which an image message needs to load its picture.
  final CoreService? core;

  /// Resends an own picture as a new message (long-press → "Resend
  /// picture").
  final VoidCallback? onResendImage;

  /// Resends an own voice message as a new message (long-press → "Resend
  /// voice message").
  final VoidCallback? onResendAudio;

  /// Resends an own video as a new message (long-press → "Resend video").
  final VoidCallback? onResendVideo;

  /// Sends a failed text message again (long-press or tap → Retry).
  final VoidCallback? onRetryText;

  /// Reacts with a pose picked at the top of the long-press sheet, which shows
  /// them only when this is set (pet-reactions: Picking and showing reactions).
  final void Function(ReactionPose pose)? onReact;

  /// How to show a user who reacted; the username when unset.
  final String Function(UserRef user)? reactorName;

  /// Deletes this message (long-press → Delete), when this device may: an admin
  /// device in the lobby or a named group (any message), or the user's own
  /// message in a DM. The sheet shows Delete only when this is set
  /// (message-deletion: Who may delete).
  final VoidCallback? onDelete;

  /// Reports this message to the admin (long-press → Report), for a message
  /// from another user. The sheet shows Report only when this is set
  /// (moderation: Report a message).
  final VoidCallback? onReport;

  /// Blocks this message's sender (long-press → Block), for a message from
  /// another user. The sheet shows Block only when this is set (moderation:
  /// Block a user).
  final VoidCallback? onBlock;

  /// Saves a received image to the user's sticker library (long-press → "Save
  /// to my stickers"), for an image from another user. The sheet shows it only
  /// when this is set (sticker-library: Save a sticker).
  final VoidCallback? onSaveSticker;

  /// The chat's one player, which a voice message plays through.
  final VoicePlayback? playback;

  /// The chat's one player for the sound of video stickers.
  final StickerSound? stickerSound;

  String? _label(MentionTarget target) =>
      mentionLabel?.call(target) ??
      switch (target) {
        MentionTarget_User(:final user) => user.username,
        MentionTarget_Everyone() => everyoneLabel,
        MentionTarget_Channel() => null,
      };

  /// The species of the user's own pet, which the poses are drawn with.
  Future<PetSpecies?> _ownSpecies() async {
    final me = this.me;
    if (me == null) return null;
    try {
      return (await core?.profile(me))?.pet?.species;
    } on Object {
      return null;
    }
  }

  Future<void> _sheet(BuildContext context) async {
    final resend = message.outgoing && message.body is ChatBody_Image
        ? onResendImage
        : null;
    final resendVoice = message.outgoing && message.body is ChatBody_Audio
        ? onResendAudio
        : null;
    final resendVideo = message.outgoing && message.body is ChatBody_Video
        ? onResendVideo
        : null;
    final retry =
        message.outgoing &&
            message.body is ChatBody_Text &&
            message.status is SendState_Failed
        ? onRetryText
        : null;
    final react = onReact;
    final core = this.core;
    final species = react == null ? null : await _ownSpecies();
    final sticker = await _stillSticker();
    if (!context.mounted) return;
    final choice = await showModalBottomSheet<Object>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (context) => SafeArea(
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (react != null && core != null)
                ReactionPicker(
                  core: core,
                  species: species,
                  current: message.reactions
                      .where((r) => r.own)
                      .firstOrNull
                      ?.pose,
                  onPick: (pose) => Navigator.of(context).pop(pose),
                ),
              ListTile(
                leading: const Icon(Icons.reply),
                title: const Text(replyLabel),
                onTap: () => Navigator.of(context).pop('reply'),
              ),
              if (onCopy != null)
                ListTile(
                  key: const Key('copy'),
                  leading: const Icon(Icons.copy),
                  title: const Text(copyLabel),
                  onTap: () => Navigator.of(context).pop('copy'),
                ),
              if (onForward != null)
                ListTile(
                  key: const Key('forward'),
                  leading: const Icon(Icons.forward),
                  title: const Text(forwardLabel),
                  onTap: () => Navigator.of(context).pop('forward'),
                ),
              if (sticker != null)
                ListTile(
                  key: const Key('view-sticker'),
                  leading: const Icon(Icons.fullscreen),
                  title: const Text(viewStickerLabel),
                  onTap: () => Navigator.of(context).pop('view-sticker'),
                ),
              if (onSave != null)
                ListTile(
                  key: const Key('save-to-gallery'),
                  leading: const Icon(Icons.save_alt),
                  title: Text(
                    savesStill(message, core)
                        ? saveStillLabel
                        : saveToGalleryLabel,
                  ),
                  onTap: () => Navigator.of(context).pop('save'),
                ),
              if (resend != null)
                ListTile(
                  key: const Key('resend-picture'),
                  leading: const Icon(Icons.refresh),
                  title: const Text(resendPictureLabel),
                  onTap: () => Navigator.of(context).pop('resend'),
                ),
              if (resendVoice != null)
                ListTile(
                  key: const Key('resend-voice'),
                  leading: const Icon(Icons.refresh),
                  title: const Text(resendVoiceLabel),
                  onTap: () => Navigator.of(context).pop('resend-voice'),
                ),
              if (resendVideo != null)
                ListTile(
                  key: const Key('resend-video'),
                  leading: const Icon(Icons.refresh),
                  title: const Text(resendVideoLabel),
                  onTap: () => Navigator.of(context).pop('resend-video'),
                ),
              if (retry != null)
                ListTile(
                  key: const Key('retry-text'),
                  leading: const Icon(Icons.refresh),
                  title: const Text(retryTextLabel),
                  onTap: () => Navigator.of(context).pop('retry-text'),
                ),
              if (onDelete != null)
                ListTile(
                  key: const Key('delete'),
                  leading: const Icon(Icons.delete_outline),
                  title: Text(
                    message.outgoing &&
                            message.body is ChatBody_Deleted &&
                            message.status is! SendState_Failed
                        ? cancelDeleteLabel
                        : deleteLabel,
                  ),
                  onTap: () => Navigator.of(context).pop('delete'),
                ),
              if (onReport != null)
                ListTile(
                  key: const Key('report'),
                  leading: const Icon(Icons.flag_outlined),
                  title: const Text(reportLabel),
                  onTap: () => Navigator.of(context).pop('report'),
                ),
              if (onBlock != null)
                ListTile(
                  key: const Key('block'),
                  leading: const Icon(Icons.block),
                  title: const Text(blockLabel),
                  onTap: () => Navigator.of(context).pop('block'),
                ),
              if (onSaveSticker != null)
                ListTile(
                  key: const Key('save-sticker'),
                  leading: const Icon(Icons.bookmark_add_outlined),
                  title: const Text(saveStickerLabel),
                  onTap: () => Navigator.of(context).pop('save-sticker'),
                ),
            ],
          ),
        ),
      ),
    );
    switch (choice) {
      case final ReactionPose pose:
        react?.call(pose);
      case 'reply':
        onReply?.call();
      case 'copy':
        onCopy?.call();
      case 'view-sticker':
        if (context.mounted) {
          await Navigator.of(context).push(
            MaterialPageRoute<void>(
              builder: (_) => ImageViewer(
                picture: sticker!,
                onForward: onForward,
                onSave: onSave,
              ),
            ),
          );
        }
      case 'forward':
        if (context.mounted) onForward?.call(context);
      case 'save':
        if (context.mounted) onSave?.call(context);
      case 'resend':
        resend?.call();
      case 'resend-voice':
        resendVoice?.call();
      case 'resend-video':
        resendVideo?.call();
      case 'retry-text':
        retry?.call();
      case 'delete':
        onDelete?.call();
      case 'report':
        onReport?.call();
      case 'block':
        onBlock?.call();
      case 'save-sticker':
        onSaveSticker?.call();
    }
  }

  /// The downloaded picture of a still sticker message, or null.
  Future<Uint8List?> _stillSticker() async {
    final core = this.core;
    final body = message.body;
    if (core == null || body is! ChatBody_Image) return null;
    if (!isStickerImage(core, body.image)) return null;
    final picture = await core.cachedImage(message.id);
    return picture == null || isAnimatedWebp(picture) ? null : picture;
  }

  /// A plain text body: drawn large when it is only a few emoji ("jumbomoji",
  /// see emoji.dart), else as ordinary text with its mentions and links.
  Widget _text(BuildContext context, String text) {
    final jumbo = jumboEmojiSize(text);
    if (jumbo != null) {
      return Text(
        text,
        key: ValueKey('jumbo-${message.id}'),
        style: asTyped(context, TextStyle(fontSize: jumbo, height: 1.15)),
      );
    }
    return _withMentions(context, text);
  }

  /// A tombstone for a deleted message (message-deletion: Tombstone, not
  /// erasure): the italic "This message was deleted" (with "by the admin" for a
  /// moderator delete). A delete is final, DMs included, so there is nothing to
  /// reveal.
  Widget _tombstone(BuildContext context, bool byAdmin) {
    final scheme = Theme.of(context).colorScheme;
    return Text(
      byAdmin ? deletedByAdminText : deletedText,
      style: TextStyle(
        fontStyle: FontStyle.italic,
        color: scheme.onSurfaceVariant,
      ),
    );
  }

  /// la-pipopipette: the game card for a `GameStart` anchor message. The card
  /// loads and watches the board from the core; without a core (some previews)
  /// it shows a bare label.
  Widget _game(
    BuildContext context,
    Uint8List gameId,
    bool result,
    GameName game,
  ) {
    final core = this.core;
    if (core == null) {
      final scheme = Theme.of(context).colorScheme;
      return Text(
        game == GameName.vyrds ? 'Vyrds' : 'La Pipopipette',
        style: TextStyle(color: scheme.onSurfaceVariant),
      );
    }
    // vyrds-games: A Vyrds game shows like any game and opens its own board.
    if (game == GameName.vyrds) {
      return VyrdsHistoryCard(core: core, gameId: gameId, result: result);
    }
    return GameCard(
      core: core,
      chatId: message.chatId.toInt(),
      gameId: gameId,
      result: result,
    );
  }

  /// [text] with this message's mentions and its links drawn in it.
  Widget _withMentions(BuildContext context, String text) => _MessageText(
    text: text,
    mentions: message.mentions,
    label: _label,
    onMention: onMention,
    me: me,
    own: message.ownUser,
  );

  Widget _image(BuildContext context, ImageView image) {
    final core = this.core;
    final caption = image.caption;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (core == null)
          const Text('Picture')
        else
          ImageBubble(
            key: ValueKey('image-${message.id}'),
            core: core,
            messageId: message.id,
            image: image,
            onForward: onForward,
            onSave: onSave,
            sounds: stickerSound,
            onDoubleTap: switch (onReact) {
              final onReact? => () => reactToDoubleTap(onReact),
              null => null,
            },
          ),
        if (caption != null && caption.isNotEmpty) ...[
          const SizedBox(height: 6),
          _withMentions(context, caption),
        ],
      ],
    );
  }

  Widget _audio(BuildContext context, AudioView audio) {
    final core = this.core;
    final playback = this.playback;
    if (core == null || playback == null) return const Text('Voice message');
    return AudioBubble(
      key: ValueKey('audio-${message.id}'),
      core: core,
      messageId: message.id,
      audio: audio,
      playback: playback,
    );
  }

  Widget _video(BuildContext context, VideoView video) {
    final core = this.core;
    if (core == null) return const Text('Video');
    final caption = video.caption;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        VideoBubble(
          key: ValueKey('video-${message.id}'),
          core: core,
          messageId: message.id,
          video: video,
          onForward: onForward,
          onSave: onSave,
        ),
        if (caption != null && caption.isNotEmpty) ...[
          const SizedBox(height: 6),
          _withMentions(context, caption),
        ],
      ],
    );
  }

  Widget _quote(BuildContext context, ReplyQuote reply) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return InkWell(
      key: ValueKey('quote-${message.id}'),
      onTap: onQuoteTap,
      child: Container(
        margin: const EdgeInsets.only(bottom: 4),
        padding: const EdgeInsets.fromLTRB(8, 4, 8, 4),
        decoration: !context.look.boxes.drawsLines
            ? BoxDecoration(
                color: scheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(12),
              )
            : ShapeDecoration(
                shape: SketchEdgeBorder(
                  color: scheme.primary,
                  width: 3,
                  left: true,
                  rough: context.arcade.rough,
                ),
                color: scheme.surfaceContainerHighest,
              ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              replyTo ?? reply.to.username,
              style: asTyped(
                context,
                text.labelSmall?.copyWith(color: scheme.primary),
              ),
            ),
            _quoteBody(context, reply),
          ],
        ),
      ),
    );
  }

  /// The quoted original's preview, driven by its kind so it renders even when
  /// this device does not hold the original (message-content: Reply quote
  /// describes the original's kind): a voice original as a mic glyph and the
  /// duration, a captionless picture as a picture glyph, and text as its quote.
  Widget _quoteBody(BuildContext context, ReplyQuote reply) {
    final scheme = Theme.of(context).colorScheme;
    final style = Theme.of(
      context,
    ).textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant);
    // message-deletion: Deleting media and replies. A reply to a message this
    // device knows was deleted quotes "deleted message", not the stale snapshot.
    if (reply.originalDeleted) {
      return Text(
        deletedQuote,
        style: style?.copyWith(fontStyle: FontStyle.italic),
      );
    }
    switch (reply.kind) {
      case ReplyKind.audio:
        final length = clipLengthText(Duration(milliseconds: reply.durationMs));
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.mic, size: 16, color: scheme.onSurfaceVariant),
            const SizedBox(width: 4),
            Text('$voiceQuote · $length', style: style),
          ],
        );
      case ReplyKind.video:
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.videocam, size: 16, color: scheme.onSurfaceVariant),
            const SizedBox(width: 4),
            Text(videoQuote, style: style),
          ],
        );
      case ReplyKind.image:
        final c = core;
        final blur = (reply.thumbhash.isEmpty || c == null)
            ? null
            : c.thumbhashPreview(Uint8List.fromList(reply.thumbhash));
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (blur != null)
              ClipRRect(
                borderRadius: BorderRadius.zero,
                child: Image.memory(
                  blur,
                  width: 28,
                  height: 28,
                  fit: BoxFit.cover,
                ),
              )
            else
              Icon(Icons.photo, size: 16, color: scheme.onSurfaceVariant),
            const SizedBox(width: 4),
            Flexible(
              child: Text(
                reply.quote.isEmpty ? pictureQuote : reply.quote,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: reply.quote.isEmpty ? style : asTyped(context, style),
              ),
            ),
          ],
        );
      case ReplyKind.text:
        return Text(
          reply.quote.isEmpty ? unsupportedText : reply.quote,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: reply.quote.isEmpty ? style : asTyped(context, style),
        );
    }
  }

  @override
  Widget build(BuildContext context) {
    // A card and a sticker have no bubble: what is around them lies on the page,
    // in the page's own colours.
    final sticker = isSticker(message, core);
    if (_card != null || sticker) {
      return Builder(builder: (context) => _bubble(context, sticker: sticker));
    }
    // Inside a bubble the scheme's text colours follow the bubble's fill, so
    // quotes, labels and media controls read on yellow, purple or card.
    final theme = Theme.of(context);
    final arcade = context.arcade;
    // A game renders as a neutral (received) bubble for everyone, so its text and
    // accent must use the received colours too — keying these off ownUser would
    // paint own-message text over the wrong fill and wash the card out.
    final bubbleOwn = message.ownUser && message.body is! ChatBody_Game;
    final onBubble = bubbleOwn ? arcade.onBubbleMine : arcade.onBubbleTheirs;
    final scheme = theme.colorScheme;
    return Theme(
      data: theme.copyWith(
        // The text styles carry their own colour, so recolour them too.
        textTheme: theme.textTheme.apply(
          bodyColor: onBubble,
          displayColor: onBubble,
        ),
        colorScheme: scheme.copyWith(
          onSurface: onBubble,
          onSurfaceVariant: arcade.fills != null
              ? arcade.muted
              : onBubble.withValues(alpha: 0.8),
          primary: bubbleOwn ? onBubble : scheme.primary,
          surfaceContainerHighest: arcade.fills == null
              ? onBubble.withValues(alpha: 0.12)
              : bubbleOwn || message.mentionsMe
              ? arcade.bg
              : arcade.glass,
        ),
      ),
      child: Builder(builder: (context) => _bubble(context, sticker: false)),
    );
  }

  /// The sender's name: the accent, or the person's own colour (app-ui: Arcade
  /// look).
  Color _senderColor(BuildContext context) =>
      personColor(context.arcade, message.sender.username) ??
      Theme.of(context).colorScheme.primary;

  // The time and the delivery tick sit on one right-aligned line below the
  // body. A MainAxisSize.max Row forwards its intrinsic width, so the bubble
  // widens to keep both on the line; the status is Flexible so a long failure
  // reason wraps rather than overflowing the bubble.
  Widget _meta(BuildContext context, int? sentMs, SendState? status) {
    final scheme = Theme.of(context).colorScheme;
    final color = scheme.onSurfaceVariant;
    final text = Theme.of(context).textTheme;
    return Row(
      mainAxisAlignment: MainAxisAlignment.end,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (sentMs != null && lastInRun)
          Text(
            clockText(context, sentMs),
            key: ValueKey('time-${message.id}'),
            style: text.labelSmall?.copyWith(color: color),
          ),
        if (sentMs != null && lastInRun && status != null)
          const SizedBox(width: 6),
        if (status is SendState_Failed && context.arcade.fills != null)
          Flexible(child: _failedMark(context, status))
        else if (status != null && (lastInRun || status is! SendState_Accepted))
          Flexible(
            child: Text(
              statusText(status),
              style: status is SendState_Failed
                  // A failure stays in the bubble's own text
                  // colour (the error red is unreadable on the
                  // yellow and purple fills) and goes bold.
                  ? asTyped(
                      context,
                      text.labelSmall?.copyWith(
                        color: scheme.onSurface,
                        fontWeight: FontWeight.w700,
                      ),
                    )
                  : text.labelSmall?.copyWith(color: color),
            ),
          ),
      ],
    );
  }

  /// Calm states without lines: a failed send as a filled mark with an icon
  /// and its words.
  Widget _failedMark(BuildContext context, SendState_Failed status) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: ValueKey('failed-${message.id}'),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: scheme.error,
        borderRadius: BorderRadius.circular(context.arcade.radius!),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.priority_high, size: 14, color: scheme.onError),
          const SizedBox(width: 4),
          Flexible(
            child: Text(
              statusText(status),
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                color: scheme.onError,
                fontWeight: FontWeight.w700,
              ),
            ),
          ),
        ],
      ),
    );
  }

  /// The card this message is, if it is one.
  (ImageView, CardView)? get _card => switch (message.body) {
    ChatBody_Image(:final image) => switch (image.card) {
      final CardView card => (image, card),
      null => null,
    },
    _ => null,
  };

  /// A polaroid card: no bubble around it, so its tilt and paper show
  /// (polaroid-cards: A card flips and opens its link).
  Widget _polaroid(BuildContext context, ImageView image, CardView card) {
    final core = this.core;
    if (core == null) return const Text(cardQuote);
    final own = message.ownUser;
    final sentMs = messageTimeMs(message);
    final status = message.outgoing ? message.status : null;
    final theme = Theme.of(context);
    return Align(
      alignment: own ? Alignment.centerRight : Alignment.centerLeft,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        child: SizedBox(
          width: polaroidWidth + 28,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (!own && showSender && firstInRun)
                FirePlate(
                  child: Text(
                    sender,
                    style: asTyped(
                      context,
                      theme.textTheme.labelMedium?.copyWith(
                        color: _senderColor(context),
                      ),
                    ),
                  ),
                ),
              CardBubble(
                key: ValueKey('card-${message.id}'),
                core: core,
                messageId: message.id,
                image: image,
                card: card,
                sender: sender,
                date: sentMs == null
                    ? null
                    : MaterialLocalizations.of(context).formatShortDate(
                        DateTime.fromMillisecondsSinceEpoch(sentMs),
                      ),
              ),
              FirePlate(child: _meta(context, sentMs, status)),
            ],
          ),
        ),
      ),
    );
  }

  Widget _bubble(BuildContext context, {required bool sticker}) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final own = message.ownUser;
    final status = message.outgoing ? message.status : null;
    final sentMs = messageTimeMs(message);
    // The time and the delivery tick sit on a run's last bubble; a bubble
    // earlier in the run shows a mark only when it is not simply delivered.
    final showMeta = lastInRun
        ? (sentMs != null || status != null)
        : (status != null && status is! SendState_Accepted);
    final displayBody = message.body;
    // A game is a shared board, not one side's message, so it renders neutrally
    // for everyone — the received colour and side, never the sender's own — with
    // the starter named above it as the only authorship cue (la-pipopipette).
    final isGame = displayBody is ChatBody_Game;
    final bubbleOwn = own && !isGame;
    // The referee sends the result of a Vyrds game, and it is never named
    // (service-accounts: Service accounts are never listed).
    final fromReferee = isRefereeCard(message);
    final core = this.core;
    final textBody = switch (displayBody) {
      ChatBody_Text(:final text) => _text(context, text),
      ChatBody_Image(:final image) => _image(context, image),
      ChatBody_Audio(:final audio) => _audio(context, audio),
      ChatBody_Video(:final video) => _video(context, video),
      ChatBody_Deleted(:final byAdmin) => _tombstone(context, byAdmin),
      ChatBody_Game(:final gameId, :final result, :final game) => _game(
        context,
        gameId,
        result,
        game,
      ),
      ChatBody_Unsupported() => Text(
        unsupportedText,
        style: TextStyle(
          fontStyle: FontStyle.italic,
          color: scheme.onSurfaceVariant,
        ),
      ),
    };
    final reply = message.reply;
    final body = reply == null
        ? textBody
        : Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [_quote(context, reply), textBody],
          );
    // Everything here sizes to its content: a widget that fills the width
    // it is given (an Align, say) would stretch the bubble across the
    // screen (design D1).
    // A sticker has no box, so its words lie on the page.
    Widget plated(Widget child) => sticker ? FirePlate(child: child) : child;
    final content = bubbleOwn
        ? body
        : Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              if ((isGame || showSender) && firstInRun && !fromReferee) ...[
                plated(
                  Text(
                    sender,
                    style: asTyped(
                      context,
                      text.labelMedium?.copyWith(color: _senderColor(context)),
                    ),
                  ),
                ),
                const SizedBox(height: 2),
              ],
              body,
            ],
          );
    final arcade = context.arcade;
    // Compact runs (app-ui: Compact message runs): a fixed 10px from the
    // screen edge, no tilt, 2px between the bubbles of one run and 8px between
    // runs, and the hard shadow on the run's last bubble only. Each bubble keeps
    // its own hand-drawn wobble, from the message id.
    const side = 10.0;
    final top = firstInRun ? 4.0 : 1.0;
    final shadow = lastInRun ? bubbleShadow * arcade.shadowScale : 0.0;
    final bottom = lastInRun ? 2.0 + shadow : 1.0;
    const turn = 0.0;
    final row = switch (_card) {
      (final image, final card) => _polaroid(context, image, card),
      null when joined => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 2),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [content, if (showMeta) _meta(context, sentMs, status)],
        ),
      ),
      null => Align(
        alignment: bubbleOwn ? Alignment.centerRight : Alignment.centerLeft,
        child: _turned(
          turn,
          ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 480),
            child: Card(
              color: sticker
                  ? Colors.transparent
                  : arcade.look.boxes == BoxLook.round && message.mentionsMe
                  // No lines, so a mention tints the bubble (design D6).
                  ? arcade.mention.withValues(alpha: 0.18)
                  : arcade.fills != null && message.mentionsMe && !bubbleOwn
                  ? arcade.fills!.mention
                  : bubbleOwn
                  ? arcade.bubbleMine
                  : arcade.bubbleTheirs,
              elevation: 0,
              // Arcade look: a 4px border and a 6px hard shadow; a mention takes
              // the mention colour as its border. A sticker has neither.
              shape: sticker
                  ? const RoundedRectangleBorder()
                  : ArcadeBorder(
                      color: message.mentionsMe
                          ? arcade.mention
                          : arcade.border,
                      width: arcade.lineWidth,
                      shadow: shadow,
                      shadowColor: arcade.shadow,
                      seed: sketchSeed('bubble-${message.id}'),
                      rough: arcade.rough,
                      radius: arcade.radius,
                    ),
              margin: EdgeInsets.fromLTRB(
                bubbleOwn ? 12 : side,
                top,
                bubbleOwn ? side : 12,
                bottom,
              ),
              child: Padding(
                // Filled boxes: no bubble round another's message, so no padding that
                // would set it in from its quote and sender.
                padding:
                    arcade.fills != null &&
                        !bubbleOwn &&
                        !message.mentionsMe
                    ? const EdgeInsets.symmetric(horizontal: 4, vertical: 4)
                    : !arcade.look.boxes.drawsLines && !sticker
                    ? const EdgeInsets.fromLTRB(13, 7, 13, 6)
                    : const EdgeInsets.fromLTRB(10, 6, 10, 5),
                child: IntrinsicWidth(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      content,
                      if (showMeta) ...[
                        const SizedBox(height: 2),
                        plated(_meta(context, sentMs, status)),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    };
    final withReactions = message.reactions.isEmpty || core == null
        ? row
        : Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              row,
              Align(
                alignment: bubbleOwn
                    ? Alignment.centerRight
                    : Alignment.centerLeft,
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(16, 2, 16, 4),
                  child: ReactionStrip(
                    key: ValueKey('reactions-${message.id}'),
                    core: core,
                    reactions: message.reactions,
                    nameOf: reactorName ?? (user) => user.username,
                  ),
                ),
              ),
            ],
          );
    final bubble = DoubleTapToReact(onReact: onReact, child: withReactions);
    final startReply = onReply;
    // Tapping a failed send opens the same sheet: Delete is one tap away.
    final failed = message.outgoing && message.status is SendState_Failed;
    // The long-press sheet is available whenever it has an entry (Reply,
    // Resend, Delete, Report or Block); swipe-to-reply needs onReply.
    final hasSheet =
        startReply != null ||
        onReact != null ||
        onCopy != null ||
        onForward != null ||
        onSave != null ||
        onDelete != null ||
        onReport != null ||
        onBlock != null ||
        onSaveSticker != null ||
        (message.outgoing &&
            (message.body is ChatBody_Image ||
                message.body is ChatBody_Audio ||
                message.body is ChatBody_Video));
    if (startReply == null) {
      return hasSheet
          ? GestureDetector(
              onTap: failed ? () => _sheet(context) : null,
              onLongPress: () => _sheet(context),
              child: bubble,
            )
          : bubble;
    }
    // Swipe right to reply: the row slides, then springs back (it is never
    // dismissed).
    Widget swipe(double threshold) => Dismissible(
      key: ValueKey('swipe-${message.id}'),
      direction: DismissDirection.startToEnd,
      dismissThresholds: {DismissDirection.startToEnd: threshold},
      confirmDismiss: (_) async {
        startReply();
        return false;
      },
      background: Align(
        alignment: Alignment.centerLeft,
        child: Padding(
          padding: const EdgeInsets.only(left: 16),
          child: Icon(Icons.reply, color: scheme.primary),
        ),
      ),
      child: GestureDetector(
        onTap: failed ? () => _sheet(context) : null,
        onLongPress: () => _sheet(context),
        child: bubble,
      ),
    );
    return joined ? _JoinedSwipe(builder: swipe) : swipe(_replySwipe);
  }
}

/// How much of the screen's width a swipe to reply must cover.
const double _replySwipe = 0.12;

/// A swipe over a text in a shared box, which is narrower than the screen: it
/// must go as far as over any other message.
class _JoinedSwipe extends StatefulWidget {
  const _JoinedSwipe({required this.builder});

  /// Builds the swiped row, given the part of its width to cover.
  final Widget Function(double threshold) builder;

  @override
  State<_JoinedSwipe> createState() => _JoinedSwipeState();
}

class _JoinedSwipeState extends State<_JoinedSwipe> {
  double _threshold = _replySwipe;

  void _measure(PointerDownEvent event) {
    final reach = MediaQuery.sizeOf(context).width * _replySwipe;
    setState(
      () => _threshold = (reach / context.size!.width).clamp(_replySwipe, 0.9),
    );
  }

  @override
  Widget build(BuildContext context) =>
      Listener(onPointerDown: _measure, child: widget.builder(_threshold));
}

/// How many texts one box holds at most; a list builds a box whole.
const int maxJoinedTexts = 40;

/// The one box of the texts a person sent in a row (app-ui: One box for texts in
/// a row). Each of the [children] stays a message of its own.
class JoinedTexts extends StatelessWidget {
  const JoinedTexts({
    super.key,
    required this.id,
    required this.own,
    required this.firstInRun,
    required this.lastInRun,
    required this.children,
  });

  /// The first message's id, which the box takes its wobble from.
  final int id;
  final bool own;

  /// Whether the run begins and ends in this box; a picture may lie before or
  /// after it.
  final bool firstInRun;
  final bool lastInRun;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final t = context.arcade;
    final shadow = lastInRun ? bubbleShadow * t.shadowScale : 0.0;
    return Align(
      alignment: own ? Alignment.centerRight : Alignment.centerLeft,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 480),
        child: Card(
          key: ValueKey('joined-$id'),
          color: own ? t.bubbleMine : t.bubbleTheirs,
          elevation: 0,
          shape: ArcadeBorder(
            color: t.border,
            width: t.lineWidth,
            shadow: shadow,
            shadowColor: t.shadow,
            seed: sketchSeed('bubble-$id'),
            rough: t.rough,
            radius: t.radius,
          ),
          margin: EdgeInsets.fromLTRB(
            own ? 12 : 10,
            firstInRun ? 4 : 1,
            own ? 10 : 12,
            lastInRun ? 2 + shadow : 1,
          ),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(0, 4, 0, 3),
            child: IntrinsicWidth(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: children,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Message text: plain when it has neither mentions nor links, else rich with
/// mentions drawn and URLs tappable (app-ui: Links in messages). Owns the
/// links' tap recognizers.
class _MessageText extends StatefulWidget {
  const _MessageText({
    required this.text,
    required this.mentions,
    required this.label,
    required this.onMention,
    required this.me,
    required this.own,
  });

  final String text;
  final List<MentionSpan> mentions;
  final String? Function(MentionTarget target) label;
  final void Function(MentionTarget target)? onMention;
  final UserRef? me;
  final bool own;

  @override
  State<_MessageText> createState() => _MessageTextState();
}

class _MessageTextState extends State<_MessageText> {
  final List<GestureRecognizer> _recognizers = [];

  void _dispose() {
    for (final r in _recognizers) {
      r.dispose();
    }
    _recognizers.clear();
  }

  @override
  void dispose() {
    _dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    _dispose();
    if (widget.mentions.isEmpty && findLinks(widget.text).isEmpty) {
      return Text(widget.text, style: asTyped(context));
    }
    return Text.rich(
      mentionSpans(
        context,
        widget.text,
        widget.mentions,
        label: widget.label,
        onMention: widget.onMention,
        me: widget.me,
        own: widget.own,
        onLink: (url) => showLinkSheet(context, url),
        recognizers: _recognizers,
      ),
      style: asTyped(context),
    );
  }
}

/// [child] turned by [angle] radians (none for 0).
Widget _turned(double angle, Widget child) =>
    angle == 0 ? child : Transform.rotate(angle: angle, child: child);
