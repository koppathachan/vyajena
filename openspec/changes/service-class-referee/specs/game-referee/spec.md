## MODIFIED Requirements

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
