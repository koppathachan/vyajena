## Why

Two notification defects surfaced in real on-device use, both in the local-notification
path the device builds after it catches up (change `smarter-notifications`):

1. **Received-message notifications never clear until the user sends a message.**
   Opening and reading a conversation advances the read mark (`Client::mark_chat_read`)
   but dismisses none of the OS notifications already posted for it. The only code that
   dismisses a conversation's notifications is the notification **tap** handler
   (`push_platform.clearConversation`). Sending a message happens to clear them only as
   a side effect: the send emits a `CoreEvent` that re-runs the notification pipeline and
   recomputes the unread count to zero. Merely viewing a chat triggers neither path, so a
   stale "3 new in Work" lingers until the user replies.

2. **A game ends silently.** When a La Pipopipette game reaches its terminal state there
   is no "You win / You lose / Tie" moment. The device core builds notification summaries
   from unread-message conversations and admin-events only — there is no game-over branch,
   and a game's moves are `GameEvent`s, not chat messages, so they never raise the unread
   count. No push or local notification is produced. In-app, a finished game only quietly
   becomes an impersonal summary card ("<username> wins"); the local player gets no
   prominent first-person result.

## What Changes

- **Reading a conversation clears its notifications (bug 1).** `Client::mark_chat_read`
  emits a new `Event::ChatRead { chat }`. The app's `NotificationService` dismisses that
  conversation's posted OS notifications on the event — the same `clearConversation` call
  the tap path makes, so one mechanism clears notifications on both iOS and Android,
  whether the chat was opened by tap or by navigation.
- **Game over raises a notification (bug 2, core).** The core's notification summary gains
  a game-over entry for each finished game in which the local user was a player and whose
  result the user has not yet seen. The entry carries only on-device-derived state —
  whether the user **won, lost or tied**, their box count and the top opposing box count,
  and the conversation — never an opponent's name (an opponent is not a sender; the
  no-sender rule holds). It fires once: the app marks it seen after showing it or when the
  user is next in the app, exactly as admin-events already behave. The app renders a
  first-person local notification ("You won in Work (5–3)").
- **Game over shows a first-person result in-app (bug 2, UI).** The finished-game summary
  card and the full-screen board lead with a prominent first-person banner — "You win!",
  "You lost", "It's a tie" — and the local player's score, for a player (a spectator still
  sees the existing impersonal outcome).

No `.proto` or server change. The game-over data is folded on-device from the existing
`GameEvent` log through the `games-engine` result/score computation the app already reads.
The committed `flutter_rust_bridge` bindings are regenerated for the new `CoreEvent`
variant, the `NotificationSummaryView.games` field and the `clear_game_notifications` call.

## Capabilities

### Modified Capabilities
- `local-notifications`: reading a conversation clears its notifications; a finished game
  the local player did not yet see raises a first-person, metadata-only game-over
  notification.
- `app-ui`: a finished game shows a prominent first-person result and score to the local
  player.

## Impact

- **Device core** (`client/`): `Event::ChatRead` emitted by `mark_chat_read`;
  `NotificationSummary` gains `games`; `notification_summary` folds finished games;
  `clear_game_notifications` added; migration `0026_game_notified.sql`.
- **Bridge** (`bridge/`): `CoreEvent::ChatRead`, `NotificationSummaryView.games`
  (`GameNotificationView`, `GameOverOutcomeView`), `Core::clear_game_notifications`;
  `frb_generated.rs` and `app/lib/src/rust/` regenerated.
- **App** (`app/`): `NotificationService` clears a read conversation and surfaces/clears
  game-over notifications; `notification_text` renders game-over lines; `event_label`
  gains the `ChatRead` arm; `game_card` shows the first-person result.
- **Proto, server**: unchanged.
