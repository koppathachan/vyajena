## ADDED Requirements

### Requirement: Pending re-trust stays visible
While a member's changed safety number awaits re-trust, the app SHALL show a banner naming them with a Re-trust action in every affected chat and on their profile, read from the core's pending state so it shows without any prior event and after a restart. It SHALL stay until Re-trust is done. A DM waiting for that member's devices SHALL say to re-trust. The app SHALL NOT accept a key without the user's action.

#### Scenario: Banner without an event
- **WHEN** a chat opens while a re-trust is pending and no event fired
- **THEN** the banner and the re-trust waiting hint show

#### Scenario: Re-trust clears it
- **WHEN** the user taps Re-trust
- **THEN** the key is acknowledged and the banner goes
