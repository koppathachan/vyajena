## Why

Once the minimum version is 1.21.0 and no older device is left in a group, the checks that
ask "must somebody update first?" can only ever answer no. They still cost a screen state,
an error text and a test each. And letting any member's phone let people in, which waited
for those checks, can be how a new lobby starts instead of a switch somebody has to find.

**Merge this only after** the minimum version is 1.21.0 on every server, the change
`drop-old-apps` is merged, and no older device is left in a group.

## What Changes

- **The "must update first" checks go:** for letting people in, for the return setting and
  for a second group admin, with their texts, disabled buttons and error kinds.
- **A new lobby starts with its owner on the inviter list.** Any member's phone lets in the
  people the owner invites, from the first day. Promoting a server admin on the owner's
  device adds them; demoting takes them out, as today.
- **A lobby made before this change stays as it is** until its owner taps "Turn on" once. The
  server's list is never taken over silently.
- **The owner sees a server admin whose invites do not count yet,** and adds them with a tap.
  Until now only a demotion and a new promotion could do that.
- **The rules that commits are checked against stay.** With an old leaf in the group they
  refuse, as they do today; only the text that explains it is gone.

- **Leftovers the audit found:** the check whether the server takes games in channels (every
  supported server does), an answer to a re-add request no server gives any more, and two
  calls the app no longer makes (one switch for all games; naming a referee by hand).

## States that can wait, run or fail, and how the user clears them

- A server admin who is not on the inviter list (a promotion cut off by a lost connection, or
  an `admin-reset`, which keeps the server admins but makes a new lobby): named on the Server
  admins screen; "Add" puts them on it, "Demote" ends it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `invite-proof`: The lobby names who may invite.
- `self-rejoin`: Return setting.
- `app-ui`: Return setting in group info.
- `group-membership`: An outdated device keeps its place, Re-add after an unusable Welcome.
- `channels`: Games in a channel.

## Impact

- Code: `client/`, `bridge/`, `app/`. No server, proto or database change.
- Archive order: `quiet-devices-self-rejoin`, `invite-proof`, `drop-old-apps` first.
