## Why

A phone that cannot open its lobby Welcome asks to be added again and names the lobby by
its group id. The server knows the lobby only by an empty `group_id`, so it handles the ask
like one for a named group and proposes the Remove of a valid leaf. Any member's phone may
commit that Remove alone, and only an admin's phone can add the person back. If no admin is
online, the person is out of the lobby and nobody is told.

## What Changes

- The server handles `Keys.RequestReadd` with the lobby's `group_id` like one with an empty
  `group_id`: it proposes no Remove, and the admin's phone removes and adds in one commit.

## Capabilities

### Modified Capabilities

- `group-membership`: a re-add request costs no lobby leaf.

## Impact

`server/src/keys`. No proto, app or schema change. Apps in use are helped by the server alone.
Devices that already lost their leaf are not brought back; they need a new invite.
