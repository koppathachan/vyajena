## ADDED Requirements

### Requirement: Device name travels in the profile
A device SHALL send its own name in `Profile.device_name`, at most
`MAX_DEVICE_NAME_BYTES` (64), and receivers SHALL apply it only to the device that sent
it. The first value SHALL be guessed from the device's model family ("iPhone", "iPad",
"MacBook Air", "Pixel") and SHALL NOT be taken from the name the user gave the computer
or phone in its system settings. A `Profile` without the field SHALL leave the stored
name alone; an empty one SHALL clear it. The server never sees a name, since a `Profile`
is an encrypted message. The client enforces this.

#### Scenario: Guessed name
- **WHEN** Alice links a MacBook Air whose system name is "Alice Example's Mac"
- **THEN** her other devices show it as "MacBook Air"

#### Scenario: Name for another device
- **WHEN** Bob's phone sends a `Profile` with a `device_name`
- **THEN** the name is stored for Bob's phone only, not for his laptop

#### Scenario: Older app
- **WHEN** an app without this field sends a `Profile`
- **THEN** the stored name stays as it was
