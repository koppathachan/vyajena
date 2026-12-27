## Why

A hidden game group's referee lives on a linked game server. When the chat server
removes a revoked device, it issues its own MLS Remove proposal, but queued it only
for its own members: the referee got the commit without the proposal the commit
refers to, stalled, and no later game reached it. A referee that is already stalled had no way
back: it asks its own server to be added again, but only the home can do that.

## What Changes

- **Server:** the home's own Remove proposals go into each peer's outbox, in the
  transaction that orders them, as every other handshake message does.
- **Core (used by `refereed`):** in a game group homed by a linked server, the home's
  Removes count as the server's, so a commit that includes them is accepted.

- **Protocol:** one new link frame, `PeerReaddRequest`. The game server passes a stuck
  device's ask to the home, which removes the stuck leaf; the players' devices then add
  the referee back as they add any missing referee.
- **Server:** an acknowledgement in a peer-homed group empties the device's queue. It
  was ignored, so an old Welcome always looked queued and blocked the ask.

## Capabilities

### Modified Capabilities
- `server-federation`: new requirements "The home's own proposals reach its peers", "A
  stuck peer member is added again" and "A peer-homed group's envelopes are
  acknowledged".

## Impact

`proto/vyajena/v1/federation.proto` (additive), `server/src/federation/`,
`server/src/messaging/`, `server/src/keys/`, `server/src/membership/readd.rs`,
`client/src/mls/group.rs`, `client/src/engine/mod.rs`. Both servers and `refereed`
change. No migration and no app release.
