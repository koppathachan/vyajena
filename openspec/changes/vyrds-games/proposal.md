# vyrds-games

## Why

Vyrds, the owner's English tile word game, is built in its own repository
(`koppathachan/vyrds`): a rules crate, a word list, a referee, and a pure-Dart
game widget. This change brings it into vyajena.

Owner's rule (2026-12-25): **any game in vyajena is a chat-carried game.** A
Vyrds game is played like Pipopipette: its messages travel encrypted in the
chat's hidden game group, and the game referee (`refereed`, behind
`vyajena@game`) takes part as a member. The phone talks to no new server.

Vyrds has hidden tiles. So, unlike Pipopipette, the referee must be the judge:
it holds the bag and every rack, and each player's rack reaches only that
player, sealed, inside the existing game group.

The first version of this change (a separate Vyrds server, a second connection
from the core, a knock for turn alerts, a root secret on the devices) is
dropped. The separate server stays in the Vyrds repository for a standalone
deploy later.

## What Changes

- **No invariant changes.** The core still connects only to the user's own
  server. No new server, no new socket, no change to the notifier or the wake.
- **A new game kind,** `GAME_KIND_VYRDS`. Seats are filled with the existing
  game events (`GameStart`, `GameJoin`, `GameBegin`, a decline).
- **The referee is the judge of a Vyrds game.** It draws the tiles, checks each
  move and scores it. A move counts only once the referee accepts it. For
  Pipopipette the referee stays as it is: additive, never the judge.
- **Sealed messages in the hidden game group**, three new content bodies:
  - `VyrdsDeviceKey`: a device's public key for sealed replies.
  - `VyrdsToReferee`: a move or a sync request, sealed to the referee.
  - `VyrdsFromReferee`: the public table for everyone, and each player's own
    view with their rack, sealed to that player's devices only.
- **Racks are private.** A rack leaves the referee only sealed to devices of the
  player who holds it. The public table carries no rack. A refused move stays
  between the player and the referee.
- **Turn alerts** use the existing sealed game push ("Your turn in Room").
- **Games screen.** The single "Games" switch becomes one switch per game.
  Pipopipette stays on by default. Vyrds is off until the user turns it on,
  after a notice. `Profile.vyrds_on` and `Profile.pipopipette_off` tell other
  members, so the picker offers only those who play.
- **Vyrds stays replaceable.** vyajena carries Vyrds payloads as bytes it does
  not read. The Vyrds crates and the game widget are taken at one git revision,
  so a change in Vyrds needs a new revision in vyajena, not an edit to
  vyajena's code.

### What this change does to existing rules

| Rule today | After this change |
|---|---|
| The referee is additive, never authoritative over play | Unchanged for Pipopipette. For Vyrds the referee is the judge |
| The referee sends only its push key announcement | It also sends `VyrdsFromReferee` |
| A user is in hidden game groups while the "Games" switch is on | While at least one game's switch is on |
| One "Games" switch | One switch per game |

### Open decisions this change resolves or raises

Resolved by the owner on 2026-12-25: Vyrds in vyajena is chat-carried; the
referee holds the racks; racks are delivered as sealed messages in the existing
game group, not in a group per player.

No longer needed inside vyajena: O11 (the core may connect to a Vyrds server),
O12 (the knock), O19 (hosting a Vyrds server on the Pi), and the root secret of
O8.

Raised for the owner (design "Open decisions for the owner"): whether Vyrds
still starts switched off; whether the bridge passes Vyrds bytes untouched;
whether members who do not play may watch the board; whether turning Vyrds off
resigns the user's games.

### Proto files touched

- `proto/vyajena/v1/content.proto`: `GAME_KIND_VYRDS = 2`;
  `Content.vyrds_device_key = 15`, `Content.vyrds_to_referee = 16`,
  `Content.vyrds_from_referee = 17`; `Profile.vyrds_on = 11`,
  `Profile.pipopipette_off = 12`.
- `proto/vyajena/v1/vyrds.proto` (new): `VyrdsDeviceKey`, `VyrdsToReferee`,
  `VyrdsFromReferee`, `VyrdsSealedPart`, and the sealed plaintexts
  `VyrdsRequest` and `VyrdsReply`.
- `proto/vyajena/v1/devices.proto`: `GetSelfResponse.referee_game_kinds = 8`.
- Not in this repository: the Vyrds messages (`vyrds.v1`) inside those bytes.

## Capabilities

### New Capabilities

- `vyrds-games`: Vyrds as a chat-carried game: how it is offered and turned on,
  how seats are filled, the referee as judge, the sealed messages, the privacy
  of racks, alerts, the card and the board, and how the code is pinned.

### Modified Capabilities

- `no-games`: one switch per game on a Games screen.
- `hidden-game-groups`: membership follows "any game on"; the Games screen
  wording.
- `message-content`: the three Vyrds bodies, the game kind, the two profile
  fields.
- `game-referee`: the referee is the judge of Vyrds, sends Vyrds replies and
  keeps Vyrds games private.
- `service-accounts`: a client also reads a `VyrdsFromReferee` from a service
  account, in a game group that names it as referee.

## Impact

- **Proto:** the three files above; `cargo run -p pbgen`.
- **`protocol/`:** new module `vyrds_games` (sizes, labels, the HPKE `info`
  builders, the pure checks).
- **`refereed` / `referee`:** the Vyrds judge, built on the Vyrds referee
  library; a store for Vyrds games; sealing to devices.
- **`client/`:** a `vyrds` feature folder; the device key in the key store; the
  engine step rules; a store migration.
- **`bridge/`, `app/`:** the Games screen, the attach tile, the card, the board
  from `vyrds_ui`.
- **`server/`:** `[game] kinds` in the config, advertised in `GetSelf`. Nothing
  else: the chat server sees silent messages of a game group, as today.
- **`notifier/`, `push/`, the relay, deploy units:** no change.
- **Dependencies:** the Vyrds rules, word list and referee crates (Rust) and
  `vyrds_ui` (Dart), from one git revision: a commit of Vyrds `main` for now.
- **Vyrds repository (owner's steps, tasks 2.2 to 2.4):** offer the referee as a
  library other programs may use; give builds read access.
- **Docs:** `docs/architecture-decisions.md` and the context in
  `openspec/config.yaml` (tasks 11.1 and 11.2).
