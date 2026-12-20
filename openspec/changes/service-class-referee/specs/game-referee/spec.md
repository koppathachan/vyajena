## MODIFIED Requirements

### Requirement: Referee joins a game group as a member

The referee MUST become an ordinary MLS member of a game group through the normal
add-commit flow, holding the group keys as an endpoint, and it never plays. It is a
service account (service-accounts) on its own game server, never a user and never
on the chat server: the host adds, over the federation link, the referee its chat
server offers (`GetSelfResponse.referee`), and no picker of users offers it. The
client enforces this through existing commit authority: the host (an admin device)
commits the Add, and no server RPC is added.

#### Scenario: Host adds the referee to a game group

- **WHEN** the admin device taps "Add referee" and commits an Add of the offered
  referee's published KeyPackage to a group whose context carries the game marker
- **THEN** the referee processes the Welcome, becomes a member at the current
  epoch, and appears in that group's member list only as "Referee"

#### Scenario: Referee never commits a game move

- **WHEN** players send `GameEvent` moves in the group
- **THEN** the referee sends no `GameEvent` and no commit of its own; it only
  receives and folds
