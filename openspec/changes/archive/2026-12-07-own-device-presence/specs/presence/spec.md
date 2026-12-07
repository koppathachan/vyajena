## MODIFIED Requirements

### Requirement: Broadcasting a status change
When a user's status changes, the server SHALL send a `ServerFrame.PresenceUpdate`
carrying that user's `UserId`, the new `PresenceStatus` and `updated_at` to every
connected device of every user who shares a conversation with them — the lobby, a
named group, or a DM — and to the **setter's own other connected devices**. The
server SHALL NOT send it to a user who neither shares a conversation with the
setter nor is the setter, and SHALL send it only to streams that negotiated
protocol version 4 or above. The server need not echo the update to the device
that sent the `SetPresence`. The server enforces this.

#### Scenario: A co-member is told
- **WHEN** Alice sets Online and Bob, who is with her in the lobby, is connected
- **THEN** Bob's device receives `PresenceUpdate{ user: alice, status: ONLINE }`

#### Scenario: The setter's own other device is told
- **WHEN** Alice's phone sends `SetPresence{ OFFLINE }` while her tablet is also
  connected on protocol version 4
- **THEN** Alice's tablet receives `PresenceUpdate{ user: alice, status: OFFLINE }`,
  so it no longer shows the stale value it last set locally

#### Scenario: A non-sharing user is not told
- **WHEN** Alice sets Online and Carol shares no lobby, group or DM with Alice
- **THEN** the server sends Carol no `PresenceUpdate` about Alice

#### Scenario: Old client is not sent presence
- **WHEN** a co-member's device negotiated protocol version 3
- **THEN** the server sends it no `PresenceUpdate`

### Requirement: Status snapshot on connect
On each `Messaging.Connect`, before live traffic, the server SHALL send one
`PresenceUpdate` carrying the current status of each user the connecting user may
see (the broadcast scope above) **and one carrying the connecting user's own
current status**, so the device can render every visible avatar's dot — and its
own presence toggle and profile-tab dot — from the server's authoritative value
immediately, rather than from whatever it last set locally. The server enforces
this.

#### Scenario: Reconnect gets current statuses
- **WHEN** Bob reconnects and may see Alice (Online) and Dave (Offline)
- **THEN** before any envelope, his stream receives `PresenceUpdate{ alice, ONLINE }`
  and `PresenceUpdate{ dave, OFFLINE }`

#### Scenario: Own status in the connect snapshot
- **WHEN** Alice's status is stored Offline (set earlier from her phone) and her
  tablet connects
- **THEN** before any envelope, the tablet receives `PresenceUpdate{ alice, OFFLINE }`
  and shows its own toggle Offline without the user touching it

### Requirement: Toggle your status on the Profile screen
The app SHALL offer a sliding toggle (a `Switch`) on the Profile screen for the
user's own status: turning it on sets Online and turning it off sets Offline
(sending the matching `SetPresence`), and the toggle SHALL reflect the user's
current manual flag as the server last recorded it — including a change made from
another of the user's devices, applied from a `PresenceUpdate` about the user
themselves under the "Latest value wins" rule (newest `updated_at` wins). The
bottom-navigation profile-tab avatar SHALL carry a small presence dot driven by
this manual flag — green when Online, red when Offline — and never by the
connection state. The app enforces this.

#### Scenario: Toggle on to go Online
- **WHEN** the user turns the Profile presence toggle on
- **THEN** the core sends `SetPresence{ ONLINE }` and the profile-tab avatar's dot
  turns green

#### Scenario: Toggle off to go Offline
- **WHEN** the user turns the Profile presence toggle off
- **THEN** the core sends `SetPresence{ OFFLINE }` and the profile-tab avatar's dot
  turns red

#### Scenario: Tablet reflects a change made on the phone
- **WHEN** Alice's tablet shows the toggle Online and her phone then sets Offline
- **THEN** the tablet receives the `PresenceUpdate{ alice, OFFLINE }`, its toggle
  moves to Offline and its profile-tab dot turns red, with no action on the tablet
