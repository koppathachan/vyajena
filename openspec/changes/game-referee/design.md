## Context

A game in vyajena is an ordered `GameEvent` log; the board, turn and result are
the deterministic fold of that log in `server_seq` order (`client/src/games/`,
`protocol/src/games.rs`). The fold engine is already pure (events → board/turn/
result, no I/O). The score is computed and discarded on every device, so nothing
keeps an authoritative result. The server is deliberately blind and never reads a
game.

The owner wants game mechanics owned by a self-hostable game server. Exploration
(`openspec/changes/games-platform/exploration.md`) concluded the only shape that
does this without breaking the server-blind invariant is a **referee**: a process
that joins the group as an ordinary MLS **member**, so it holds the group keys
legitimately and is an endpoint, not the relay. The referee-loop spike (§11)
proved this viable against today's code. This change builds the minimal referee
(pinned owner defaults 1–6), transport 2a (reuse today's server, no federation).

## Goals / Non-Goals

**Goals:**
- One shared rule source: extract `games::engine` into a crate both the device
  core and the referee depend on, with no logic change.
- A headless referee that joins a game group as a member, folds its events, and
  persists an authoritative `result` + running `player_stats`, surviving restart.
- Referee identity persisted to a file (no OS keychain), reusing `FileKeyStore`.
- Game groups are a distinct kind so a referee is never added to a chat group.

**Non-Goals (deferred):**
- The generic `GameEvent` envelope — now a BREAKING migration (dots-specific
  `GameEvent` merged to `main` #147), not a referee prerequisite; defer to its own
  change after game #2 (exploration G2/G5).
- Bots / AI opponents, anti-cheat, the referee's web UI and public API.
- Moving the game box limits off the chat server's `ServerInfo`.
- Any authoritative role: clients keep folding locally (the referee only adds).

(Transport is **2b**, the owner's decision — D1. Its federation dependency gates
only the referee's connection layer, not this change's other work.)

## Decisions

### D1 — Referee is an MLS member, not a server-side service (Model 2); transport PENDING OWNER
The server-blind invariant forbids the *relay* from seeing plaintext, but a
*member* of the group is supposed to. The referee is a headless device-like
member added to the group through the normal flow. Alternative rejected: a blind
middle relay (Model 1) moves no mechanics and only duplicates ordered delivery.

**Transport: the owner chose 2b.** The referee runs its **own federated vyajena
instance** — its own server is the game group's home / delivery service,
federated with the chat server — NOT 2a (reusing the chat server as the referee's
DS). 2b **depends on `multi-server-instances` + `server-federation`** (being built
in parallel by other sessions). The member shape above and everything else in
this change are transport-agnostic and unchanged; only the referee binary's
transport/connection layer targets 2b and is **BLOCKED-ON-FEDERATION** until that
work lands (tasks 0.1, 5.2).
**Spike result (exploration §11, VIABLE):** a 3rd headless core was MLS-added by
the standard automatic-add commit, decrypted the group's `GameEvent`s and folded
them with the engine *unchanged*; no new server RPC was needed.

### D2 — Referee identity uses the existing `FileKeyStore`
A headless host has no OS keychain. The `KeyStore` trait and a `FileKeyStore`
(`client/src/keystore/file.rs`) already exist for the desktop opt-in case; the
referee uses `FileKeyStore` to persist its MLS identity keys to an encrypted file
on the host. No new trait, the single injection point already exists.
Alternative rejected: a new keystore impl — unnecessary, the file one fits.

### D3 — Extract `games::engine` into a shared crate `games-engine`
The fold is already I/O-free, so lifting it into a workspace crate both the core
and the referee depend on is low-risk and gives one source of truth (G11): client
and referee can never disagree on the rules. `client/src/games/engine` becomes a
re-export so existing call sites are untouched. No rule logic changes (default 6).
Alternative rejected: the referee re-implementing the fold — two sources of truth,
guaranteed drift.

### D4 — Referee-owned SQLite with `result` + `player_stats`
The referee keeps what clients discard. A referee-owned store (separate from any
chat core store) holds `result(game_id, player, score, outcome)` written once per
finished game, and `player_stats(player, kind, wins, losses, ties, rating)` as the
running leaderboard. The event log itself is the core's existing `game_events`
table (the referee is a core member), so the board is still the fold; only the
*derived* result/stats are newly persisted.

### D5 — Game groups are a distinct kind, marked in the group context
A new game-group marker sits beside the existing admin extension (`0xF0A1`) in the
`GroupKind` machinery (`client/src/mls/group.rs`: `ADMIN_EXTENSION_TYPE`,
`NAMED_EXTENSION_TYPE`, `DM_EXTENSION_TYPE`). The referee is only ever added to a
group whose context carries the game marker, so it never joins a chat group and
never sees chat (T1). This is an MLS group-context extension, client-side, not a
wire message — **no proto change expected**; if marking needs a proto field, that
is decided here before any `.proto` edit (proto-first).

**PINNED: a game group's commit authority is the named-group / admin rule.** A
`GroupKind::Game` is governed by `check_named_commit_authority` (the host, an
admin device, commits Adds — including the referee's — and Removes; other devices
only their own leaf). This is settled now so it is not re-litigated later.

**DEFERRED (sequencing, not design): the `GroupKind::Game` variant itself.**
`GroupKind` and the extension-type constants live in `protocol::group_membership`,
and `GroupKind` is matched exhaustively across ~10 server/protocol files including
`check_commit_authority` — a **hard invariant** that the `multi-server-instances`
and `server-federation` sessions are rewriting right now. Adding the variant now
would race an invariant across three branches ("one writer per invariant"). So
the actual variant + its exhaustive-match edits (mapping `Game` to the pinned
named-group rule above, new extension type `0xF0A4` beside `0xF0A1`/`A2`/`A3`, the
`create_game` helper, `GroupKind::from` recognition, capabilities) are a **focused
follow-up that lands ON TOP of the merged `server-federation` branch**, owned by
this change's author and timed with the `server-federation` session so the variant
is added in exactly one place after their `GroupKind` match rewrites settle. Until
then every other part of this change proceeds and touches no shared protocol/server
code.

### D6 — Referee is additive; the client fold is base truth (G10/G13)
Clients continue to fold locally and do not depend on the referee, so a referee
outage degrades gracefully. The referee is a **visible** roster member — MLS
cannot hide a member (roster is in the ratchet tree, G13) — labelled via the game
marker so clients can recognise it; the host must keep it in the roster, because a
removed referee loses key access and can no longer score. The client enforces that
it never blocks play on the referee's presence.

### D7 — Restart durability by re-fold + reload
On restart the referee reopens its `FileKeyStore` identity (still a member at the
same epoch), re-folds each unfinished game from the persisted `game_events` log,
and reopens its score store so finished results/stats are intact. No snapshotting
of derived state beyond the score rows; the log remains the source of truth.

## Changed flows

```mermaid
sequenceDiagram
    participant Admin as Host/Admin
    participant Srv as vyajena server (blind)
    participant Ref as Referee (member)
    Admin->>Srv: create game group (game marker + 0xF0A1)
    Admin->>Srv: Add commit (referee KeyPackage)
    Srv-->>Ref: Welcome / delivery
    Note over Ref: FileKeyStore identity, now a visible member
```

```mermaid
sequenceDiagram
    participant Alice
    participant Srv as vyajena server (blind)
    participant Ref as Referee
    Alice->>Srv: GameEvent{move} (ciphertext)
    Srv-->>Ref: ordered by server_seq (ciphertext)
    Note over Ref: decrypt -> games-engine.fold
    Ref->>Ref: on finish -> write result + player_stats
    Note over Ref: restart -> reopen keystore, re-fold log, reload score store
```

## Risks / Trade-offs

- [Referee sees the game group's content] → keep games in **dedicated** game
  groups (D5) so the referee never sees chat; trust only a self-hosted referee.
- [Referee is a visible member that must stay in the roster] → D6: client fold is
  base truth, so a removed/offline referee loses scoring but never blocks play.
- [Shared-crate extraction could change behaviour] → no logic change; the engine
  is already pure; existing tests must stay green (regression gate).
- [Headless member was never exercised in product, only a spike] → the spike lives
  on branch `claude/spike-referee-loop-2d6807`; port its asserts into `// spec:`
  tests here.
- [Game moves are silent (no wake push)] → a referee that was offline during play
  relies on normal catch-up to fold later; a real referee is always-on. Noted, not
  solved in v1.

## Migration Plan

Additive. New `games-engine` and `referee` crates; `client/src/games/engine`
re-exports the crate (no call-site churn). No schema change to existing tables
(only the referee's own new store). Nothing deploys to the Pi. The
transport-agnostic parts need no proto or server change. The chosen transport is
2b (D1), whose federation path (`multi-server-instances` + `server-federation`) is
built by other sessions; the referee's own-instance + connection work waits on it.
Rollback = drop the two new crates and the game-group marker; the device core and
chat are unaffected.

## Open Questions

- **Transport resolved: 2b (D1).** The referee runs its own federated instance;
  the binary's connection layer is BLOCKED-ON-FEDERATION (`multi-server-instances`
  + `server-federation`, built in parallel). All other work proceeds now.
- Snapshot-size ceiling (exploration G3) — not needed for v1 (dots board is tiny);
  revisit when the generic envelope lands.
- Game-group marker encoding: **SETTLED** — a new extension type `0xF0A4` parallel
  to `NAMED_EXTENSION_TYPE`, with commit authority mapped to the named-group rule
  (D5). The `GroupKind::Game` variant itself lands as a post-federation follow-up
  (D5), single-sourced with `server-federation`.
