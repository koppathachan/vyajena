## 1. Proto

- [ ] 1.1 `devices.proto`: add `string vyrds_address = 8` and `bytes vyrds_tls_pin = 9` to `ServerInfo`, with their spec comments (spec: wire-transport/serverinfo-names-the-vyrds-server)
- [ ] 1.2 `content.proto`: add `VyrdsInvite` and `Content.vyrds_invite = 15`; add `optional bool vyrds_on = 11` to `Profile`. Check first that no merged change took these numbers (spec: message-content/vyrds-invite-card, message-content/vyrds-setting-travels-in-the-profile)
- [ ] 1.3 `content.proto`: add `VyrdsSecretRequest`, `VyrdsSecretGrant`, `Content.vyrds_secret_request = 16` and `Content.vyrds_secret_grant = 17`. Skip if the owner chose "no sharing" (design Q3) (spec: message-content/vyrds-secret-bodies-are-silent-and-for-own-devices)
- [ ] 1.4 New `knocks.proto`: service `Knocks` with `CreateHandle` and `ReleaseHandles` and their messages (spec: vyrds-knock/a-device-gets-a-knock-handle-from-its-chat-server)
- [ ] 1.5 `messaging.proto`: add the empty message `Knocked` and `ServerFrame.knocked = 19` (spec: vyrds-knock/a-knock-wakes-the-users-devices-that-hold-handles)
- [ ] 1.6 `notify.proto`: add the empty message `GameWakePayload` and `SendRequest.game_wake = 4`. Skip if the owner chose the usual wake (design Q2) (spec: push-notifier/one-send-call-over-local-sockets)
- [ ] 1.7 `buf lint`, `buf breaking --against '.git#branch=main'`, `cargo run -p pbgen`; commit the three `pb.rs` files with the proto change

## 2. Owner's steps (before any code that needs them)

- [ ] 2.1 Owner: approve the invariant exception and decide Q1 to Q7 of `design.md`; record each answer under its decision in `design.md`
- [ ] 2.2 Owner, in the Vyrds repository: let the knock client call a Unix socket (design D9; skip if Q4 is the loopback port), then cut one tag on `main`
- [ ] 2.3 Owner: give CI and the build machines read access to the private Vyrds repository

## 3. Spikes (throwaway, in `spikes/`, deleted once the result is in `design.md`)

- [ ] 3.1 S1, dependency fit: `client/` and `bridge/` build for iOS and Android with `vyrds-client` and `vyrds-proto` at the tag; list duplicated crates; measure the app's growth; record under D2
- [ ] 3.2 S2, pinned transport: a `vyrds_client::Transport` on the core's pin-checking TLS connector plays one full game against a local `vyrds-server`; record under D2
- [ ] 3.3 S3, knock socket: in a Linux container with systemd, the chat server serves a knock socket handed over by a socket unit beside its public listener; a caller in the socket's group gets through and one outside does not; record under D9
- [ ] 3.4 S4, the wake on real phones: a "Game update" alert with no other key on a locked iPhone; a data push with only `v` on an Android phone with the app closed, with the core reaching a local Vyrds server in time; record under D11

## 4. Rules in `protocol/` (fast tests, no server)

- [ ] 4.1 `protocol::vyrds_games`: the card's sizes and `check_card` with its six results in order; one fast test per result and one for the order (spec: vyrds-games/a-card-is-checked-before-anything-is-sent)
- [ ] 4.2 `protocol::vyrds_knock`: `KNOCK_HANDLE_BYTES`, `KNOCK_HANDLE_LIFETIME`, `KNOCK_HANDLE_RENEW_AFTER`, `KNOCK_WAKE_MIN_INTERVAL`, `MAX_KNOCK_HANDLES_PER_USER`, and the pure checks "expired at", "renew due at", "wake due at"; fast tests at each boundary (spec: vyrds-knock/handles-expire-and-are-capped, vyrds-knock/knock-wakes-are-limited-per-device)
- [ ] 4.3 `protocol::vyrds_root_secret`: `VYRDS_SECRET_HPKE_INFO`, the request id length, the `info` builder that binds user, device and request id; fast tests that a changed user, device or request id gives another `info` (spec: vyrds-root-secret/the-root-secret-reaches-the-users-other-devices-sealed)
- [ ] 4.4 `protocol::push_notifier`: the knock collapse id and the FCM key `v` (spec: vyrds-knock/the-knock-wake-carries-nothing)

## 5. Notifier and `push`

- [ ] 5.1 `push`: the `GameWake` payload and its APNs and FCM bodies with their allow-lists; fast tests of both bodies, byte for byte (spec: push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list)
- [ ] 5.2 `notifier`: accept `GameWakePayload` on `chat.sock`, refuse it on `game.sock`; the chat wake's bytes unchanged (spec: push-notifier/the-callers-socket-decides-what-it-may-send, push-notifier/one-send-call-over-local-sockets)

## 6. Server

- [ ] 6.1 Config: `[vyrds] address`, `tls_pin` and `[knock] socket`; each refusal as a fast test of config parsing; the startup log (spec: server-runtime/vyrds-and-knock-settings)
- [ ] 6.2 `ServerInfo` carries the Vyrds address and pin (spec: wire-transport/serverinfo-names-the-vyrds-server)
- [ ] 6.3 Store: the knock handle table and its migration: handle, user, device, creation time (spec: vyrds-knock/a-device-gets-a-knock-handle-from-its-chat-server)
- [ ] 6.4 `server::knocks::decision` (pure): for a handle and the table, the devices to wake and how (frame, push, nothing); the app mute; the per-device floor with one held wake; expiry; the cap's eviction; the one answer for every handle. Fast tests for each rule (spec: vyrds-knock/a-knock-wakes-the-users-devices-that-hold-handles, vyrds-knock/knock-wakes-are-limited-per-device, vyrds-knock/handles-expire-and-are-capped, vyrds-knock/a-knock-tells-the-caller-nothing)
- [ ] 6.5 `Knocks` service: `CreateHandle` and `ReleaseHandles` over the decision module (spec: vyrds-knock/a-device-gets-a-knock-handle-from-its-chat-server)
- [ ] 6.6 The knock socket: serve `vyrds.v1.KnockService` from `vyrds-proto` on the handed listener or the configured path, and on nothing else; `UNIMPLEMENTED` on the public listener (spec: vyrds-knock/the-knock-endpoint-is-a-local-socket, wire-transport/protobuf-contract-is-the-source-of-truth)
- [ ] 6.7 Wake: `ServerFrame{knocked}` to an open stream, `Notifier.Send{GameWakePayload}` otherwise; a failed send is dropped; nothing is queued (spec: vyrds-knock/a-knock-wakes-the-users-devices-that-hold-handles, vyrds-knock/knock-wakes-are-limited-per-device)
- [ ] 6.8 Cleanup: the sweep deletes expired handles; a revoked device, a removed user and a deleted account lose theirs (spec: vyrds-knock/handles-expire-and-are-capped)
- [ ] 6.9 Logs: a handled knock logs the device id and the outcome, never handle bytes; a test reads the log (spec: vyrds-knock/the-chat-server-learns-only-handles-and-knocks)

## 7. Core (`client/`)

- [ ] 7.1 Add `vyrds-client` and `vyrds-proto` at the tag; new feature folder `client/src/vyrds/`; a test scans `client/src` so that only that folder names the Vyrds client (spec: vyrds-games/the-vyrds-client-and-the-game-widget-come-from-one-tag)
- [ ] 7.2 `client::engine::step` (pure): the gate. Given the device's switch, `ServerInfo` and a wanted Vyrds call, allow or refuse; fast tests for off, on, not offered and a short pin (spec: vyrds-games/the-core-contacts-the-vyrds-server-only-while-vyrds-is-on, vyrds-games/vyrds-is-offered-only-when-the-server-names-a-vyrds-server)
- [ ] 7.3 The pinned transport from S2; the address and pin come only from `ServerInfo`; no vyajena token, id or user agent on a Vyrds request, checked by a fast test on a recording transport (spec: vyrds-games/the-vyrds-server-is-the-one-the-chat-server-names, vyrds-games/nothing-of-vyajena-reaches-the-vyrds-server)
- [ ] 7.4 Key store entry for the root secret; make it on first turn-on; delete it at logout (spec: vyrds-root-secret/the-root-secret-lives-only-in-the-key-store, vyrds-root-secret/a-seat-key-is-made-for-one-game)
- [ ] 7.5 Store migration: the device's Vyrds switch, `vyrds_on` per user, the games table (card secrets, chat, seat, last snapshot, handle and its time). Number it after the newest migration on `main` (spec: vyrds-games/the-game-state-stays-in-the-core)
- [ ] 7.6 `Profile.vyrds_on`: encode, decode, merge (absent keeps; never turns the own device on), backfill to a new device; fast tests of the merge (spec: message-content/vyrds-setting-travels-in-the-profile, vyrds-games/vyrds-is-turned-on-per-device, no-games/each-game-has-its-own-switch)
- [ ] 7.7 `client::engine::step` (pure): turning on (make the secret, or ask for it) and turning off (list, resign, release, profile, "turn off anyway"); fast tests for each branch (spec: vyrds-games/turning-vyrds-on-shows-the-notice-first, vyrds-games/turning-vyrds-off-resigns-unfinished-games)
- [ ] 7.8 `client::engine::step` (pure): the secret's request and grant. Whom to grant, which grant to accept, which of two secrets to keep, "start fresh"; fast tests for own device, another user, an unasked grant, older and newer secret (spec: vyrds-root-secret/only-the-users-own-devices-grant-and-accept, vyrds-root-secret/a-device-can-start-fresh-when-no-other-device-answers)
- [ ] 7.9 Seal and open the grant with HPKE; send both bodies `silent` to the lobby; drop them from every list and count (spec: vyrds-root-secret/the-root-secret-reaches-the-users-other-devices-sealed, message-content/vyrds-secret-bodies-are-silent-and-for-own-devices)
- [ ] 7.10 Start a game: `CreateGame`, `JoinGame`, then the `VyrdsInvite` into the chat, with the channel id in a channel; no group call (spec: vyrds-games/the-starter-opens-the-game-and-then-posts-the-card, message-content/vyrds-invite-card)
- [ ] 7.11 Receive a card: run `check_card`; on `Play` join with the seat key and the sealed display name; keep the result for the app (spec: vyrds-games/a-card-is-checked-before-anything-is-sent, vyrds-games/an-invited-device-joins-with-its-seat-key)
- [ ] 7.12 Sync and watch: sync when asked by the app, on return to the front and on a knock; a `WatchGame` stream only while a board is open (spec: vyrds-games/the-card-shows-the-game-and-opens-the-board)
- [ ] 7.13 `client::engine::step` (pure): handles. When to ask, register, renew, clear and release, one per game; fast tests for each row of design D10 (spec: vyrds-knock/one-handle-per-game, vyrds-knock/handles-are-released-when-they-are-no-longer-needed)
- [ ] 7.14 On `ServerFrame{knocked}` or a knock push: sync, then one "your turn" notice per game and move number; nothing while Vyrds is off (spec: vyrds-knock/a-woken-device-syncs-and-alerts-by-itself)
- [ ] 7.15 `games_off` rules name `GameEvent` games only; a fast test that a Vyrds card is shown with `games_off = true` (spec: no-games/games-are-hidden-from-an-opted-out-user, no-games/each-game-has-its-own-switch, hidden-game-groups/the-games-switch-is-the-only-consent)

## 8. Bridge

- [ ] 8.1 `bridge::map` (pure): snapshot, preview, refusal, move result and the card's six states to plain Dart-facing types; fast tests for each kind (spec: vyrds-games/the-card-shows-the-game-and-opens-the-board)
- [ ] 8.2 Thin calls in `bridge/src/api/`: the Vyrds switch and its notice state, the waiting and "start fresh" states, unfinished games, start a game, card state, snapshot stream, preview, place, exchange, pass, resign, `user_vyrds_on(user)`; none takes or returns a secret, a key, an address or a pin, checked by a test that reads the API (spec: vyrds-root-secret/the-root-secret-never-reaches-dart, vyrds-games/the-game-state-stays-in-the-core, vyrds-games/the-vyrds-server-is-the-one-the-chat-server-names)
- [ ] 8.3 `cd app && flutter_rust_bridge_codegen generate`; commit the bindings with the change

## 9. App

- [ ] 9.1 Add `vyrds_ui` as a git dependency with the path `flutter/vyrds_ui` at the same tag; the test that reads the manifests and compares the tags, with its paths declared in `.github/scripts/ci-changes.sh` (spec: vyrds-games/the-vyrds-client-and-the-game-widget-come-from-one-tag)
- [ ] 9.2 The Games screen, reached from the Profile tab: one row per offered game; the Pipopipette row is today's switch moved, with its confirmations unchanged; no Games entry when the server offers neither (spec: no-games/a-user-can-turn-games-off, no-games/each-game-has-its-own-switch, hidden-game-groups/games-need-the-servers-referee)
- [ ] 9.3 The Vyrds row: the notice, "On on another device", "Waiting for your other device", "Start fresh on this device", and turning off with the list of games and "Turn off anyway"; widget tests on the fake core (spec: vyrds-games/turning-vyrds-on-shows-the-notice-first, vyrds-games/vyrds-is-turned-on-per-device, vyrds-games/turning-vyrds-off-resigns-unfinished-games, vyrds-root-secret/a-device-can-start-fresh-when-no-other-device-answers)
- [ ] 9.4 The "Vyrds" tile in the attachment sheet and the player picker, in a DM, a named group, the lobby and a channel; greyed with the reason in a DM (spec: vyrds-games/a-vyrds-game-starts-from-the-attachment-sheet)
- [ ] 9.5 The card in its six states, and the live card with names, scores, turn and result (spec: vyrds-games/a-card-is-checked-before-anything-is-sent, vyrds-games/the-card-shows-the-game-and-opens-the-board)
- [ ] 9.6 A Dart `GameBackend` over the bridge in `app/lib/vyrds/`; the full-screen game from `vyrds_ui` (spec: vyrds-games/the-card-shows-the-game-and-opens-the-board)
- [ ] 9.7 Knock on the device: Android handles a data push with only `v` and posts "Your turn in Vyrds" on the Games channel; the iOS extension is left as it is, with a test that a push without `queued`, `k` and `e` keeps its text; the tap opens the right chat (spec: vyrds-knock/a-woken-device-syncs-and-alerts-by-itself)

## 10. Full-path tests (one per flow)

- [ ] 10.1 `client/tests/`: Alice and Bob, each with a real chat server and a real `vyrds-server` in temp folders, play a game from a DM to its end; a third member with Vyrds off contacts nobody (spec: vyrds-games/the-starter-opens-the-game-and-then-posts-the-card, vyrds-games/the-core-contacts-the-vyrds-server-only-while-vyrds-is-on)
- [ ] 10.2 `client/tests/`: Bob's second device gets the root secret through the lobby while the first is offline in between, and holds the same seat (spec: vyrds-root-secret/the-root-secret-reaches-the-users-other-devices-sealed, vyrds-games/an-invited-device-joins-with-its-seat-key)
- [ ] 10.3 `server/tests/`: a real `vyrds-server` knocks through the socket; a recording notifier sees one `GameWakePayload` for the offline device and none for a device with an open stream, which gets the frame (spec: vyrds-knock/a-knock-wakes-the-users-devices-that-hold-handles, vyrds-knock/the-chat-server-learns-only-handles-and-knocks)
- [ ] 10.4 `app/integration_test/`: on a simulator, turn Vyrds on, start a game with the host-side peer and play one move each

## 11. Demo (no deploy)

- [ ] 11.1 Run a local chat server (a temp config, never `server/local.toml`), a local `vyrds-server` and two simulators; show the owner the Games screen, a game from a DM and from a channel, a card on a phone with Vyrds off, and a turn alert; get the sign-off before anything is deployed

## 12. Docs and invariants

- [ ] 12.1 `docs/architecture-decisions.md`: a "Vyrds" section with the two flows of `design.md` as Mermaid diagrams, the table of what each side learns, the operator limit of D12, and the changed lines under "What a push provider sees"; move the decided questions out of "Open decisions"
- [ ] 12.2 `openspec/config.yaml` context: the second exception to "the core connects only to the user's own server"; the "Game update" knock wake beside the content-free wake; the `vyrds.v1` exception to the proto rule; the knock handle as owner-approved metadata on the chat server; each with the change name and the date of the owner's approval
- [ ] 12.3 `CLAUDE.md` and `README.md`: the Vyrds dependency and its tag, the access the build needs, and how to run a local Vyrds server for the app

## 13. Done

- [ ] 13.1 `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, `buf lint`, `flutter analyze`, `flutter test` and `openspec validate vyrds-games --strict` all pass; no code is left under `spikes/`
