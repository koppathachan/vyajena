## ADDED Requirements

### Requirement: Pet sharing is opt-in
The Profile tab SHALL show a switch, "Show my pet to others", off by default. In
Contacts, DM rows and the member profile, a member who shares shows their pet in a
band-tinted ring that animates with the band; a member who does not shows the
species sprite at rest with no ring and no mood. The app enforces this.

#### Scenario: Switch
- **WHEN** Alice turns the switch on
- **THEN** the core is told to share and the switch stays on

#### Scenario: Not shared
- **WHEN** a member's pet has no band
- **THEN** the indicator shows the resting species with no ring and the profile no mood
