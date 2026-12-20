## 1. Minimum app version (server)

- [x] 1.1 `protocol::app_version`: parse, compare, `user-agent` token, metadata name; fast tests (spec: wire-transport/minimum-app-version-is-enforced)
- [x] 1.2 Auth layer and `Authenticate` refuse below the minimum, with the exemptions; startup warning when unset; proto comment; server tests (spec: wire-transport/minimum-app-version-is-enforced, wire-transport/protocol-version-negotiation)

## 2. Core

- [x] 2.1 `ClientConfig::app_version` sent as `user-agent`; `UpdateRequired` error and event; e2e test against a server with a minimum (spec: wire-transport/minimum-app-version-is-enforced)
- [x] 2.2 Drop the `0xF0A9`, `0xF0A8` and `0xF0A7` gates; fast and e2e tests (spec: hidden-game-groups/hidden-game-groups-need-every-member-s-app, game-push/game-push-needs-every-member-s-capability, message-padding/blob-padding-waits-for-every-member-s-app)
- [x] 2.3 No fallback: routing, the start waits for the referee, `GAME_SETUP_TIMEOUT` and retry, old in-chat games void, in-chat game events dropped, backfilled games stay hidden; tests (spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group, la-pipopipette/starting-a-game, no-games/an-opted-out-device-declines-invites)
- [x] 2.4 A non-current lobby leaf rotates at once; weekly rotation keeps the jitter; step test (spec: group-membership/own-leaf-rotation, message-padding/the-own-leaf-lists-the-core-s-current-capabilities)

## 3. Bridge and app

- [x] 3.1 Bridge: app version in, `UpdateRequired` event, game setup state and retry; regenerate bindings
- [x] 3.2 App: update-required shows the blocking screen and stops the core; widget test (spec: app-ui/update-nudge)
- [x] 3.3 App: "Setting up game…" and "Couldn't set up the game" with retry; widget test (spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group)
- [x] 3.4 App: admin tiles up to four per row; widget test (spec: app-shell/contacts-tab)
