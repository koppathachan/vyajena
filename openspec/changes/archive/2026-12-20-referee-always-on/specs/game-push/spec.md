## MODIFIED Requirements

### Requirement: Game push needs every member's capability
A client SHALL list capability `0xF0A8` in its leaf, and SHALL send `RefereeHello`
and `SealedToReferee` into a game group whatever its other leaves list: every
device that can connect runs an app that handles them (wire-transport: Minimum app
version is enforced). A client SHALL never show a placeholder for either body. The
client enforces this; the server enforces the minimum.

#### Scenario: A stale leaf in the group
- **WHEN** Dave's long-inactive phone is in a game group with a leaf made from an
  old KeyPackage without `0xF0A8`
- **THEN** the other devices send the hello and their registrations anyway, and
  Dave's phone, which cannot connect until it updates, holds nothing back
