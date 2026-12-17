## ADDED Requirements

### Requirement: Other members' pets show in lists
The app SHALL show each member's pet as a small indicator — the species sprite in a
resting frame with a tint or badge for the coarse state — next to the member in the
Contacts tab and on chat-list rows, and larger in the member's profile view. The app
SHALL show no indicator for a member with no pet or on a client that predates the
coarse state. The app enforces this, and shows no live animation for another
member's pet.

#### Scenario: Bob sees Alice's hungry canary in Contacts
- **WHEN** Alice's coarse state is `Hungry` and Bob opens the Contacts tab
- **THEN** Bob sees Alice's row with her canary and a hungry tint, not a live animation

#### Scenario: Chat row shows the counterpart's pet
- **WHEN** Bob opens the chat list and has a DM with Alice whose coarse state is `Weak`
- **THEN** the DM row shows Alice's pet indicator in the weak state

#### Scenario: No pet, no indicator
- **WHEN** Carol has not picked a pet yet
- **THEN** Carol's Contacts row and chat rows show no pet indicator
