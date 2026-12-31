## Why

The owner's decision: support ends for every app before 1.21.0, and only new apps are
served. 1.21.0 is the first app whose invites prove themselves to the members' phones. The
code still speaks seven older protocol versions, still makes invites without a proof, and
still asks "does this server know DMs?" of a server that always does.

## What Changes

- **One oldest supported app, 1.21.0,** named once in `protocol/`. The server warns at
  startup when its `min_version` is unset or lower.
- **BREAKING: only protocol version 8 is spoken.** Versions 1 to 7 are refused, and with
  them go the per-version gates on both sides.
- **BREAKING: `Admin.CreateInvite` needs a signed authorization.** The server no longer
  makes up a code when an admin's app sends none.
- **BREAKING: a link approval must carry the user's identity key.** The new device no
  longer asks the server for it.
- **The app stops asking whether the server knows DMs, named groups or channels.** "New DM"
  is there from the first moment, also before the first connection.
- **Nothing else goes.** The change `referee-always-on` already dropped most gates. What is
  left is needed while an old device is in a group, or to read what is already stored; the
  design lists it with reasons.

## Decisions it needs from the owner

Not built here; the design gives a recommendation for each.

- How a device that never updates leaves the groups (D3).
- When the minimum goes live (D5). This change must not be deployed before it.

## States that can wait, run or fail, and how the user clears them

None. The change adds no such state. An outdated device already in a group is a state that
exists today; the design says how it is ended (D3).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `wire-transport`: Protocol version negotiation; new: Oldest supported app.
- `presence`: Broadcasting a status change (no version gate).
- `device-identity`: At most one pending invite per username; new: Link approval carries
  the keys.
- `invite-proof`: Invites are authorized by an admin's device (the server refuses others).
- `group-membership`: new: An outdated device keeps its place.
- `app-ui`: Admin screens, Open a DM, Create affordance, Contact tap.

## Proto

Comments only, in `admin.proto`, `devices.proto`, `dms.proto`, `keys.proto` and
`messaging.proto`. No field is removed: every one is still read or written by 1.21.0, so
there is no number to reserve.

## Impact

- Code: `protocol/`, `server/src/{messaging,admin,runtime}`, `client/`, `bridge/`, `app/`.
- No database migration.
- Archive order: `server-display-name`, `capability-upgrade-fixes`, `co-admins`,
  `quiet-devices-self-rejoin` and `invite-proof` first; this change edits texts they add.
- Rollout: minimum 1.21.0 live first, then the server and the app that carry this (D5).
