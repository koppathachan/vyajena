## 1. Contract check (proto-first)

- [ ] 1.1 Confirm no `.proto` change: game-over data is folded on-device from the existing
  `GameEvent` log via `games-engine`; the read signal and game-notified marker are local.
  `buf lint` unaffected.

## 2. Device core — read clears, game-over summary

- [ ] 2.1 `client/src/events.rs`: add `Event::ChatRead { chat: ChatId }`.
- [ ] 2.2 `client/src/client.rs`: `mark_chat_read` emits `Event::ChatRead { chat }`.
- [ ] 2.3 `client/src/store/migrations/0026_game_notified.sql` + register in
  `migrations.rs`: `game_notified(chat, game_id)`.
- [ ] 2.4 `client/src/store/games.rs`: `mark_game_notified`, `game_notified_set` (the
  notified `(chat, game_id)` pairs for a chat).
- [ ] 2.5 `client/src/notification.rs`: add `GameOverOutcome` + `GameNotification`;
  `NotificationSummary.games`; take the folded games in `build`.
- [ ] 2.6 `client/src/client.rs`: `notification_summary` folds each not-yet-notified game in
  every chat, includes finished games the local user played (same mute/closed gate); add
  `clear_game_notifications(&[(ChatId, [u8; 16])])`.
- [ ] 2.7 `client/src/lib.rs`: export `GameNotification`, `GameOverOutcome`.
- [ ] 2.8 `client/src/messaging/mod.rs`: `is_silent_content` leaves the **terminal** game
  move (a `Move` whose snapshot is `finished`) non-silent, so the server wakes the other
  players for the game-over; every other game event stays silent.

## 3. Bridge + regenerated bindings

- [ ] 3.1 `bridge/src/api/types.rs`: `CoreEvent::ChatRead { chat_id }`;
  `GameOverOutcomeView`, `GameNotificationView`; `NotificationSummaryView.games`;
  `GameNotificationRef`.
- [ ] 3.2 `bridge/src/map.rs`: map `Event::ChatRead` and the game-over entries.
- [ ] 3.3 `bridge/src/api/core.rs`: `clear_game_notifications(refs)` forwarding.
- [ ] 3.4 Regenerate committed bindings (`cd app && flutter_rust_bridge_codegen generate`):
  `bridge/src/frb_generated.rs` and `app/lib/src/rust/`.

## 4. App — clear on read, surface game-over

- [ ] 4.1 `app/lib/core/event_label.dart`: add the `CoreEvent_ChatRead` arm.
- [ ] 4.2 `app/lib/push/notification_service.dart`: on `CoreEvent_ChatRead` clear that
  conversation and refresh the snapshot/badge; clear shown game notifications after a wake
  and clear all pending in `_seen` (// spec:
  local-notifications/reading-a-conversation-clears-its-notifications).
- [ ] 4.3 `app/lib/push/notification_text.dart`: render first-person game-over lines
  ("You won in Work (5–3)") (// spec:
  local-notifications/game-over-raises-a-first-person-notification).
- [ ] 4.4 `app/lib/chat/game_card.dart`: first-person result banner + score in the summary
  card and the board screen for a player (// spec:
  app-ui/a-finished-game-shows-a-first-person-result).
- [ ] 4.5 `app/lib/push/notification_service.dart`: a background `CoreEvent_GameChanged` is
  announced like an arrival so a connected device posts the game-over (// spec:
  local-notifications/game-over-raises-a-first-person-notification).
- [ ] 4.6 `app/lib/chat/game_card.dart`: the pinned bar keeps a game that finishes while it
  is mounted as a first-person result chip until the user opens it, instead of dropping it
  (// spec: app-ui/a-finished-game-shows-a-first-person-result).

## 5. Tests

- [ ] 5.1 `client/tests/client/local_notifications.rs`: a finished game the user played
  raises a game-over entry (won/lost), fires once after clear, and a spectator gets none;
  `mark_chat_read` emits `Event::ChatRead` (// spec tags).
- [ ] 5.2 `app/test/push/notifications_test.dart`: a `CoreEvent_ChatRead` clears that
  conversation via the push api; a game-over summary renders a first-person line.
- [ ] 5.3 `app/test/chat/game_groups_test.dart` (or a game-card test): a finished game shows
  "You win"/"You lost" for the local player and the impersonal outcome for a spectator.

## 6. Gates

- [ ] 6.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo test -p client --test connection`.
- [ ] 6.2 `buf lint`, `cd app && flutter analyze`, `cd app && flutter test`.
- [ ] 6.3 `openspec validate game-and-read-notifications --strict`.
