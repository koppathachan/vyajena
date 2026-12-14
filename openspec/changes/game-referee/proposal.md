## Why

Game rules, scoring and the score itself live only on player devices today: the
board is the deterministic fold of a `GameEvent` log, and the score is derived
and then discarded. There is no party that *keeps* a result, so there can be no
leaderboard, no server-run opponent, and no authoritative record of a finished
game. The `game-referee` change adds the first long-lived participant that owns
game state — a **referee** — without weakening the server-blind invariant,
because the referee is not the server: it joins the group as an ordinary MLS
**member** (RFC 9420) and therefore legitimately holds the group keys. A
throwaway spike (exploration §11) proved this is viable against today's code with
the fold engine unchanged; this change makes it real.

## What Changes

- **Extract `client/src/games/engine` into a shared crate** (`games-engine`),
  depended on by both the device core and the referee, so the rules exist once
  and the two can never disagree. No rule logic changes (pinned default 6).
- **A referee binary** (`referee/`): a headless, long-lived MLS member that joins
  a game group through the normal add-commit flow, observes `GameEvent`s, folds
  them with `games-engine`, and persists the result. It never plays.
- **A referee-owned SQLite store** with two new tables the device core has no
  equivalent of: `result` (per finished game, per player) and `player_stats`
  (the running leaderboard). Clients derive-and-discard; the referee keeps.
- **A file-backed identity KeyStore for a headless host.** The `KeyStore` trait
  and a `FileKeyStore` already exist (`client/src/keystore/file.rs`); this change
  makes the referee use it to persist its MLS identity across restarts, with no
  OS keychain.
- **A dedicated game-group marker.** Game groups are a distinct kind, marked with
  an MLS group-context extension alongside the existing `0xF0A1` admin extension
  (pinned default 2), so a referee is only ever added to game groups and never to
  chat groups.
- **Restart durability.** The referee re-folds a game from its persisted event
  log and reloads its score store across a process restart.
- **Transport 2b (the owner's decision, now unblocked).** The referee runs its own
  federated vyajena instance and joins a game group as a remote `@peer` member over
  a server-federation link (`multi-server-instances` #149 + `server-federation`
  #148/#151, merged). A two-server in-process e2e proves the cross-server referee
  folds `GameEvent`s to the identical result. The referee-as-member shape is the
  same as a local member; only the referee's connection target and the federated
  add differ.

Explicitly **deferred / not in this change**: the generic `GameEvent` envelope
(opaque `move`/`snapshot` + `game_type`) — it is now a **BREAKING** wire
migration because the dots-specific `GameEvent` already merged to `main` (#147),
it is **not** a referee prerequisite (the spike ran the referee with the engine
unchanged), and exploration G5 defers generalising until game #2. Also deferred:
bots / AI opponents, anti-cheat, the referee's web UI and public API, and moving
the game box limits off the chat server's `ServerInfo` (pinned default 5: minimal
referee v1). Transport is **2b and implemented** — see design.md D1; the referee's
own-instance provisioning + federation-link + systemd deployment reuse the merged
`multi-server-instances` tooling and are owner-run host steps, not code here.

## Capabilities

### New Capabilities
- `game-referee`: a headless MLS group member that observes a game group's
  `GameEvent`s, folds them with the shared engine, and persists an authoritative
  result and running player statistics to its own store, surviving restarts; it
  is a visible roster member added through the normal flow, never an authority
  the clients depend on (client-side fold stays base truth).

### Modified Capabilities
<!-- None. v1 does not change the GameEvent wire (envelope deferred), and the
referee is added within existing admin commit authority, so no membership or
message-content requirement changes. The games::engine extraction is a
structural refactor with no behaviour change. -->

## Impact

- **New crate** `games-engine` (workspace member); `client/src/games/engine`
  becomes a re-export of / thin wrapper over it. The device core, `protocol` and
  any game code depend on the crate instead of the in-core module.
- **New crate/binary** `referee` (workspace member): depends on `games-engine`,
  the MLS/keystore/store pieces it needs as a member, and the generated client
  stubs; links no server code.
- `client/src/keystore/file.rs` (`FileKeyStore`) reused by the referee; the
  `KeyStore` trait is unchanged.
- **MLS group context**: a new game-group extension type next to
  `ADMIN_EXTENSION_TYPE` (`0xF0A1`) in `client/src/mls/group.rs` / the `GroupKind`
  machinery. No change to commit authority or the server.
- **Proto**: none expected in v1. The referee needs no new RPC (spike-proven);
  the game-group marker is an MLS group-context extension, not a wire message. If
  marking a game group turns out to need a proto field, that is called out in
  design.md before any `.proto` edit (proto-first).
- **Resolves** open decisions from the exploration: G1 (referee, not a blind
  relay), G10 (referee additive over the client fold), G11 (dedicated game-group
  type + shared engine crate), G13 (visible labelled member; host keeps it in the
  roster). Applies pinned defaults 1–6 from the owner.
- Does **not** touch the real Pi server, deployment, or production.
