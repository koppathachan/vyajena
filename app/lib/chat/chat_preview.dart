// app-shell: Chats list. The one-line preview of a chat's newest message: its
// text, or a media glyph and a word for an image, a voice message or a video
// (video-messages). Built from the history the core already gives; nothing is
// stored here.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'polaroid.dart' show cardQuote;
import 'report_tile.dart' show isReportText;

/// What a preview row shows: an optional media [icon], then [text].
class ChatPreview {
  const ChatPreview(this.text, {this.icon});

  final String text;
  final IconData? icon;
}

/// The preview of [message]. In a group [from] (the sender's short name) goes
/// in front of someone else's message; a DM passes none.
ChatPreview previewOf(ChatMessage message, {String? from}) {
  final lead = message.ownUser ? 'You: ' : (from == null ? '' : '$from: ');
  return switch (message.body) {
    // A report block is a machine payload (moderation: A report reaches the
    // admin): the list shows a plain line, the message body stays untouched.
    ChatBody_Text(:final text) when isReportText(text) => ChatPreview(
      message.ownUser ? '⚠️ Report sent' : '⚠️ Report received',
    ),
    ChatBody_Text(:final text) => ChatPreview('$lead${_oneLine(text)}'),
    ChatBody_Image(:final image) => ChatPreview(
      '$lead${_caption(image.caption, image.card == null ? 'Photo' : cardQuote)}',
      icon: image.card == null
          ? Icons.image_outlined
          : Icons.filter_frames_outlined,
    ),
    ChatBody_Audio() => ChatPreview(
      '${lead}Voice message',
      icon: Icons.mic_none,
    ),
    ChatBody_Video() => ChatPreview(
      '${lead}Video',
      icon: Icons.videocam_outlined,
    ),
    ChatBody_Deleted() => ChatPreview(
      '${lead}This message was deleted',
      icon: Icons.block,
    ),
    ChatBody_Game(:final result) => ChatPreview(
      result ? '${lead}Game over' : '${lead}Game',
      icon: Icons.grid_4x4_outlined,
    ),
    ChatBody_Unsupported() => ChatPreview('${lead}Unsupported message'),
  };
}

String _oneLine(String text) => text.replaceAll(RegExp(r'\s+'), ' ').trim();

String _caption(String? caption, String otherwise) {
  final line = _oneLine(caption ?? '');
  return line.isEmpty ? otherwise : line;
}
