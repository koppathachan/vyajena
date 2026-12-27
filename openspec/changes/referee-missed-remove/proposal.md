## Why

A hidden game group's referee lives on a linked game server. When the chat server
removes a revoked device, it issues its own MLS Remove proposal, but queued it only
for its own members: the referee got the commit without the proposal the commit
refers to, stalled, and no later game reached it.

## What Changes

- **Server:** the home's own Remove proposals go into each peer's outbox, in the
  transaction that orders them, as every other handshake message does.
- **Core (used by `refereed`):** in a game group homed by a linked server, the home's
  Removes count as the server's, so a commit that includes them is accepted.

## Capabilities

### Modified Capabilities
- `server-federation`: new requirement "The home's own proposals reach its peers".

## Impact

`server/src/messaging/write.rs` and its callers' wakes, `client/src/mls/group.rs`,
`client/src/engine/mod.rs`. No `.proto` file, no migration, no app release. Open
decision, the owner's: how a referee that is already stalled gets back in.
