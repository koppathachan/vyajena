## MODIFIED Requirements

### Requirement: Member profile
The app SHALL show a member profile for another member, reached by tapping them on
the Contacts tab, presenting the member's avatar, display name and device count, and
— when that member has set an `about` (`message-content`: User-owned profiles) — the
member's `about`/status line, showing nothing in its place when they have set none.
It SHALL offer a Message action that opens or starts the DM with that member when the
server offers DMs, asking the core afresh, and otherwise shows a notice that direct
messages are not available yet; and it SHALL offer report and block/unblock actions
(app-ui: Report a message or a user; Block and unblock a user). The app enforces
this.

#### Scenario: Profile shows the member
- **WHEN** Alice opens Bob's profile from Contacts
- **THEN** it shows Bob's name, avatar and device count, and a Message action

#### Scenario: Profile shows the member's about
- **WHEN** Alice opens Bob's profile and Bob has set his `about` to "coffee and code"
- **THEN** the profile shows "coffee and code" as his status line

#### Scenario: Profile with no about
- **WHEN** Alice opens Carol's profile and Carol has set no `about`
- **THEN** the profile shows no status line and nothing in its place

#### Scenario: Message opens the DM
- **WHEN** Alice taps Message on Bob's profile and the server offers DMs
- **THEN** the app calls `openDm` and the DM with Bob opens

#### Scenario: Message when DMs are not offered
- **WHEN** Alice taps Message on Bob's profile while DMs are not offered
- **THEN** a snack bar says direct messages are not available yet and no DM opens

#### Scenario: Block from the profile
- **WHEN** Alice blocks Bob from his profile and confirms
- **THEN** the app calls `blockUser` and marks Bob blocked

#### Scenario: Report from the profile
- **WHEN** Alice reports Bob from his profile with a reason
- **THEN** the app calls `reportUser`
