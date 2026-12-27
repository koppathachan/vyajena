## Context

The home orders a shared group and forwards each ordered envelope to its peers through
a durable outbox. Members' proposals took that path; the home's own did not.

```mermaid
sequenceDiagram
    participant P as Player's device
    participant C as chat (home)
    participant G as game (peer)
    participant R as Referee
    C->>P: Remove proposal
    C->>G: ForwardFromHome(Remove proposal)
    G->>R: Remove proposal
    P->>C: Commit (by reference)
    C->>G: ForwardFromHome(Commit)
    G->>R: Commit, applied
```

## Decisions

**D1. Queue the proposal where it is issued.** `issue_remove` writes the peers' outbox
rows itself, so every caller is covered: a revocation, a re-key, an account deletion, a
re-add ask, a peer's revocation, the sweep, and the reissue in a new epoch. The row is
keyed by `server_seq`, so it always goes out before the commit that refers to it, and
stays until acknowledged. Callers only wake the link; a missed wake delays, never loses.

**D2. The core accepts the home's Removes in a game group homed elsewhere.** Any player's
device commits a pending server Remove before it sends, admin or not. An admin's commit
may carry anything, but from another player only the *server's* Remove is allowed, and
the referee knew only its own server as an external sender, so it would refuse such a
commit even with the proposal. The one external sender of a game group counts as its
server when it names the server that every admin of the group is on. Only the review of
others' commits uses this: the referee never commits the Remove itself, since a home
orders no commit of a peer's member.

**D3. A stuck referee is added again through its own server.** Sending the lost proposal
again cannot help: a stalled group skips everything until a new Welcome replaces it. The
owner approved one new, additive link frame.

```mermaid
sequenceDiagram
    participant R as Referee
    participant G as game (owner)
    participant C as chat (home)
    participant P as Player's device
    R->>G: Keys.RequestReadd(group)
    G->>C: PeerReaddRequest
    C->>P: Remove of the stuck leaf
    P->>C: Commit(Remove), then Commit(Add) + Welcome
    C->>G: ForwardFromHome(Welcome)
    G->>R: Welcome, replaces the stalled group
```

- **Durable without a migration.** The ask sits in the existing to-home outbox under the
  device id, at most one per device and group, and goes out on every new link until the
  Welcome arrives. A home from before this change ignores the frame, so the servers may
  be updated in either order.
- **Who may ask.** Only the server that owns the user, for a member device of an open
  hidden game group the home owns. The home limits asks per device and group like local
  ones. Other shared groups are left out: nothing adds a member back there on its own.
- **No new power.** The home can already issue Removes and adds no one. A player's device
  adds the referee only as the offered referee, checked against its pinned identity.
- **Reissue.** The Remove is owed in `federation_peer_removes`, so it is issued again in
  each epoch until the leaf leaves, like a revoked device's.
- **Limit.** A game started while the referee is out does not reach it.

**D4. Acknowledgements in a peer-homed group.** The server took an `Ack` only for a group
it homes. Entries of peer-homed groups stayed queued, were sent again on each connection,
and counted towards the queue cap. It now takes both.
The first connection after the update sends the old entries once more; the device
acknowledges them, which frees the ask.
