## ADDED Requirements

### Requirement: Pet sharing is opt-in
A user's `Profile` SHALL carry `pet_share`, whether other members may see their
pet's mood. A client SHALL send the coarse band only while the user's choice is on,
send the choice with every pet-carrying `Profile`, and send the band at once when
the choice turns on. A receiver SHALL show and keep another member's band only
while that member's stored choice is on; absent or off means species and name only,
and no dead state. The client enforces this.

#### Scenario: Off by default
- **WHEN** Alice picks a pet and has not turned sharing on
- **THEN** Bob sees her pet's species and name, and no band

#### Scenario: Turning it on and off
- **WHEN** Alice turns sharing on, then off
- **THEN** Bob sees her band after the first and no band after the second

#### Scenario: Older client
- **WHEN** a `Profile` without `pet_share` carries a band
- **THEN** the receiver stores no band
