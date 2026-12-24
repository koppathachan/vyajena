## ADDED Requirements

### Requirement: A late link loses no game
A device SHALL keep a game event it receives in a game group it has not linked to a chat
yet, and SHALL show nothing for it. When it links the group, it SHALL move those events, and
the removals recorded for that group, to the chat they belong to, under the same rules as
an event received after the link, and SHALL show the games there. A device that received a
link it could not use SHALL check it again on each connect, with the same checks, without
anything being sent again. The client enforces this.

#### Scenario: The start comes before the link
- **WHEN** Alice's `GameStart` for `#music` is sequenced right after Bob's device was added
  to the channels' game group and right before the admin's `GroupSettings` that links it
- **THEN** Bob's device shows the game in `#music` once it has the link, and he can take
  the open seat

#### Scenario: The link came while the app was too old
- **WHEN** Bob's app ignored the link of the channels' game group, a game was started in
  `#music`, and he updates the app and connects
- **THEN** his device links the group, shows the game in `#music`, and he can play, with
  no new message from anyone

#### Scenario: A moved event breaks a channel rule
- **WHEN** an event kept in the unlinked game group names no channel
- **THEN** it is shown nowhere after the link
