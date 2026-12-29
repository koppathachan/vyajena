## Context

```mermaid
flowchart TD
    E[Commit or Welcome] --> L{Key lookup}
    L -- key --> C{Checks}
    L -- "server: no such key" --> C
    L -- no answer --> D[Drop the link, ack nothing]
    D -- growing wait --> E
    C -- pass --> J[Merge or join, one transaction]
    C -- fail --> R[Refuse as before]
```

## Decisions

**D1. A failed lookup is its own error.** It passes the failure count of "No commit is
skipped" by, as a broken link does: three short outages must not stall a group. The
alternative, holding only the affected group back, needs a second queue in the core; the
stream is in order, so dropping the link reuses the redelivery that exists.

**D2. The waits grow across reconnects.** A connection that comes up resets the reconnect
backoff, so a server that connects but fails every lookup would be asked about three
times a second. After a failed lookup the backoff is reset only when the server answers a
heartbeat, which it does after everything it held was handled.

**D3. A commit is safe to handle twice.** Handshakes are plaintext MLS messages:
checking one changes neither the group in memory nor the stored one before the merge.
Clearing a leftover pending commit does nothing the second time.

**D4. The opened Welcome is what is joined.** The core opens the Welcome in a transaction
it rolls back, checks that opened Welcome, then stores the join from the same object and
deletes the KeyPackage in one transaction. Opening it a second time for the join would
need a comparison of the two. A refused Welcome still uses its KeyPackage up.

**D5. Outside an incoming entry nothing waits.** An own return to a group that cannot
look keys up fails as before and is tried again by its own rules. Opening a DM reports
the failed lookup to the user instead of going on without the check.
