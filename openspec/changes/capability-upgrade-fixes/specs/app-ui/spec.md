## MODIFIED Requirements

### Requirement: Create affordance
The chat list SHALL show a `+` floating action button to start a new
conversation. The button SHALL offer **New DM** on every device, but only when
the core's `dmsAvailable` is true: choosing it lets the user pick another group
member and opens the DM through the core's `openDm`, showing it at once (the same
path as the members list's "Message"). The button SHALL offer **New group** only
on the admin's devices, where the core's `isAdmin` is true: choosing it creates
the group through the core's `createGroup`. A non-admin device SHALL NOT offer New
group, and a device whose server does not offer DMs SHALL NOT offer New DM; when
neither action is available the button SHALL NOT be shown. The client enforces
this; the server rejects a non-admin's group RPCs anyway. The server's features
are known only once the core has connected, so the chat list SHALL read them
again when the core reports the connection is up.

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

#### Scenario: No DM on an old server
- **WHEN** a non-admin's server lists only protocol version 1, so `dmsAvailable` is
  false
- **THEN** the chat list shows no `+` button

#### Scenario: Cold start before the first connect
- **WHEN** Alice opens the app from cold and the chat list is built before the
  core has connected, so `dmsAvailable` is still false
- **THEN** the `+` button appears, offering New DM, as soon as the core reports
  it is connected to a server that offers DMs
