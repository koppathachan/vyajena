## Why

Three defects in La Pipopipette's in-chat game card, found in real use:

1. **Some games cannot be resigned.** Two causes:
   - A move sent before the previous own move was accepted (a quick second tap)
     repeats a move number. The fold ignores the repeat, but the store then treated
     the log as incomplete and rebuilt the board from the latest move's snapshot
     alone, dropping every resign or timeout accepted after it. The resign was sent
     and accepted but never applied, on every device.
   - Before play begins, every player saw a "Leave" button, but the rules only let
     the starter end a game that has not begun (it cancels it); an invitee's "Leave"
     did nothing.
2. **A game card cannot be replied to.** The reply lookup refused any game event,
   so replying to a card failed with "no such message".
3. **A finished game's result is buried.** The summary replaced the card at the
   game's start, which may be far up the history; nothing showed at the end of the
   chat where the game finished.

## What Changes

- **The fold keeps a log with a repeated move number authoritative** (only a
  missing number is a gap), and **a board rebuilt from a snapshot folds every event
  accepted after that snapshot**, so a resign or timeout is never lost.
- **Before play begins only the starter is offered "Cancel"**; an invitee sees no
  resign control (there is nothing to resign yet).
- **A game card is a reply target.** Replying to a game's start anchor or its result
  card sends an ordinary text quote naming the game ("Dots and Boxes"), which every
  receiver, old or new, already renders.
- **A finished game re-posts its result card.** The game event that finished the
  game (the terminal move, the deciding resign or timeout) shows as the game's result
  card where it was accepted — at the end of the chat — with the final board, scores
  and result. The card at the game's start stays a slim line naming the outcome, so
  there is one full result card, not two. No new message is sent: every device
  derives the same placement from the same event log.

No proto, server or referee change.

## Capabilities

### Modified Capabilities
- `la-pipopipette`: resign robustness, pre-activation cancel, card replies, and the
  result card at the end of the chat.

## Impact

- **Device core** (`client/`): `store/games.rs` (fold, `game_finished_at`),
  `messaging/mod.rs` (the result card, `MessageBody::Game { result }`),
  `engine/outbox.rs` (emit the result card), `client.rs` (reply to a game card).
- **Bridge**: `ChatBody::Game { result }`; bindings regenerated.
- **App**: `game_card.dart` (result card vs slim start line, starter-only Cancel),
  `message_tile.dart`, `chat_preview.dart` ("Game over").
