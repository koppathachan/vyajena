# game-referee Specification

## Purpose
TBD - created by archiving change game-referee. Update Purpose after archive.
## Requirements
### Requirement: Referee runs as a separated federated service (transport 2b)

The referee MUST run as its own vyajena server instance, federated with the chat
server over a server-federation link, and join a game group homed on another
server as a remote `@peer` member — not as a service co-located on the chat server
(2a). The separation MUST preserve the server-blind invariant: the referee is an
ordinary MLS member reached over the link, never the relay, and no server stores
`@peer` membership in core group-state tables (it lives in additive federation
side tables, ids only).

#### Scenario: Cross-server referee folds a federated game

- **WHEN** a game group is homed on the chat server, its players are local to that
  server, and the referee on its own federated instance is added as a remote
  `@peer` member over the federation link
- **THEN** every `GameEvent` is ordered by the home server and forwarded across the
  link to the referee, which folds them with the shared `games-engine` to the
  identical result and persists it in its own store on its own server

### Requirement: Referee joins a game group as a member

The referee MUST become an ordinary MLS member of a game group through the normal
add-commit flow, holding the group keys as an endpoint, and it never plays. It is a
service account (service-accounts) on its own game server, never a user and never
on the chat server: the device that keeps a chat's hidden game group in sync adds,
over the federation link, the referee its chat server offers
(`GetSelfResponse.referee`), with no user action and no picker. The
client enforces this through existing commit authority: the host (an admin device)
commits the Add, and no server RPC is added.

#### Scenario: Host adds the referee to a game group

- **WHEN** a chat's hidden game group is created and the syncing device commits an
  Add of the offered referee's published KeyPackage to it
- **THEN** the referee processes the Welcome, becomes a member at the current
  epoch, and is shown only as "Referee" in the game's info, never in a list

#### Scenario: Referee never commits a game move

- **WHEN** players send `GameEvent` moves in the group
- **THEN** the referee sends no `GameEvent` and no commit of its own; it only
  receives and folds

### Requirement: Referee folds game events with the shared engine

The referee MUST fold a game group's `GameEvent` log with the shared
`games-engine` crate, producing the same board, turn and result a player computes,
with no rule logic that differs from the device core.

#### Scenario: Spectating referee derives the same result as players

- **WHEN** Alice and Bob play a `GAME_KIND_DOTS_AND_BOXES` game to completion and
  the referee has received every `GameEvent`
- **THEN** the referee's fold yields the same per-player box counts and outcome as
  Alice's and Bob's own folds (the referee is a non-playing member)

### Requirement: Referee persists an authoritative result

The referee MUST write a durable `result` row per player when a game finishes,
recording that player's score and the game outcome, in the referee's own store.
The server stores none of this; the referee is the keeper.

#### Scenario: Finished game is recorded

- **WHEN** a `GAME_KIND_DOTS_AND_BOXES` game between Alice and Bob reaches
  `finished` in the referee's fold
- **THEN** the referee writes one `result(game_id, player, score, outcome)` row for
  Alice and one for Bob, each with the final box count and win/tie/loss outcome

### Requirement: Referee maintains player statistics

The referee MUST update a running `player_stats` leaderboard when a game finishes,
incrementing the finishing players' win, loss or tie tallies for that game kind.

#### Scenario: Leaderboard updates on a win

- **WHEN** a finished game records Alice as the winner and Bob as the loser
- **THEN** the referee increments Alice's `wins` and Bob's `losses` in
  `player_stats` for `GAME_KIND_DOTS_AND_BOXES`

### Requirement: Referee identity persists across restart

The referee MUST load its MLS identity from a file-backed `KeyStore` on the host
(no OS keychain), so that after a process restart it is still the same member of
the same group at the same epoch.

#### Scenario: Referee restarts and is still a member

- **WHEN** the referee process stops and restarts, reopening its `FileKeyStore`
- **THEN** it rejoins no group — it is already a member — and its leaf and epoch in
  the game group are unchanged

### Requirement: Referee score survives restart

The referee MUST retain finished results and stats across a restart, and MUST
re-derive any unfinished game's board by re-folding the persisted `game_events`
log rather than from cached derived state.

#### Scenario: Scores intact after restart

- **WHEN** the referee has recorded a finished game, then restarts
- **THEN** reopening its store returns the same `result` and `player_stats` rows,
  and an unfinished game is re-folded from its event log to the same board

### Requirement: Game groups are a distinct kind

A game group MUST be marked as a distinct kind in its MLS group context by the game
marker extension `0xF0A4`, carried beside the admin (`0xF0A1`) and named-group
(`0xF0A3`) extensions. A game group is therefore a named group that additionally
carries the game marker. The server never reads the marker; since hidden game
groups it knows a game group by its parent link (hidden-game-groups: The chat server
sees which group is a chat's game group), while clients classify it as
`GroupKind::Game`. The referee MUST
only ever fold and score a group whose context carries the game marker, so it never
derives state from a chat group.

#### Scenario: Server sees a linked group, clients see a game group

- **WHEN** a device creates a chat's hidden game group
- **THEN** its group context carries `0xF0A4` beside `0xF0A1` and `0xF0A3`; the
  server stores it with its parent link (the parent's commit authority applies) and
  clients classify it as `GroupKind::Game`

#### Scenario: Referee ignores a non-game group

- **WHEN** the referee is a member of a group whose context lacks the game marker
- **THEN** the referee does not fold or score it; it keeps results only for groups
  whose context carries the game marker

### Requirement: Game-group commit authority follows the named-group rule

A game group MUST use its parent chat's commit authority rule
(hidden-game-groups: Hidden game group commit authority follows its parent): a named
group's or the lobby's admin devices commit Adds (including the referee's) and
Removes, and in a DM's game group either DM user's device may also add the offered
referee. Both the server and every client enforce this. The `GroupKind::Game` variant
maps to `check_game_commit_authority`, which delegates to the parent's rule.

#### Scenario: Only a parent admin adds the referee in a named group's game group

- **WHEN** a non-admin member device of "Weekend" proposes to Add the referee to
  "Weekend"'s game group
- **THEN** the server and the client reject the commit under the parent's rule; only
  an admin device of "Weekend" may Add the referee there

### Requirement: Referee is additive, not authoritative

Play MUST NOT depend on the referee: each client continues to fold the game locally
as the base truth, and a referee that is absent, offline or removed does not block
or alter play. The client enforces that it never waits on the referee.

#### Scenario: Game continues with the referee offline

- **WHEN** the referee is offline while Alice and Bob exchange `GameEvent` moves
- **THEN** Alice and Bob play to completion from their own folds, and the referee
  catches up and records the result when it next comes online

### Requirement: Referee sends only its push key announcement
The referee MUST send no content into a game group other than `RefereeHello`
(game-push: The referee announces its push key): never a `GameEvent`, a commit, a
text, a profile or `GroupSettings`. Its hellos MUST be `silent`. The referee
enforces this.

#### Scenario: Referee named in a game group
- **WHEN** the admin names `ref@game` as the referee of "Room"
- **THEN** the referee sends one `silent` `RefereeHello` there and nothing else

### Requirement: Referee keeps push registrations private
The referee MUST keep push tokens, game push keys, settings and mute bits only in
its own store, with file mode 0600 under its state directory, and MUST NOT log a
token, a key, a room name or a registration's plaintext. It MUST send pushes only
through the notifier's game socket, and MUST hold no push credentials and no route
to the internet. The referee and its deployment enforce this.

#### Scenario: A push is logged
- **WHEN** the referee sends Bob's phone a `YOUR_TURN` push
- **THEN** its log shows a redacted device id, the kind and the outcome, and no
  token, key or room name

