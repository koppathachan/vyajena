## ADDED Requirements

### Requirement: No-games setting travels in the profile
A user's `Profile` SHALL carry `games_off` (`optional bool`, field 10): true means
the user does not play games (no-games: A user can turn games off). Clients SHALL
apply it only to the user whose device sent the `Profile`. A `Profile` without the
field SHALL leave the stored value alone, and absent means false. A device SHALL
adopt its own user's value from the newest received `Profile` (by `Content.sent_at`)
sent by another device of that user. A device sending a `Profile` SHALL include
the user's current value once one is set. The client enforces this.

#### Scenario: Bob's tablet follows his phone
- **WHEN** Bob's phone sends a `Profile` with `games_off = true` to the lobby
- **THEN** Bob's tablet adopts games off, and every other member's device records
  Bob as having games off

#### Scenario: An older client's edit keeps the setting
- **WHEN** Bob's old tablet, which knows no `games_off`, sends a `Profile` that
  changes only his display name
- **THEN** every updated device keeps Bob's `games_off = true`

#### Scenario: Only Bob sets Bob's setting
- **WHEN** Carol's device sends a `Profile` with `games_off = true`
- **THEN** clients record games off for Carol only, never for Bob
