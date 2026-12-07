## MODIFIED Requirements

### Requirement: Contacts tab
The Contacts tab SHALL list the server's members, each with an avatar, a name and —
inline beside the name, muted and ellipsised, in the same compact inline treatment as
the Chats list (a long name shown whole on up to two lines) — the member's `about`
(`message-content`: User-owned profiles), left
blank when the member has set no `about` and never showing the device count on the
row (it lives on the member profile). Each row SHALL mark the current user with a
small "YOU" tag at the avatar's top-left and the admin with a small "ADMIN" tag at the
avatar's bottom-right, the two visually distinct from each other and small enough not
to cover the avatar. It SHALL offer an Invite
action and, on an admin device, entry points to create a group and to replace a user.
On an admin device the admin's actions (Invite a user, Invites, New group, Remove a
user) SHALL sit at the top of the tab as a square of four square tiles, two by two,
each an icon over its label, above the member list.
Tapping another member SHALL open that member's profile (Member profile); tapping the
current user's own row SHALL open the Profile tab. The app enforces this.

#### Scenario: Member markers and their placement
- **WHEN** Bob opens Contacts
- **THEN** the admin's row shows an "ADMIN" tag at the avatar's bottom-right and Bob's
  own row shows a "YOU" tag at the avatar's top-left, the two visually distinct

#### Scenario: Contact about shown inline
- **WHEN** Alice opens Contacts and the member Bob has set his `about` to "coffee and
  code"
- **THEN** Bob's row shows "coffee and code" inline beside his name, muted and
  ellipsised

#### Scenario: Contact with no about shows a blank subtitle
- **WHEN** the member Carol has set no `about`
- **THEN** Carol's row shows her name with a blank subtitle — no `about`, no device
  count, no placeholder

#### Scenario: Tap opens the member's profile
- **WHEN** Alice taps Bob in Contacts
- **THEN** Bob's profile opens, showing his name, avatar and device count with a
  Message action

#### Scenario: Admin actions as a square of four tiles
- **WHEN** the admin opens Contacts
- **THEN** Invite a user, Invites, New group and Remove a user show at the top as four
  square tiles arranged two by two, above the members

#### Scenario: Admin-only entry points
- **WHEN** a non-admin opens Contacts
- **THEN** no create-group, replace-user or Invite action is shown
