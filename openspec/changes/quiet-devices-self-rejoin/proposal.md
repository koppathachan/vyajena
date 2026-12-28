## Why

A device that goes quiet today causes two problems. It keeps the chat keys for as long
as its leaf stays in the tree, and its return (or just a full queue) puts "Re-add?"
dialogs on other people's phones. The owner wants the dialogs gone, quiet devices to
stop holding keys, and an approved device to come back without anyone's help.

## What Changes

- **False re-add prompts stop.** Marking a device undeliverable raises no prompt. The
  code does this today although `direct-messages: Inactivity across groups` forbids it.
- **Longer limits by default.** Queue 1,000 → 20,000 messages; quiet time and message
  expiry 7 → 30 days; pictures and other blobs 7 → 30 days; commit log 30 → 60 days.
- **Pause** (new). A device unseen for 30 days loses its leaf, so it cannot read what is
  sent afterwards. It stays a member: it is recorded in the group's own state and shown
  in the member list.
- **Self-rejoin** (new). A paused or out-of-sync device puts itself back with one MLS
  external commit. No other device has to be online and nobody taps anything.
- **BREAKING (owner rule of 2026-12-12): "liveness never shrinks a group"** becomes
  "liveness never ends a membership". The tree may shrink; the member list may not.
- **BREAKING (owner rule of 2026-12-12): "re-add is manual"** becomes "approved devices
  return without a person". Evicted and revoked devices never return by themselves, and a
  device paused for more than 180 days needs a person's agreement.
- **A setting per group**: "Let paused devices return by themselves", on by default.
- **Quiet devices list** for server admins, with Nudge and Evict. It replaces the dialogs.
- **Your devices** shows a name (guessed from the model, editable) and "last seen".
- **Offline logout is finished later.** The device tells the server it is gone the next
  time it has a connection, instead of never.
- **Gate per group.** Pause and self-rejoin start in a group only when every device in
  it runs an app that knows them. Older apps would get stuck otherwise.

## Decisions it resolves (owner, 2026-12-28)

- Keep 20,000 messages; raise message expiry to 30 days.
- Approved devices are added back automatically.
- The admin is told about quiet devices and can nudge or evict them.
- Devices get names, guessed from the model. Only their own user sees them; an admin sees
  the number of devices.
- After 180 days paused, a person must agree to a return.
- Self-rejoin is in scope, and the two 2026-12-12 rules above are replaced.

Still open for the owner: see "Open Questions" in `design.md`.

## States that can wait, run or fail, and how the user clears them

| State | How it is cleared, offline and with nobody answering |
|---|---|
| "Coming back to this chat" while a self-rejoin waits | Old messages stay readable; the banner can be dismissed; held messages can be deleted |
| A return waiting for a person's agreement (setting off, or past 180 days) | The banner can be dismissed; the person asked can dismiss the question |
| A quiet device in the admin's list | Dismiss hides it on that phone until the device is seen again and goes quiet anew |
| A logout the server has not heard of | Nothing is shown: the device is at onboarding at once. The leftover record deletes itself after 30 days |

## Capabilities

### New Capabilities
- `device-pause`: when and how a quiet device loses its keys and stays a member; the
  quiet devices list, Nudge and Evict.
- `self-rejoin`: how a paused or out-of-sync device puts itself back, who may, and what
  the server and every client check.

### Modified Capabilities
- `group-membership`: commit authority, inactivity, the two replaced rules, re-add and
  self-recovery.
- `direct-messages`: inactivity across groups.
- `message-delivery`: queue cap, expiry, commit log, duplicate window.
- `server-runtime`: new default for `commit_log_ttl`.
- `blob-store`: blob expiry.
- `client-runtime`: logout while offline.
- `read-state-sync`: device names, shared only between a user's own devices.
- `app-ui`: Your devices; the return setting; the coming-back banner.

## Proto

- `membership.proto`: `PausedSet`, `PausedDevice`, `MembershipUpkeep`.
- `messaging.proto`: `Envelope.group_info`, `ServerFrame.membership_upkeep`.
- `keys.proto`: `Keys.GetRejoinInfo`.
- `devices.proto`: `Devices.ListMyDevices`.
- `admin.proto`: `Admin.ListQuietDevices`, `Admin.NudgeDevice`, `Admin.EvictDevice`.
- `content.proto`: `ReadStatePayload.device_names`.

All additions; `buf breaking` stays clean. `PROTOCOL_VERSION` becomes 7.

## Impact

- Code: `protocol/`, `server/src/{membership,messaging,keys,devices,admin,store}`,
  `client/src/{mls,membership,engine}`, `bridge/`, `app/`, and `refereed/`, whose device
  must also accept self-rejoins in game groups.
- Docs: `docs/architecture-decisions.md` ("Membership, deliverability and validity") and
  the invariants in `openspec/config.yaml`.
- Archive order: `co-admins`, `undeliverable-handshakes`, `readd-prompt-once` and `cross-device-read-state` first.
  This change edits requirement texts that those four add or change.
- Needs a server release, then an app release, then all devices of a group on that app.
