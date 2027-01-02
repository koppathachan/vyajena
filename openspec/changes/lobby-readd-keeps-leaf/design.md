## Context

`Keys.RequestReadd` has two paths. In a DM or named group the re-adding peer may be unable to
remove the stale leaf, so the server proposes the Remove. In the lobby the admin removes it by
value in the commit that adds the device, so the server proposes nothing.

## Decisions

### D1: The server decides by the group, not by an empty field
An ask is for the lobby when `group_id` is empty or is the lobby's own id. Apps in use already
send the id, so the fix belongs on the server.
Rejected: sending an empty `group_id` from the app. It would leave older apps exposed.

### D2: No new rule for devices that already lost their leaf
The owner invites those people again. The server announces no former member.
