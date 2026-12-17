## Context

Release 1.13.0+23 device test (owner, 2026-12-16). See proposal for the list.

## Decisions

### D1: APNs carries a per-device queued count

When the server pings an offline iPhone, it counts that device's undelivered,
non-silent `APPLICATION` entries in unmuted conversations (the same filter as
`has_application_backlog`) and puts the number in a top-level `queued` key.
The allow-list in `payload::is_wake_only` admits `queued` only as a positive
integer, and only in an APNs body. FCM stays a bare data wake: Android
catches up and counts on the device.

```mermaid
sequenceDiagram
  participant S as server
  participant A as APNs
  participant N as NSE (iPhone)
  S->>S: count queued APPLICATION entries for the device
  S->>A: {aps: {alert "New message", mutable-content, sound default}, queued: 3}
  A->>N: didReceive
  N->>N: body = "3 new messages"; sound from App Group key
  N-->>A: show alert
```

The count is what is queued for that device at ping time, not what is unread.
It overstates only if the user read the chats on another device; it is
replaced by the device's own count at the next catch-up.

### D2: The extension's sound comes from its own key

The bug: `wakeSnapshot` is removed when nothing is unread (the usual state
when the app closes), and the NSE changed the sound only inside the
`if saved` branch. The app now writes `notificationSound` (`"arcade"` or
`"default"`) to the App Group on start and on every theme change; the NSE
reads it on every push. Android keeps the same value in its `arcade-sound`
preference, written by the same call instead of by `saveSnapshot`.

### D3: The in-app cue waits for catch-up

There is no "caught up" marker on the stream. The app treats a resume, a
start and a `Connection(Connected)` event as the start of a catch-up. Cues stay
off until the stream has been quiet for `kWakeQuiet` (1.2 s); every message
during the catch-up restarts that timer. A message received after that is
live.

### D4: One unread rule, in the core

`messages.quiet` (migration 0027) marks a received row that never counts:
game join, move, resign and timeout events, and delete tombstones. It is set
when the row is stored; the migration backfills existing rows by decoding
their content once. `unread_in` counts `kind = 'chat' AND outgoing = 0 AND
hidden = 0 AND deleted = 0 AND quiet = 0` after the read mark. `Chat::counts_in_total`
(not muted, not closed) is the one rule for totals; the notification summary
uses it, and the bridge passes it to the app's DM total.

Games count by their state, not by their events (owner, 2026-12-17): every
game event is quiet, including `GameStart` (migration 0028 re-runs the
backfill, since 0027 already ran on the owner's phones with the start card
counting). `Store::games_waiting_in` takes the games with an event stored after
the read mark (`game_events` joined to `messages` on `server_seq`), folds each,
and counts 1 per unfinished game where the user is on turn or can join. The
chat's `unread` is the message count plus that. So a game is one unread while
it waits on the user, opponent moves do not add, a move, end or resign clears
it, and reading the chat clears it until a later event leaves the move with the
user again. Only games touched since the read mark are folded, so the chat list
stays cheap. Sounds are unchanged: the Arcade theme plays the message sounds
for moves, other themes play none.

### D5: Last move from the engine

`games_engine::Game` records the edge and actor of the last valid move.
`Game::from_snapshot` has none, so a device rebuilt from a snapshot shows
no blink until the next move. The bridge exposes `last_move` with `mine`
(whether the local user drew it).

### D6: Picture viewer dismiss

The vertical-drag recognizer was always in the gesture arena, so once zoomed a
mostly vertical pan went to it. Dismiss now reads `onInteractionEnd`: one
finger, fitted size, downward velocity over 700 px/s.

### D7: Resign in the game menu (owner, 2026-12-17)

After a move the owner's thumb went to where a "Done" button would sit and hit
Resign, which sat at the end of the turn row under the board. Resign now lives
in the game screen's app-bar overflow menu, shown only to a player of an active
game, and resigns at once: the owner ruled out a confirm dialog as an
anti-pattern, since moving it out of thumb reach removes the mis-tap. The
starter's Cancel of a waiting game stays where it was: there are no move
controls then.
