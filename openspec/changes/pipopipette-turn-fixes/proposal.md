## Why

Owner report (2026-12-18): "I was able to make a move when it was the other
player's turn (after a box was made by them)."

The engine's turn rule is right: a capture keeps the turn, an out-of-turn move is
dropped. Two defects let a device disagree with it:

1. **A rebuilt board trusts a stale snapshot.** A device without a gap-free log
   (re-added, newly linked, or a move still unacknowledged) rebuilt the board from
   the snapshot of the move with the highest `server_seq`, even when the fold
   ignores that move. A repeated move number (a quick second tap) carries a snapshot
   computed on the sender's board before its first move landed, so it can name the
   wrong player on turn. The device then offered the board to the opponent of the
   player who had just captured a box.
2. **A second move can be sent while the first is sending.** After a capture the
   player moves again, so they tap again at once. The first move is not yet in the
   store, so the second gets the same move number and that stale snapshot, and is
   dropped everywhere. This is what produces the snapshot in (1).

## What Changes

- **A snapshot only bridges a gap.** The fallback rebuilds from the first-accepted
  move just after the last missing move number, then folds and validates every later
  event through the engine. A repeated or out-of-turn move's snapshot is never used.
- **One move in flight per game.** While an own move for a game is sending, the core
  refuses another move for it, and the game view marks it `move_sending` with
  `your_turn` false. The board is read-only and says "Sending…". When the move is
  accepted or fails, the board updates.

No proto, server or referee change.

## Capabilities

### Modified Capabilities
- `la-pipopipette`: snapshot reconstruction validates after the gap; one move in
  flight per game.

## Impact

- **Device core** (`client/`): `store/games.rs` (fold anchor, `own_game_move_sending`),
  `client.rs` (`play_move`, `game_state`), `games/view.rs` (`move_sending`),
  `engine/outbox.rs` (a failed game move refreshes the board).
- **Bridge**: `GameView.move_sending`; bindings regenerated.
- **App**: `game_card.dart` ("Sending…", board read-only).
- **Release**: app only. The referee keeps only finished results and does not
  rebuild from snapshots.
