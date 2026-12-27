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
