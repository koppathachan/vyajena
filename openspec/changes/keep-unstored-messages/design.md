## Context

Acknowledgements are cumulative per group: one for a later envelope covers every earlier
one. So one envelope passed over in silence is deleted on the server.

```mermaid
flowchart TD
  E[envelope] --> A{applied and stored?}
  A -- yes --> K[ack]
  A -- no --> U{database usable?}
  U -- no --> D[drop the connection, wait longer, deliver again]
  U -- yes --> T{third failure?}
  T -- no --> D
  T -- yes --> S{stall recorded?}
  S -- yes --> K2[ack, group shows out of sync]
  S -- no --> D
```

## Decisions

### D1: One place decides
`on_envelope` and `apply_envelope` turn every error that is left into a dropped
connection. A store error added later cannot reach the handler that only logs.

### D2: An unusable database proves nothing about the envelope
SQLite's I/O, cannot-open, busy, locked and disk-full errors do not count as tries.
Stalling for them would lose the message and start a re-add for nothing. On a disk that
really is broken the device keeps reconnecting, at most every 30 to 45 seconds; nothing
could be recorded there anyway. Every other error still stalls after the third try.

### D3: The OpenMLS storage remembers its failures
OpenMLS reports some storage errors as its own, or swallows them. The storage provider
notes a failed statement, and the callers ask for it before they believe "does not
decrypt", a refused commit, a skipped proposal or an unusable Welcome.

### D4: A group leaves memory when it cannot be reloaded
The copy in memory may be ahead of the store after a failed write, so it is not kept.
Until it is back nothing is processed, sent or committed, and the device does not connect.
A group that the store can read but not decode stalls.

### D5: A separate requirement
The change `failed-key-lookup` already modifies "No commit is skipped" and is not
archived, so that text stays as it is.

## Evidence

The log of an affected iPhone shows the files locked three seconds before the message
arrived, three saves failing with an I/O error, and the stall failing as well. Nothing
more was logged until the next connect. The first failure was reported as a message that
does not decrypt (D3).

## Risks

- The tests fail SQLite's reads and writes as that log shows. The fix itself has not run
  on a locked iPhone.
