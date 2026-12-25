# Design: referee-hello-repeat

## Decisions

**D1. The referee repeats, the phone does not change.** The phone is right to drop a hello
from a user it does not know as the referee. A fix there would need an app release, and
would not bring back the hellos already dropped. A device that accepted the hello before
ignores a repeat with the same key, so a repeat costs one silent message.

```mermaid
sequenceDiagram
  participant A as Alice's phone
  participant S as Server
  participant R as Referee
  participant B as Bob's phone
  A->>S: commit: add Bob (the referee is in already)
  R->>S: RefereeHello (new member devices)
  A->>S: GroupSettings (names the referee)
  S->>B: RefereeHello: dropped, no referee known
  S->>B: GroupSettings
  Note over R: Bob's phone has not registered
  R->>S: RefereeHello again
  S->>B: RefereeHello: accepted
  B->>R: SealedToReferee
```

**D2. Repeats are bounded.** A device without a push token (a Mac) never registers, so
"until everybody registered" would never end. The referee repeats after 10 s, 1 min, 10 min,
1 h, 6 h and 24 h, then stops. The server queues messages for a phone that is offline, so
one repeat after the settings is enough however late the phone connects; the long intervals
cover an adding phone that went offline before it sent the settings.

**D3. The schedule is in memory.** It starts again when the referee restarts, when the
group's member devices change and when the key rotates. The restart is what makes groups
that are stuck today recover after the deploy.

Rejected: sending the settings before the Add, or adding the referee last. Both need an app
release and leave the phones that are stuck now as they are.

## Risks

- Up to six more silent messages per game group with an unregistered device, after each
  restart of the referee or member change.
- An adding phone that stays offline for more than about 31 hours after its commit still
  leaves the new member without alerts until the next restart or member change.
