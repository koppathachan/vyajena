## ADDED Requirements

### Requirement: Own profile changes build on each other
A device SHALL store each change to its own user's profile (display name, about,
pet, pet sharing, no-games) before sending the `Profile` for it, and SHALL build
each `Profile` it sends from that stored row, so a change made before the server
accepts an earlier one keeps the earlier one's fields. Accepting an own `Profile`
SHALL NOT replace a stored own row. The client enforces this.

#### Scenario: Name then pet, quickly
- **WHEN** Alice sets display name "Ali" and picks a canary before the server
  accepts the name
- **THEN** every other member shows "Ali" with the canary, not a canary without
  the name
