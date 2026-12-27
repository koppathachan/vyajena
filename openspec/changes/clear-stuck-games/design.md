# Design

## Context

A Vyrds game is dealt by the referee. Once every seat is taken, only a view sealed by the
referee moves the game on, and only a move sealed to the referee ends it. If the referee
was not in the group when the game started, it never reads that game, even when it is
added later: the game has no way forward and had no way out. The same shape exists
elsewhere: an invitation nobody answers, a resignation nobody accepts, a setup that
never ends.

## Goals / Non-Goals

- **Goals:** any game leaves the user's screen by the user's own tap, offline, with nobody
  answering. Games already stuck on phones are cleared by the same tap. Nobody can end a
  game the referee opened except by the rules of play.
- **Non-Goals:** fixing the other features of the audit (D7).

## Decisions

### D1: The cancel is shared, and it is the `GameResign` that exists

| | Shared `GameResign` (chosen) | An answer of the referee | This device only |
|---|---|---|---|
| Works offline, referee gone | yes | no: needs the referee and its update | yes |
| Games already stuck | yes | no: it cannot read who sat down | yes |
| The other players | cleared too, on a new app | cleared | each clears it alone |
| New messages | none | one | none |
| Old apps | ignore it, stay as they are | ignore it | n/a |

After activation the seat rule ignored a `GameResign`. It now records it: the game is
*called off* (`Seats::called_off`). Its phase stays active, because the event alone does
not say whether the referee opened the game.

That the other players see "Game cancelled" follows the existing rules: the starter's
cancel and any Vyrds resignation already end the game for everyone.

### D2: An answer of the referee always beats a cancel

A device shows an active game as cancelled only while it holds **no** answer of the
referee about it, and either its user cancelled it or the game is called off. Reasons:

- A `GameResign` cannot end a game that is being played: every device in play holds an
  answer.
- Two devices agree as soon as both hold an answer. Until then the one without shows
  "Game cancelled", and the referee's next answer corrects it.

"The first of the two in the group's order wins" was rejected: a tablet that was offline
would cancel a running game with a stale tap.

### D3: The race with the first deal

The cancel and the deal can cross. The canceller's device then holds a cancel and an
answer:

- **No move accepted yet (move number 0):** it sends the referee a sealed resignation made
  at move number 0. The user asked to end the game, and it ends for everyone. The
  confirmation says so.
- **Moves were accepted:** the cancel is dropped and the game is live again. If the user
  has turned Vyrds off meanwhile, the device resigns instead: nobody would play the seat.

The referee refuses a resignation made at an old move number (`STALE`), so a resignation
from a cancel can never end a game somebody has moved in.

```mermaid
sequenceDiagram
    participant B as Bob's phone
    participant G as Game group
    participant A as Alice's phone
    participant R as Referee
    B->>B: "Cancel game": cleared at once, also offline
    B->>G: GameResign (when connected)
    G->>A: GameResign
    alt Alice holds no answer of the referee
        A->>A: "Game cancelled"
    else the deal crossed the cancel
        R->>G: VyrdsFromReferee, move number 0
        G->>A: the game is live
        G->>B: the game was opened after all
        B->>R: VyrdsToReferee: resign at move number 0
        R->>G: VyrdsFromReferee: ended for everyone
    end
```

### D4: One way out per game, cleared locally first

`exit_game` serves both games. The core names the one way out (`GameExit`), the app only
words it. The device writes a row in `game_exits`; the bar and the unread count skip a
game with a row. What tells the others is queued as well, and a failure to queue it
(a closed chat, an archived channel) does not stop the clearing.

- **Order:** the `GameResign` is queued before the row is written, so a crash in between
  never clears a game silently.
- **Pipopipette, an open seat:** the game rules ignore a resign from someone who claimed
  an open seat while the game waits. Old apps share that rule, so it stays; the device
  sends the resign again when the game starts with the user in it.
- **Hide:** someone with no seat only hides the game here. Taking a seat later brings it
  back.

### D5: A resignation the referee has not heard is owed

Resigning an opened Vyrds game clears it at once and leaves a debt: the sealed
resignation. The device pays it when it holds the referee's key, once per move number and
key, until the referee says the game has ended. A move waiting for an answer no longer
blocks it. The device keeps asking the referee for the game's state as before, which is
how it learns that the number moved on.

A device whose user turned every game off sends nothing into game groups; this one
message is the exception, as the other players would wait for ever without it. So turning
Vyrds off is never refused.

### D6: "Setting up game…"

The chip gets the cross the failed one had. It deletes the chat's own game events the
server never got. A resignation is not a setup: it does not show the chip and does not
time out with it.

### D7: Audit of what a user cannot clear

Games, fixed by this change:

| State | Way out before | Now |
|---|---|---|
| Vyrds, never opened by the referee | none | Cancel game |
| Vyrds, the referee away or a move waiting | none | Resign |
| Vyrds, a player whose device holds the table but not their tiles | none; the board called them a watcher | Resign on the board, and the board says what it waits for |
| Vyrds on, the referee's key missing | turning off refused | turns off |
| Waiting game, joined player | none (starter only) | Leave game |
| Waiting Pipopipette game, invitee | none | Decline |
| Any game, someone with no seat | none | Hide game |
| Any of these offline | chip stayed until the server answered | chip leaves at once |
| "Setting up game…" | none for up to the timeout | cross |

Other features, found by reading the code, not fixed here (S: under half a day, M: one to
two days):

| State | How the user clears it | Size |
|---|---|---|
| The app cannot open its data | none | M |
| Waiting to be added, "Setting up the lobby…" | none; "Log out" is out of reach | S |
| Actions that need the server, offline | none: they wait with no end | S |
| A DM waiting for the other user's devices | none (block only) | M |
| A closed chat or archived channel in the list | needs the server | M |
| Received media that expired or failed, unreadable messages, report cards | none | M |
| Mute, "All notifications are muted" | needs the server | M |
| "Messages from before this phone joined…" | none with one device | S |
| Out-of-sync banner | none | S |
| Changed-key banner | only by trusting the new key | S |
| "Processing video…", video sticker, sticker batch | none | S each |
| Joining, linking a device, downloads | none | S to M |
| Must-update, removed-device and identity-mismatch screens | none | S each |
| Other chat notices, "Verify yourself" | none | S |

Already fine: a text or media that is sending or failed (delete it), voice recording, link
cards, the update banner, re-add prompts, unread badges, log out.

### D8: The `vyrds-games` spec is corrected in place

`vyrds-games` is not archived, so its requirements are not in the main specs and cannot be
modified by a delta here. Its text said that a `GameResign` after activation is ignored
and that Vyrds stays on without the referee's key. Both sentences now point to
`game-exit`, which holds the rule for all games.

## Risks / Trade-offs

- A player on an old app keeps seeing a game another player cancelled, until they update.
  → Their updated app reads the `GameResign` from its log.
- A device that lost the referee's answers (data restored, app installed again) can show
  "Game cancelled" for a game that is played, when a player cancelled it late. → It asks
  the referee for the state, and the answer corrects it.
- A group with no referee ever again keeps the owed resignation for good. → It costs one
  row and shows nothing.

## Migration Plan

One additive table, created when the app updates. The events of games started before are
folded again with the new rule, so nothing is converted. The app needs no server or
referee update.
