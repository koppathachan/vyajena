## ADDED Requirements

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
