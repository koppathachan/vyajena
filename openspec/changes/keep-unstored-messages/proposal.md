## Why

A direct message the server delivered never appeared on an iPhone. The phone could not
store it three times in a row, could not record the failure either, and then went on:
the receipt for the next message covered the lost one, so the server deleted it. Nobody
was told.

"No commit is skipped" protects commits only, and the code broke the same rule for
messages in these ways:

- the third failure stalls the group, but a stall that could not be written was only
  logged;
- time during which the database cannot be used (iOS locks its file with the screen)
  used up the three tries;
- a failed read before the envelope is processed was only logged, since app 1.21;
- a database failure inside OpenMLS was taken for a message that does not decrypt;
- a group that could not be reloaded after a failed write left memory, and its messages
  were then acknowledged unread.

## What Changes

- **Core:** nothing is acknowledged past an envelope that was neither stored nor
  recorded as refused. Whatever the error, the connection drops and the server delivers
  it again.
- **Core:** tries while the database cannot be used do not count, and the waits between
  them grow.
- **Core:** a group that cannot be reloaded is read again before the device connects.
- **Core:** a write whose commit fails is rolled back, so later writes do not join it.

No open decision is touched. No `.proto`, server, bridge or app screen changes. Messages
already lost do not come back.

States that can wait, run or fail: none is added for the user. While the database cannot
be used, the app reconnects with growing waits; opening the app tries at once.

## Capabilities

### Modified Capabilities
- `client-runtime`: new requirement "No envelope is skipped".

## Impact

`client/src/engine/`, `client/src/store/`, `client/src/mls/`, `client/src/messaging/`.
