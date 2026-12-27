// game-exit: Every game has a way out on this device (change
// `clear-stuck-games`). The one way out the core names for a game, as the app
// offers it in the opened game: the same words and the same call for every
// game. The core clears the game from this device at once, with no connection.
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// What the app says about a game this user gave up before it was over.
const gameLeftText = 'You left this game';

/// The words of the way out [exit], or null when the game needs none.
String? gameExitLabel(GameExitView exit) => switch (exit) {
  GameExitView.none => null,
  GameExitView.cancel => 'Cancel game',
  GameExitView.decline => 'Decline',
  GameExitView.leave => 'Leave game',
  GameExitView.resign => 'Resign',
  GameExitView.hideGame => 'Hide game',
};

/// Asks once before a Vyrds game that everyone joined ends (game-exit: A game
/// the referee never opened can be cancelled; A played game can be left while
/// the referee is away). Returns whether the user went ahead.
Future<bool> confirmGameExit(BuildContext context, GameExitView exit) async {
  final (title, body, keep) = switch (exit) {
    GameExitView.cancel => (
      'Cancel this game?',
      'It ends for everyone in it. If the referee has just opened it, you '
          'resign instead.',
      'Keep game',
    ),
    _ => (
      'Resign this game?',
      'It ends for everyone in it, as soon as the referee knows.',
      'Keep playing',
    ),
  };
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      key: const Key('game-exit-confirm'),
      title: Text(title),
      content: Text(body),
      actions: [
        TextButton(
          key: const Key('game-exit-keep'),
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(keep),
        ),
        FilledButton(
          key: const Key('game-exit-confirm-button'),
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(gameExitLabel(exit)!),
        ),
      ],
    ),
  );
  return confirmed == true;
}

/// Takes the game [gameId] of [chatId] by its way out [exit], after one
/// question with [confirm]. A hidden game's screen closes: nothing on it
/// changes.
Future<void> takeGameExit(
  BuildContext context,
  CoreService core,
  int chatId,
  Uint8List gameId,
  GameExitView exit, {
  bool confirm = false,
}) async {
  final messenger = ScaffoldMessenger.of(context);
  final navigator = Navigator.of(context);
  if (confirm && !await confirmGameExit(context, exit)) return;
  try {
    await core.exitGame(chatId, gameId);
    if (exit == GameExitView.hideGame) await navigator.maybePop();
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
  }
}
