# Design

## Bug 1 — reading a conversation clears its notifications

### Where the gap is
`NotificationService` (`app/lib/push/notification_service.dart`) owns the one call that
dismisses a conversation's posted notifications, `api.clearConversation(chatId)`, and makes
it in exactly one place: `_tapped`, when a notification is tapped. The service listens to
`core.events`, but only reacts to `CoreEvent_Message` (to re-announce background arrivals).
`Client::mark_chat_read` — the single choke point when a chat is viewed — emits nothing, so
the service never learns a chat was read. Sending a message clears the chat's notifications
only incidentally: the send produces events that make the pipeline recompute `unread = 0`.

### Options considered
- **A. Clear from the UI read path.** Have `ChatScreen`/`ChatModel.markRead` call
  `clearConversation` directly. Rejected: the push `PushPlatformApi` is held at the app root
  and is not threaded to chat screens; wiring it through `ChatModel`, `GroupScreen`,
  `DmScreen` and the lobby model to reach a platform concern inverts the layering (the UI
  goes through the core, never the push plugin) and is untestable without a push fake per
  screen.
- **B. Re-render on any `ChatsChanged`.** Reconcile posted notifications against current
  unread whenever the chat list changes. Rejected: `ChatsChanged` carries no chat id and
  fires for many unrelated reasons; the service does not track which chats have posted
  notifications, so it could not target a `clearConversation` without a clear-all-then-repost
  that flickers.
- **C (chosen). A targeted read event.** `mark_chat_read` emits `Event::ChatRead { chat }`;
  the service clears that one conversation on the event.

### Why C
It keeps the established layering — the UI calls the core, the core signals, the
platform-agnostic `NotificationService` reacts — and reuses the exact `clearConversation`
mechanism the tap path uses, so iOS and Android clear identically and a chat opened by
navigation clears the same way one opened by tap does.

### Out of scope: cross-device read convergence
This fix is **single-device**: it dismisses the notifications on the device that read the
chat. It deliberately does **not** sync read state to the user's other devices or to the
server — that is a separate, already-specced-but-unbuilt feature (change
`cross-device-read-state`, 0 tasks done), left untouched here. The owner's reported bug was
one device that kept showing notifications for received messages until it sent one; that is
what `ChatRead` addresses. (A known, unrelated defect — a message from the user's own other
device is stored `outgoing = 0` and so counts as unread — is also out of scope; this change
does not depend on that being correct.) It is unit-testable against the
existing fake core + fake push api. `mark_chat_read` emits the event unconditionally (the
user viewed the chat), so clearing does not depend on whether the read mark actually moved.
After clearing, the service refreshes the saved iOS snapshot and app-icon badge so the
badge count drops immediately rather than only on the next pause.

The new `CoreEvent::ChatRead` variant is matched exhaustively in only two places that must
be updated by hand — the Rust `bridge/src/map.rs` `event()` mapper and the Dart
`event_label.dart` logger — both mechanical.

## Bug 2 — a finished game raises a notification and shows a first-person result

### Making a finished game actually fire a notification
Adding a game-over entry to the summary is not enough on its own: a `GameEvent` is classified
**silent content** (`messaging::is_silent_content`), so the server fires no wake push for a
game move, and `NotificationService` previously reacted only to `CoreEvent::Message`. Two
changes close that gap, with no new wire message:

- **The terminal move is sent non-silent.** `is_silent_content` now returns `false` for the
  one game event that ends the game — a `Move` whose carried board snapshot has
  `finished == true` — so the server wakes the other players for the game-over the same way a
  text message wakes them. Every earlier move stays silent (the existing "a game move must
  not wake an offline player" behaviour is unchanged for non-terminal moves). A resign carries
  no snapshot and cannot be recognised as terminal here, so a resign-ending game relies on the
  connected path below rather than a wake.
- **A connected device announces on `GameChanged`.** `NotificationService` now treats a
  `CoreEvent::GameChanged` that arrives while the app is backgrounded like a message arrival:
  it recomputes the summary and posts any pending game-over. The foreground guard still
  suppresses a post while the app is on screen — there the in-app result moment serves
  instead.

The badge count stays the unread-message total; a game-over is a notification line, not an
unread-message count, so it does not change the numeric badge.

### How the core learns a game finished
A game is its `GameEvent` log, kept per `(chat, game_id)` in `game_events` and folded by the
standalone `games-engine` crate into a `Game`; `Game::is_finished()`, `Game::result()`
(`Winner`/`Tie`/`NoContest`) and `Game::scores()` are the terminal state, winner and box
counts the app already reads through `GameView`. The notification path reuses them unchanged
— no new scoring, no proto, no server round-trip. The finishing move arrives like any other
message (a content-free wake push, then catch-up), so the device already wakes when an
opponent's move ends the game.

### Summary entry
`NotificationSummary` gains `games: Vec<GameNotification>`. Each entry is derived on-device
and metadata-only:
- `outcome`: **Won**, **Lost** or **Tied**, computed relative to the local user
  (`Winner(me)` → Won, `Winner(other)` → Lost, `Tie` containing me → Tied).
- `your_score` and `top_other_score`: the local player's box count and the highest opposing
  box count, for a "(5–3)" line.
- `chat` and the group `name` (for "in Work"), and `game_id` (to open and to clear).

No opponent is named. A game opponent is not a message sender, but naming them would still
put another user's identity in a notification, so first-person framing is kept for parity
with the no-sender rule and to avoid leaking who the user plays with. A spectator (local user
not among the players) and a `NoContest` (cancelled before a move) raise no game-over
notification — there is no win/lose to report.

### Fire exactly once, and not for a game already seen
A finished game is included only until it is marked seen, tracked in a local table
`game_notified(chat, game_id)` (migration `0026`). This mirrors admin-events exactly:
- the app clears the shown games after a background/wake post (`_wake`);
- the app clears all pending games when the user is in the app (`_seen`, run on pause and
  resume).
Because the foreground never posts (the service's foreground guard), a game that finishes
while the user watches it is cleared by the next `_seen` rather than notified. The scan folds
only games not already in `game_notified`; finished games leave the candidate set once seen,
and the live set of unfinished games on a device is small, so the per-call cost is bounded.
The same per-conversation mute / closed / whole-app-mute gate that silences message
notifications silences game-over notifications.

### Clearing API
Admin-events clear by a monotonic id (`clear_admin_events(up_to)`); games have no such id, so
`Client::clear_game_notifications` takes the `(chat, game_id)` pairs from the summary. The
bridge exposes `Core::clear_game_notifications(refs)` over a small `GameNotificationRef`.

### In-app first-person moment
The finished-game summary card (`GameCard._summary`) and the full-screen board
(`GameBoardScreen`) lead with a prominent banner for a player: "You win!", "You lost" or
"It's a tie", plus "You 5 – 3" (the player's boxes vs the top opposing boxes), using the self
user from `core.user`. A spectator keeps the existing impersonal outcome text. This is the
on-screen counterpart of the notification; neither reads message content.
