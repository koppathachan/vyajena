## Why

A device looks up identity keys while it reads a commit or a Welcome. When that lookup
fails (the connection breaks, the server has an error), the core goes on as if the
server had said the user has no key: it refuses the commit and stops following the
group, or gives the invite up. Only a member can then bring the device back.

Opening a Welcome also deletes the one-time KeyPackage it was made for, before the join
is stored. A core that stops in between cannot open the same Welcome again.

The specs do not say what happens in either case.

## What Changes

- **Core:** a lookup that got no answer decides nothing. The entry stays queued, the
  connection drops, and the entry is handled again on the next one, with growing waits.
  It never counts towards giving up. An answer without the key is still a refusal.
- **Core:** a Welcome is opened without keeping any change. The KeyPackage is used up in
  the transaction that stores the join, or when the Welcome is refused.

No open decision is touched, no `.proto` file changes.

## Capabilities

### Modified Capabilities
- `key-directory`: new requirement "A failed key lookup decides nothing".
- `group-membership`: new requirement "An unfinished join keeps the invite".
- `client-runtime`: "No commit is skipped" excludes failed lookups from its limit.

## Impact

`client/src/engine/mod.rs`, `client/src/engine/rejoin.rs`. No server change, no wire
change, no migration.
