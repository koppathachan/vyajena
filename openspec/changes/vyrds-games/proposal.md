# vyrds-games

## Why

Vyrds, the owner's English tile word game, is built in its own repository
(`koppathachan/vyrds`): a rules crate, a word list, a referee server, a client
crate and a pure-Dart game widget. It has no vyajena code and no OpenMLS. This
change is the last phase: it brings Vyrds into the vyajena app (owner decisions
O9, O11, O12, O16, O18, O19 and O20 of the word-game plan, 2026-12-24).

Vyrds has hidden tiles, so a server must referee it and read the game. That
server is not the user's chat server. A phone that plays Vyrds must therefore
connect to a second server, which today's invariant forbids.

## What Changes

- **Invariant exception (needs the owner's approval of this change).** The core
  may connect to one more server: the Vyrds server its own chat server names in
  `ServerInfo`, and only on a device where the user turned Vyrds on. Dart still
  opens no connection.
- **`ServerInfo`** names the Vyrds server: `vyrds_address` and `vyrds_tls_pin`.
  An empty address means this server does not offer Vyrds.
- **Games screen.** The single "Games" switch on the Profile tab becomes a Games
  screen with one switch per game. Pipopipette stays on by default and behaves as
  today (`Profile.games_off`). Vyrds is off until the user turns it on, after a
  notice in plain words. `Profile.vyrds_on` tells other members who plays Vyrds,
  so the player picker offers only them.
- **Invite card.** A new content kind, `VyrdsInvite`, carries the game id, the
  join secret, the key that encrypts the players' names, and the pin of the
  game's server. It is an ordinary encrypted message of the chat the game was
  started in: a DM, a named group, the lobby or a channel. No hidden game group,
  no referee member, no federation link.
- **Root secret.** A seat is a key made for one game, worked out from a root
  secret and the game id. The core keeps the root secret in the key store. It
  never reaches Dart. It reaches the user's other devices sealed, in a request
  and a grant between the user's own devices (open point for the owner, D7).
- **Knock (turn alerts).** A device gets a random handle from its chat server
  (`Knocks.CreateHandle`) and gives it to its seat. On that seat's turn the Vyrds
  server calls `vyrds.v1.KnockService/Knock` on the chat server's knock socket.
  The chat server wakes the user's devices through the existing notifier with a
  new content-free payload, `GameWakePayload`, whose only text is "Game update".
  The Vyrds server never gets a push token.
- **Code.** `client/` and `bridge/` take the `vyrds-client` crate, and `app/`
  takes the `vyrds_ui` package, both from one git tag of the Vyrds repository.
  vyajena's bridge implements the widget's `GameBackend`.
- **Unchanged:** Pipopipette, the referee, hidden game groups, the sealed game
  push, and the chat's end-to-end encryption.

### Invariants this change touches

| Invariant today | After this change |
|---|---|
| The core connects only to the user's own server (one exception: the link fetch for a card) | Second exception: the one Vyrds server named by `ServerInfo`, only while Vyrds is on on that device |
| A wake push carries only a wake and the one fixed text "New message" | A knock wake carries the one fixed text "Game update" in its place, and no count |
| No wire message exists outside `vyajena.v1` | The core calls `vyrds.v1.GameService`; the chat server serves `vyrds.v1.KnockService`, on its knock socket only |
| The chat server learns nothing of a game push | Unchanged for the referee's game push. New: the chat server learns which of a user's devices hold knock handles, how many, and when each is knocked |

### Open decisions this change resolves or raises

Resolved here, from the plan's open questions: 2 (how the root secret reaches a
user's other devices, proposed in D7), 10 (the knock handle rotates and how a dead
handle is cleaned up, D10) and 6 (non-players do not watch in version 1, D5).

Raised for the owner (design "Open decisions for the owner"): the invariant
exception itself; the "Game update" wake text; how the root secret is shared;
how the chat server authenticates the knock caller; whether the alert reaches
all of a user's devices; whether the lobby may host a Vyrds game.

### Proto files touched

- `proto/vyajena/v1/devices.proto`: `ServerInfo.vyrds_address = 8`,
  `ServerInfo.vyrds_tls_pin = 9`.
- `proto/vyajena/v1/content.proto`: `Content.vyrds_invite = 15`,
  `Content.vyrds_secret_request = 16`, `Content.vyrds_secret_grant = 17`,
  `Profile.vyrds_on = 11`, and the messages `VyrdsInvite`, `VyrdsSecretRequest`,
  `VyrdsSecretGrant`.
- `proto/vyajena/v1/knocks.proto` (new): service `Knocks` with `CreateHandle`
  and `ReleaseHandles`.
- `proto/vyajena/v1/messaging.proto`: `ServerFrame.knocked = 19` and the empty
  message `Knocked`.
- `proto/vyajena/v1/notify.proto`: `SendRequest.game_wake = 4` and the empty
  message `GameWakePayload`.
- Not in this repository: `vyrds.v1` (`game_service.proto`,
  `knock_service.proto`), used through the pinned `vyrds-proto` crate.

## Capabilities

### New Capabilities

- `vyrds-games`: the connection rule and who enforces it, turning Vyrds on and
  off, starting a game, the invite card, joining, what a member without Vyrds
  sees, the refusal of a card from another server, and how the code is pinned.
- `vyrds-root-secret`: where the root secret lives, that it never reaches Dart,
  and how it reaches the user's other devices.
- `vyrds-knock`: knock handles, the knock endpoint and its caller, the wake, the
  alert on the device, cleanup, and what the chat server learns.

### Modified Capabilities

- `no-games`: one switch per game on a Games screen replaces the single switch.
- `hidden-game-groups`: the wording that names the Profile tab's "Games" switch.
- `message-content`: the `VyrdsInvite` body and `Profile.vyrds_on`.
- `wire-transport`: `ServerInfo` names the Vyrds server; the `vyrds.v1`
  exception to "no wire message outside `vyajena.v1`".
- `server-runtime`: the `[vyrds]` and `[knock]` settings.
- `push-notifier`: `GameWakePayload` on `chat.sock`.

## Impact

- **Proto:** the five files above; `cargo run -p pbgen` regenerates the three
  `pb.rs` files.
- **`protocol/`:** new modules `vyrds_games`, `vyrds_root_secret`, `vyrds_knock`
  (limits, labels, the card check, the handle rules).
- **`server/`:** new `knocks` module (the `Knocks` service, the handle table, the
  knock socket), `ServerInfo`, config.
- **`notifier/`, `push/`:** the `GameWakePayload` body and its allow-list.
- **`client/`:** new `vyrds` feature folder; the key store entry; the store
  migration; the engine step rules for cards, the switch and handles.
- **`bridge/`:** the `GameBackend` surface; regenerated bindings.
- **`app/`:** the Games screen, the attach tile, the card, the player picker,
  the game screen from `vyrds_ui`, the Android knock handler.
- **Dependencies:** `vyrds-client` and `vyrds-proto` (Rust, git tag) and
  `vyrds_ui` (Dart, git tag with a path). The tag does not exist yet.
- **Vyrds repository (owner's steps, tasks 2.2 and 2.3):** cut the tag; the knock
  client must be able to call a Unix socket (it cannot today).
- **Deploy:** none in this change's build. The knock socket and the `[vyrds]`
  settings are set up by the owner's private tooling, after a demo sign-off.
- **Docs:** `docs/architecture-decisions.md` and the context in
  `openspec/config.yaml` (tasks 12.1 and 12.2).
