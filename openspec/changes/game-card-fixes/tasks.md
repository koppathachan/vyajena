## 1. Contract check

- [x] 1.1 No `.proto`, server or referee change: the reply quotes a game as text and
  the result card is derived from the existing event log.

## 2. Device core

- [x] 2.1 `client/src/store/games.rs`: contiguity over distinct move numbers; the
  snapshot fallback folds every later event; `game_finished_at`.
- [x] 2.2 `client/src/events.rs` + `messaging/mod.rs`: `MessageBody::Game { result }`;
  the finishing event renders as the result card; `Received::GameUpdated` carries it.
- [x] 2.3 `client/src/engine/outbox.rs`: emit the result card as a `Message`, received
  or own.
- [x] 2.4 `client/src/client.rs`: a game card is a reply target, quoted as text.
- [x] 2.5 Tests: `client/tests/client/pipopipette_store.rs`,
  `client/tests/client/pipopipette.rs`.

## 3. Bridge

- [x] 3.1 `ChatBody::Game { result }`; bindings regenerated.

## 4. App

- [x] 4.1 `game_card.dart`: the result card shows the summary; the start anchor stays
  a slim outcome line; before play begins only the starter sees "Cancel".
- [x] 4.2 `message_tile.dart`, `chat_preview.dart` ("Game over").
- [x] 4.3 Widget tests in `app/test/chat/pipopipette_test.dart`.
