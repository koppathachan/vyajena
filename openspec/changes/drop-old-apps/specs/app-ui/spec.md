## MODIFIED Requirements

### Requirement: Admin screens
The app SHALL show admin screens only on the admin's devices: create the lobby on
first start, invite a user by username (showing the invite text to share), list
and revoke unused invites, remove a user, create a named group by picking its
members, rename a named group, and close a named group. Other devices SHALL not show these screens; the server rejects their admin RPCs
anyway.

#### Scenario: Admin invites Bob
- **WHEN** the admin enters `bob` and taps Invite
- **THEN** the core calls `Admin.CreateInvite` and the app shows the invite text
  with a share button

#### Scenario: Admin creates a named group
- **WHEN** the admin taps "Create group", picks Bob and Carol, and confirms
- **THEN** the core creates a named group and adds Bob's and Carol's devices, and
  the group appears in the chat list

#### Scenario: Admin closes a group
- **WHEN** the admin opens the "Weekend" group and taps "Close group" and confirms
- **THEN** the core calls `Admin.CloseGroup` and the group becomes read-only for
  everyone

#### Scenario: Bob has no admin screens
- **WHEN** Bob opens the menu
- **THEN** he sees no invite, remove, create-group or close-group entries

### Requirement: Open a DM
The app SHALL offer "Message" on another member's profile (app-shell: Member
profile). It SHALL open the existing open DM with that member, or ask the core to
open one (direct-messages: Opening a DM) and show it at once with "Waiting for
Bobby's devices" until the peer's first device is added. Without a
connection it SHALL say so and open nothing, and nothing SHALL stay waiting.

#### Scenario: First message to Bob
- **WHEN** Alice taps "Message" on Bob's profile and has no DM with him
- **THEN** the app asks the core to open the DM and shows the empty DM, where
  Alice can type at once; her message is sent once Bob's phone is added

#### Scenario: No connection
- **WHEN** Alice, offline and without a DM with Bob, taps "Message" on Bob's profile
- **THEN** a notice says there is no connection, no DM opens, and none appears later

### Requirement: Create affordance
The chat list SHALL show a `+` floating action button to start a new
conversation. The button SHALL offer **New DM** on every device: choosing it lets the user pick another group
member and opens the DM through the core's `openDm`, showing it at once (the same
path as the members list's "Message"). The button SHALL offer **New group** only
on the admin's devices, where the core's `isAdmin` is true: choosing it creates
the group through the core's `createGroup`. A non-admin device SHALL NOT offer New
group. The button SHALL be there from the first moment, also before the core has
connected. The client enforces this; the server rejects a non-admin's group RPCs anyway.

#### Scenario: Alice starts a DM with Bob
- **WHEN** Alice taps `+`, chooses New DM and picks Bob, with whom she has no DM
- **THEN** the app calls the core's `openDm` for Bob and shows the DM at once,
  where she can type; her first message goes out once Bob's phone is added

#### Scenario: New group only for the admin
- **WHEN** Bob, who is not the admin, opens the `+` menu
- **THEN** he sees New DM but no New group, while the admin sees both

#### Scenario: Admin creates the group
- **WHEN** the admin taps `+` and chooses New group
- **THEN** the app calls the core's `createGroup`

#### Scenario: Cold start before the first connect
- **WHEN** Alice opens the app from cold and the chat list is built before the
  core has connected
- **THEN** the `+` button is there and offers New DM

### Requirement: Contact tap
Tapping any row on the Contacts tab SHALL do something: another member's row opens
that member's profile (app-shell: Member profile), from which a Message action opens
or starts the DM with them (Open a DM); the user's own row opens the Profile tab.

#### Scenario: Another row opens the member's profile
- **WHEN** Alice taps Bob
- **THEN** Bob's profile opens, showing his name, avatar and device count with a
  Message action

#### Scenario: Message right after opening the app
- **WHEN** Alice opens Bob's profile before the device connected and taps Message once it has
- **THEN** the DM with Bob opens

#### Scenario: Own row
- **WHEN** Alice taps her own row
- **THEN** the Profile tab opens
