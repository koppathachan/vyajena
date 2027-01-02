## MODIFIED Requirements

### Requirement: Return setting in group info
The app SHALL show "Let paused devices return by themselves" in the info screen of the
lobby and of every named group, as a switch for an admin of that group and as plain text
for other members (self-rejoin: Return setting). A DM SHALL NOT show it.

#### Scenario: Admin turns it off
- **WHEN** the admin of "Weekend" turns the switch off
- **THEN** the admin's phone commits `PausedSet.auto_return` off, and Bob sees the new
  value as text

#### Scenario: Changed offline
- **WHEN** the admin, offline, taps the switch
- **THEN** the app says a connection is needed, the switch keeps its old value, and
  nothing is left waiting
