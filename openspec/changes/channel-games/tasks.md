# Tasks: channel-games

Start after `channels-tab-and-cards` merges.

## 1. Contract and rules
- [ ] 1.1 Proto: `GetSelfResponse.channel_games`; `game_groups.proto` comments; `cargo run -p pbgen`.
- [ ] 1.2 `protocol::hidden_game_groups::check_create` allows the channels group for its
  admins; fast tests `// spec: hidden-game-groups/each-chat-has-at-most-one-hidden-game-group`.
- [ ] 1.3 Update the channels and game-group invariants in `openspec/config.yaml` and
  `docs/architecture-decisions.md`.

## 2. Server
- [ ] 2.1 Create and commit checks with the channels group as parent; `channel_games` in
  `GetSelf`; one full-path test.

## 3. Device core
- [ ] 3.1 Parent rule, create, request, link and sync for the channels group.
- [ ] 3.2 Send with `Content.channel_id`; file received events by it; drop malformed ones.
  Tests `// spec: channels/games-in-a-channel`.
- [ ] 3.3 Open seats only, on start and on receive.
  Tests `// spec: channels/channel-games-have-open-seats-only`.
- [ ] 3.4 Start and seat claim join. Tests `// spec: channels/playing-joins-the-channel`.
- [ ] 3.5 Leave resigns. Tests `// spec: channels/leaving-a-channel-resigns-its-games`.
- [ ] 3.6 Archive voids; removals filed per channel; migration (next free number).
  Tests `// spec: channels/archiving-a-channel-voids-its-unfinished-games`.
- [ ] 3.7 Check the referee's core with a channel game, end to end.

## 4. App
- [ ] 4.1 Bridge: `channel_games`; regenerate the bindings.
- [ ] 4.2 "Game" item in a channel; dialog without people; leave confirmation; cards and
  pinned bar; widget tests.

## 5. Checks
- [ ] 5.1 nextest, clippy, fmt, `buf lint`, `buf breaking`, flutter analyze and test,
  `openspec validate --strict`.
