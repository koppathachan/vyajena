## ADDED Requirements

### Requirement: A sticker does not open on a tap
A tap on a downloaded still sticker SHALL NOT open it, so that a double tap reacts to
its message. This is the exception to the full-screen viewer for loaded images. The
long-press menu of such a message SHALL offer "View full screen", which opens that
viewer. A tap on a sticker not yet downloaded SHALL download it. The app enforces this.

#### Scenario: Double tap on a sticker
- **WHEN** Alice double-taps Bob's downloaded sticker
- **THEN** the heart shows under it and nothing opens

#### Scenario: Full screen from the menu
- **WHEN** Alice long-presses the sticker and picks "View full screen"
- **THEN** the sticker opens full screen
