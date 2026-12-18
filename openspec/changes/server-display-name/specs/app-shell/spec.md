## MODIFIED Requirements

### Requirement: Profile tab
The Profile tab SHALL show the user's own profile (display name and about, editable),
the server info (the server's display name, when it has one, next to the server id,
and the connection state; the server id is always shown), and settings, reached by the avatar
tab. The app enforces this.

#### Scenario: Edit own profile
- **WHEN** the user opens the Profile tab and changes their display name
- **THEN** the app updates the profile through the core as before

#### Scenario: Server info present
- **WHEN** the user opens the Profile tab
- **THEN** it shows the server id and the current connection state

#### Scenario: Server display name shown
- **WHEN** the server advertises `display_name = "Family"` for `chat.example.org` and
  the user opens the Profile tab
- **THEN** it shows "Family (chat.example.org)"

#### Scenario: No display name
- **WHEN** the server advertises an empty `display_name` and the user opens the
  Profile tab
- **THEN** it shows `chat.example.org` alone
