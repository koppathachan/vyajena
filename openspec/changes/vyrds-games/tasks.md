# vyrds-games: tasks

Do them in order. Tick a task only when its tests pass. Each test names its
requirement: `// spec: <capability>/<title-slug>`.

## 1. Proto

- [x] 1.1 `content.proto`: add `GAME_KIND_VYRDS = 2`; `Content.vyrds_device_key = 15`,
      `vyrds_to_referee = 16`, `vyrds_from_referee = 17`; `Profile.vyrds_on = 11`,
      `pipopipette_off = 12`. Re-check the field numbers against `main` first.
- [x] 1.2 New `vyrds.proto`: `VyrdsDeviceKey`, `VyrdsToReferee`, `VyrdsFromReferee`,
      `VyrdsSealedPart`, `VyrdsRequest`, `VyrdsReply`. Vyrds payloads are `bytes`.
- [x] 1.3 `devices.proto`: `GetSelfResponse.referee_game_kinds = 8` (`repeated
      uint32`, design D2).
- [x] 1.4 `buf lint`, `buf breaking --against '.git#branch=main'`, `cargo run -p pbgen`;
      commit the generated files with the proto change.

## 2. Owner's steps (before any code that needs them)

- [x] 2.1 Owner decides Q1 to Q4 (design "Open decisions for the owner"); fix the
      specs first if an answer differs from the recommendation.
- [x] 2.2 Vyrds repository: offer the referee (`open`, `join`, `make_move`, `sync`,
      `Table::view`, the store's records) as a library other programs may use,
      with no gRPC service and no TLS in its dependencies. (Vyrds pull request 7:
      `vyrds-referee`.)
- [x] 2.3 Vyrds repository: `vyrds_ui` can build its `GameBackend` on a byte
      channel (view bytes in, move bytes out), if Q2 is yes. (Vyrds pull request
      7: `ByteGameBackend`.)
- [x] 2.4 Vyrds repository: give CI and the build machines read access to the
      repository. (The owner made it public on 2026-12-25. No tag: the owner
      pinned commit `8ae82d32` of Vyrds `main`, design D8.)

## 3. Spikes (throwaway, in `spikes/`; record each result in `design.md`)

- [x] 3.1 S1 (D5): `refereed` drives the Vyrds referee in-process, with one seat key
      per player that it holds itself. (Answered by the build itself, on Vyrds
      `8ae82d32`; no spike folder was kept. Result in design D5.)
- [x] 3.2 S2 (D6): size of `VyrdsFromReferee` late in a four-player game with three
      devices per player; decide on splitting. (About 66 KB on a constructed
      late-game view, more than one message: answers are split. Design D6.)
- [x] 3.3 S3 (D8): the core builds a snapshot and a preview from view bytes on iOS
      and Android; measure the app's growth. (Done 2026-12-26: the run of task
      10.3 passes on an iOS simulator and on an Android emulator, and release
      builds link for both. The whole release 1.17.0 grows the Android app by
      0.7 MB per phone, so Vyrds adds less than that. Design D8.)
- [x] 3.4 S4 (D11): app 1.16 receives a Vyrds `GameEvent` and the three new bodies;
      decide on a minimum app version. (Run 2026-12-26: 1.16 shows a dead game
      card for every Vyrds game, so Vyrds waits for a minimum app version; the
      owner sets it. Design D11.)

## 4. `protocol::vyrds_games` (pure, fast tests)

- [x] 4.1 Sizes, labels, padding and unpadding of a request and a view.
      spec: vyrds-games/moves-go-sealed-to-the-referee
- [x] 4.2 The two HPKE `info` builders; a changed group, game, user, device or
      `key_id` changes the `info`.
      spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
- [x] 4.3 Seat rules for kind Vyrds: a valid start, activation, order of play, the
      events ignored after activation.
      spec: vyrds-games/seats-are-filled-with-the-game-events
- [x] 4.4 Seal and open, to the referee and to a device, in `client::vyrds::seal`
      (design D12); a wrong device, user or game fails to open.
      spec: vyrds-games/a-rack-reaches-only-its-player-s-devices

## 5. Referee (`referee` pure decide first, then `refereed`)

- [x] 5.1 Pure decide: a request and the stored game give what to store, what to
      send and whom to push. Tests: a valid move, a wrong turn, a stale number, a
      repeated request.
      spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
      spec: game-referee/referee-folds-game-events-with-the-shared-engine
- [x] 5.2 Pure: who gets a part. Tests: player, non-player, removed device, a
      user's two devices.
      spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
- [x] 5.3 Pure: the public view has no rack, also at the end of the game.
      spec: vyrds-games/the-public-view-carries-no-rack
- [x] 5.4 Pure: a refusal goes to the sender's devices alone, with no public view;
      an exchange shows a count only.
      spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
- [x] 5.5 Pure: a sync request from a player's device and from a non-player.
      spec: vyrds-games/a-late-device-gets-its-view-by-asking
- [x] 5.6 Device keys: stored per MLS sender, newest wins.
      spec: vyrds-games/a-device-announces-its-vyrds-key
- [x] 5.7 Store: seed, accepted moves, seat keys, device keys, mode 0600; a game
      rebuilt after a restart judges the same; a `result` row at the end; log
      fields hold no tile.
      spec: game-referee/referee-keeps-vyrds-games-private
- [x] 5.8 Pushes after an accepted move; none for a refusal or a sync.
      spec: vyrds-games/vyrds-turns-alert-through-the-game-push
- [x] 5.9 `refereed` wiring: Vyrds games take the judge's path, Pipopipette games
      the existing one; the referee sends only `RefereeHello` and
      `VyrdsFromReferee`. It sends the hello in every game group when the
      server lists Vyrds, with or without game push, and reads its Vyrds inbox
      from the core (`Client::vyrds_inbox`, `send_vyrds_answer`). The rules come
      from `[vyrds]` in `refereed.toml` (the ruleset and the word lists).
      spec: game-referee/referee-is-additive-not-authoritative
      spec: game-referee/referee-sends-only-its-push-key-announcement

## 6. Chat server

- [x] 6.1 `[game] kinds` in the config: unknown kind or `kinds` without `referee`
      refuses to start; `GetSelf` lists the kinds.
      spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it

## 7. Core (`client/`, rules in `client::engine::step`)

- [x] 7.1 Decode and encode the three bodies; accept them only in a hidden game
      group; never a placeholder or an unread count; read a `VyrdsFromReferee`
      from a service account.
      spec: message-content/vyrds-bodies
      spec: service-accounts/clients-accept-only-referee-messages-from-a-service-account
- [x] 7.2 Profile fields: send, receive, adopt on own devices, keep on an older
      client's edit, backfill.
      spec: message-content/per-game-settings-travel-in-the-profile
- [x] 7.3 Switches to profile fields and `games_off`; membership of game groups
      follows `games_off` alone; Pipopipette hidden and declined under
      `pipopipette_off`.
      spec: no-games/a-user-can-turn-games-off
      spec: no-games/each-game-has-its-own-switch
      spec: hidden-game-groups/the-games-switch-is-the-only-consent
- [x] 7.4 The device key: made once, private half in the key store, deleted on
      logout; posted before the first game, after a re-add, after a change.
      spec: vyrds-games/a-device-announces-its-vyrds-key
- [x] 7.5 Seat events of kind Vyrds; decline when Vyrds is off; start only on a
      server whose referee plays Vyrds.
      spec: vyrds-games/seats-are-filled-with-the-game-events
      spec: vyrds-games/only-vyrds-players-are-offered-and-invited
      spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
- [x] 7.6 Sending a move or a sync, sealed; one pending move per turn.
      spec: vyrds-games/moves-go-sealed-to-the-referee
      spec: vyrds-games/the-game-waits-for-the-referee
- [x] 7.7 Taking a `VyrdsFromReferee`: only from the group's referee; drop a public
      view with a rack; open only the own part; ask to sync when no view is held.
      A device whose user holds no seat asks once for the table and ruleset.
      spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
      spec: vyrds-games/the-public-view-carries-no-rack
      spec: vyrds-games/a-late-device-gets-its-view-by-asking
- [x] 7.8 Turning Vyrds off: resign unfinished games, then the profile. A game
      still waiting for players is left with a `GameResign` (the starter
      cancels, a joined invitee leaves). Refused, sending nothing, while a
      played game's referee has not said hello.
      spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
- [x] 7.9 Store migration: Vyrds games, the newest view, pending requests. Logs
      hold ids and sizes only.
      spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
- [x] 7.10 A test scans the sources: Vyrds crates are imported only in
      `client/src/vyrds/` and `refereed`'s Vyrds module; no new connection is
      opened.
      spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
      spec: vyrds-games/vyrds-is-a-chat-carried-game

## 8. Bridge

- [x] 8.1 API in `bridge/src/api/`: the games the server offers, the switches, start
      and join, the game as bytes (own view or public view), a move as bytes, the
      pending state. `bridge::map` round-trip test. Then
      `cd app && flutter_rust_bridge_codegen generate`.
      spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
      spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
- [x] 8.2 A test reads the manifests: one revision for every Vyrds dependency,
      never a branch.
      spec: vyrds-games/the-vyrds-crates-and-the-game-widget-come-from-one-revision

## 9. App (widget tests on the fake core)

- [x] 9.1 Games screen: one row and switch per offered game; no entry without a
      referee.
      spec: no-games/a-user-can-turn-games-off
      spec: hidden-game-groups/games-need-the-server-s-referee
- [x] 9.2 The Vyrds notice; backing out sends nothing; turning off lists the games
      and asks. (The question says how many games are resigned, as the
      Pipopipette one does; it does not name each game.)
      spec: vyrds-games/turning-vyrds-on-shows-the-notice-first
      spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
- [x] 9.3 The "Vyrds" attach tile and the player picker.
      spec: vyrds-games/only-vyrds-players-are-offered-and-invited
- [x] 9.4 The card, the bar chip, the full-screen board from `vyrds_ui`, the
      read-only view for a watcher, "Waiting for the referee", nothing shown with
      Vyrds off. (First built as cards under the pinned bar; task 9.5 moved
      them into the history.)
      spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
      spec: vyrds-games/the-game-waits-for-the-referee

- [x] 9.5 A Vyrds game in the history, like a Pipopipette game (the owner's
      review of the first build): the core gives it a start row and a result
      row; the app draws the slim line and the result card there, moves the
      waiting buttons into the opened game and drops the strip under the bar.
      spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board

- [x] 9.6 The outcome text of the result card and of the start line names the
      player who resigned, from the view's result (the owner's review of the
      second build).
      spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board

- [x] 9.7 One "Game" entry for both games, with a list that says what each is (the
      owner looked for Vyrds under "Game" and did not know the name); the Games
      screen and the player picker say it too.
      spec: vyrds-games/one-game-entry

## 10. Full-path tests (real chat server and real `refereed`, in temp folders)

- [x] 10.1 Alice and Bob play a game to its end; Carol, a member with no seat,
      receives every message and opens neither rack.
      spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
- [x] 10.2 Bob's second device joins mid-game and gets his rack by sync; `refereed`
      restarts mid-game and the game goes on.
      spec: vyrds-games/a-late-device-gets-its-view-by-asking
- [x] 10.3 `app/integration_test/`: turn Vyrds on, start a game, play one move.
      `run.sh <device> vyrds` starts the chat server, a game server, the link
      and `refereed`; the host peer is `bridge/tests/app_peer_vyrds.rs`.
      spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board

## 11. Docs and invariants

- [x] 11.1 `docs/architecture-decisions.md`: the referee is the judge of Vyrds; the
      sealed-parts diagram; what is not hidden.
- [x] 11.2 `openspec/config.yaml` context: the referee line ("additive, never
      authoritative") gains the Vyrds exception.
- [x] 11.3 README: `[game] kinds`; how to run a local game with a local `refereed`.

## 12. Done

- [x] 12.1 `cargo nextest run --workspace`, clippy, `cargo fmt --check`, `buf lint`,
      `flutter analyze`, `flutter test`, `openspec validate vyrds-games --strict`.
- [x] 12.2 Demo on local servers to the owner; deploy only after the owner's
      sign-off, by the owner. (Demo signed off by the owner 2026-12-26.)
