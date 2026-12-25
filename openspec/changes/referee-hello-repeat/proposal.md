# Proposal: referee-hello-repeat

## Why

A player could get no game alert in a chat, ever. A phone registers for game alerts only
after it accepts the referee's `RefereeHello`, and the referee sent that once per set of
member devices. When a phone was added to the game group after the referee, the hello could
reach it before the `GroupSettings` that name the referee. The phone dropped the hello, as
it must, and never got another.

Members are added in name order, so this hits users whose name sorts after the referee's,
in a chat whose first game somebody else starts. Reported by the owner on 2026-12-25: no
alert for 22 turns in one DM since 2026-12-22. It fails the same way on 0.13.2 and 0.14.0.

## What Changes

- The referee repeats its hello to a game group while a member device has not registered,
  at growing intervals, a fixed number of times.

## Capabilities

### Modified Capabilities

- `game-push`: "The referee announces its push key".

## Impact

- `refereed` and one rule in `protocol/`. No proto, app, bridge, server or database schema
  change, and no open decision.
- Needs a deploy of the `refereed` binary, no app release. Groups that are stuck today
  recover after it, once the phone connects.
