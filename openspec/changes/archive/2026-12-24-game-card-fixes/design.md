# Design

## D1 — Why a resign could be lost

`fold_game` trusted the full replay only when the stored move numbers were exactly
`0, 1, …, n-1`. `play_move` reads the board from the store, which records an own
event only once the server accepts it, so a second tap before that acceptance sends
the same move number again. The engine already ignores the repeat (the first by
`server_seq` wins, identically on every device), but the contiguity check saw
`[0, 1, 1]` as a broken log and fell back to the latest move's snapshot. That
fallback built the board from the snapshot and ignored everything after it, so a
later resign or timeout was never applied — and the latest snapshot could even be
the ignored repeat's.

Fix, both halves:

- Contiguity is checked over the **distinct** move numbers. A repeat is not a gap.
  Anti-cheat is unchanged: the replay is still the authority whenever no number is
  missing.
- The snapshot fallback folds every stored event with a `server_seq` greater than the
  snapshot's, so a late or re-added device still applies a later resign, timeout or
  move.

Not changed here: refusing a second move while the first is in flight (the board
screen's own concern) — the fold is now correct either way.

## D2 — Pre-activation resign

The engine lets only the starter end a game before it activates (a cancel); a
non-starter's resign then is ignored by every device and by the referee. The engine
rule stays (changing it would split devices from a deployed referee); the app offers
"Cancel" only to the starter and no control to anyone else before play begins.

## D3 — Replying to a game card

The reply quote carries text plus the original's kind. A game card is quoted as
`OriginalKind::TEXT` with the quote "Dots and Boxes": no proto change, and older
receivers render it as an ordinary quote. Only events that render as a card (the
start anchor, the result card) are reply targets; a plain move has no tile and stays
refused.

## D4 — The result card at the end, one card not two

Options:

- **A. Send a new "result" message when a game ends.** Rejected: who sends it, two
  devices racing to send it, and a game that ends by drop-out (no message) — all for
  information every device already holds.
- **B (chosen). Render the finishing event as the result card.** Every game event is
  already a stored chat row (hidden unless it renders); the event whose fold flips
  the board to finished now renders as `MessageBody::Game { result: true }`. Its
  place in the history is its `server_seq`, the same on every device. Only a move
  whose snapshot says finished, a resign or a timeout can be that event, so only
  those few rows are folded to check — moves are not folded on every history read.

With B the start anchor no longer becomes the summary; it stays a slim line that
names the outcome and opens the board, so the full summary appears once, at the
end. The finished-game announcement from `game-and-read-notifications` is a
notification and a banner inside this same card, not a second card, so the two do
not duplicate: the notification summary counts the same rows it did before.

A game ended only by a member's drop-out has no finishing message; it keeps the slim
outcome line at its start, and the board opens from it as before.

An own terminal move shows its result card at once (its snapshot says finished); an
own resign shows it once the server accepts it, when the engine emits the card.
