// arcade-sounds: Game moves reuse the message sounds. Another player's move in a
// game whose chat is on screen plays the receive sound, once per move however
// many surfaces (card, pinned bar, board) show the game. The player's own move
// plays the send blip where it is made (GameBoardScreen).
import 'dart:async';
import 'dart:typed_data';

import '../core/core_service.dart';
import 'game_card.dart' show gameHex;
import 'open_chats.dart';

class GameSounds {
  GameSounds({
    required this.core,
    required this.playReceive,
    this.isChatOpen = OpenChats.isOpen,
  });

  final CoreService core;

  /// Plays the receive sound if sounds are on (the Arcade theme).
  final void Function() playReceive;

  /// Whether a chat is on screen now.
  final bool Function(int chatId) isChatOpen;

  /// The last move heard per game, so each move plays once.
  final Map<String, String> _heard = {};
  StreamSubscription<CoreEvent>? _events;

  void start() => _events = core.events.listen(_onEvent);

  Future<void> dispose() async => _events?.cancel();

  void _onEvent(CoreEvent event) {
    if (event is! CoreEvent_GameChanged || !isChatOpen(event.chatId)) return;
    unawaited(_changed(event.chatId, event.gameId));
  }

  Future<void> _changed(int chatId, Uint8List gameId) async {
    final GameView? view;
    try {
      view = await core.gameState(chatId, gameId);
    } on Object {
      return;
    }
    final last = view?.lastMove;
    if (last == null) return;
    final key = '$chatId/${gameHex(gameId)}';
    final move =
        '${last.edge.orientation.name}-${last.edge.row}-${last.edge.col}';
    if (_heard[key] == move) return;
    _heard[key] = move;
    if (!last.yours && isChatOpen(chatId)) playReceive();
  }
}
