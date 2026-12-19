# Tasks: pipopipette-turn-fixes

Owner report (2026-12-18): a move was possible during the opponent's extra turn.

## 1. Contract check

- [x] 1.1 No `.proto`, server or referee change.

## 2. Device core

- [x] 2.1 `client/src/store/games.rs`: the snapshot fallback anchors after the last
  gap and folds every later event; `own_game_move_sending`.
- [x] 2.2 `client/src/client.rs` + `games/view.rs`: `play_move` refuses while a move is
  sending; `GameView.move_sending`, `your_turn` false while sending.
- [x] 2.3 `client/src/engine/outbox.rs`: a failed game move emits `GameChanged`.
- [x] 2.4 Tests in `client/tests/client/pipopipette_store.rs`:
  - `// spec: la-pipopipette/late-and-re-added-devices-reconstruct-from-a-snapshot`
  - `// spec: la-pipopipette/one-move-in-flight-per-game`

## 3. Bridge

- [x] 3.1 `GameView.move_sending`; bindings regenerated.

## 4. App

- [x] 4.1 `game_card.dart`: "Sending…" and a read-only board while a move is sending.
- [x] 4.2 Widget tests in `app/test/chat/pipopipette_board_test.dart`:
  - `// spec: la-pipopipette/making-a-move-and-capturing-boxes` (the opponent's extra
    turn is read-only)
  - `// spec: la-pipopipette/one-move-in-flight-per-game`
