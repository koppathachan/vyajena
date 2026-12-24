## MODIFIED Requirements

### Requirement: Contacts tab
The Contacts tab SHALL list the server's members, each with an avatar and name,
showing an `admin` badge on the admin and a "you" marker on the current user, each beside
the name in type of at least 11 points; a long name SHALL be cut short before either is. It
SHALL offer an Invite action and, on an admin device, entry points to create a group
and to replace a user. On an admin device the admin's actions SHALL be above the list: under
Bouncy Balls as `Bouncy Balls look` says, and in the other themes square tiles, up to four per row across the tab's width, so that up to eight
tiles take two rows on a 375 pt wide phone. Tapping another member SHALL open that
member's profile (Member profile); tapping the current user's own row SHALL open the
Profile tab. The app enforces this.

#### Scenario: Member list markers
- **WHEN** Bob opens Contacts
- **THEN** the admin row shows an `admin` badge and Bob's own row shows "you",
  readable beside the names and not on top of the avatars

#### Scenario: Tap opens the member's profile
- **WHEN** Alice taps Bob in Contacts
- **THEN** Bob's profile opens, with a Message action that opens or starts her DM
  with Bob

#### Scenario: Admin-only entry points
- **WHEN** a non-admin opens Contacts
- **THEN** no create-group, replace-user or Invite action is shown

#### Scenario: Admin tiles in two rows
- **WHEN** the owner opens Contacts on a 375 pt wide phone and has five action tiles
- **THEN** four tiles fill the first row and the fifth starts the second
