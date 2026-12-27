## Why

A device marked undeliverable (7 days offline, or a full queue) stays a member and is
meant to catch up from the commit log when it returns. The server kept the entries it
already had, but queued no commit or proposal issued while it was marked. Any group
change in that time left a hole: the returning device could not follow the group.

## What Changes

- **Server:** every accepted `COMMIT` and `PROPOSAL`, and the server's own external
  Remove, is queued for undeliverable member devices too.
- Application messages stay excluded, and an undeliverable device still may not send.

## Capabilities

### Modified Capabilities
- `message-delivery`: "Commit log" names who gets an entry, undeliverable members included.
- `group-membership`: "Inactive devices are kept out" drops application messages only.

## Impact

`server/src/messaging/write.rs`, `server/src/membership/inactivity.rs`. No proto,
migration, core or app change.
