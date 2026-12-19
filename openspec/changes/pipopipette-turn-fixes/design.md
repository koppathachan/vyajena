## Context

The spec already states the rule (la-pipopipette: Making a move and capturing boxes):
"If the edge completes the fourth side of one or two boxes, those boxes SHALL be
claimed by that player and the **same player SHALL move again**". `games-engine`
implements it (`apply_move` does not advance the turn on a capture) and drops an
out-of-turn move. The bug is in what the device folds, not in the rule.

## D1 — The spec's reconstruction rule was wrong

The spec said a device without the prior events "SHALL rebuild and continue the game
from the most recent `GameMove`'s snapshot alone". The most recent move may be one the
fold ignores: a repeated move number (a second tap sent before the first was accepted)
or an out-of-turn move. Its snapshot is the sender's own guess, built on a board that
did not yet hold its first move, and can name the wrong player on turn.

Concrete case (2×2, Alice and Bob): Bob closes a box with move 3, then taps again
before move 3 is accepted. The second tap is a second move 3, from Bob's board before
the box: no capture, so its snapshot says Alice is on turn. A device missing move 1
rebuilt from that snapshot and let Alice move during Bob's extra turn.

Fix in the spec first: a snapshot is trusted only to bridge a gap. The device rebuilds
from the snapshot of the first-accepted move with the lowest move number after the last
missing number, then folds every later event through the engine. A repeat or an
out-of-turn move after the anchor is dropped as in a full replay. If that move has no
snapshot, the next one by (move number, server order) is used.

Rejected: keep "latest by `server_seq`" but skip repeated numbers. That still trusts
an out-of-turn move with a fresh number, and still applies nothing after the anchor
through the rules.

## D2 — One move in flight per game

Every device folds by `server_seq`, so a second move sent before the first is accepted
is either a repeat (dropped) or, after the turn passed, out of turn (dropped). Sending
it is never useful, and it is the only honest source of stale snapshots. The core
refuses a move while an own `GameMove` for the same game is still `sending`. The view
reports `move_sending` and `your_turn` false, so the board is read-only and shows
"Sending…". Accepting the move already emits `GameChanged`; a failed game move now
emits it too, so the board unlocks.

Rejected: draw the pending move optimistically. If the first move then failed, the
second would carry a move number past a gap and a snapshot with an edge that was never
accepted.

## Deploy

App release only. The referee stores finished results and folds full logs; it does not
use snapshot reconstruction. The server is unchanged.
