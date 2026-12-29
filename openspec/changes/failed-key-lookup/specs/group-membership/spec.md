## ADDED Requirements

### Requirement: An unfinished join keeps the invite
A device SHALL use up the one-time KeyPackage a Welcome was made for only in the
transaction that stores the join, or when it refuses the Welcome. A core that stops
after it opened a Welcome and before it joined SHALL be able to join from the same
Welcome when the server delivers it again. The device SHALL join exactly the group state
it checked. This holds for the lobby, named groups and DMs. The client enforces this.

#### Scenario: The app is closed halfway through a join
- **WHEN** Bob's phone has opened the Welcome of a named group and is looking up the
  members' keys when the app is closed
- **THEN** at the next start the server delivers the same Welcome and Bob's phone joins
  from it, with nobody adding it again
