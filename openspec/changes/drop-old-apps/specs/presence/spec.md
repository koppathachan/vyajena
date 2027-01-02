## MODIFIED Requirements

### Requirement: Broadcasting a status change
When a user's status changes, the server SHALL send a `ServerFrame.PresenceUpdate`
carrying that user's `UserId`, the new `PresenceStatus` and `updated_at` to every
connected device of every user who shares a conversation with them — the lobby, a
named group, or a DM — and to the **setter's own other connected devices**. The
server SHALL NOT send it to a user who neither shares a conversation with the
setter nor is the setter. The server need not echo the update to the device
that sent the `SetPresence`. The server enforces this.

#### Scenario: A co-member is told
- **WHEN** Alice sets Online and Bob, who is with her in the lobby, is connected
- **THEN** Bob's device receives `PresenceUpdate{ user: alice, status: ONLINE }`

#### Scenario: The setter's own other device is told
- **WHEN** Alice's phone sends `SetPresence{ OFFLINE }` while her tablet is also
  connected
- **THEN** Alice's tablet receives `PresenceUpdate{ user: alice, status: OFFLINE }`,
  so it no longer shows the stale value it last set locally

#### Scenario: A non-sharing user is not told
- **WHEN** Alice sets Online and Carol shares no lobby, group or DM with Alice
- **THEN** the server sends Carol no `PresenceUpdate` about Alice
