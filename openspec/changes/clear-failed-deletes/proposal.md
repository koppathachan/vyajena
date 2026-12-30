## Why

An own message can end up both deleted and not sent. It shows "This message was
deleted" with "Not sent", stays below every newer message, and offers no Delete:
the app and the core refuse to delete a tombstone before they ask whether the
message was ever sent. It comes about in two ways:

- the server refuses the delete itself, so the refused `Content.Delete` shows as a
  tombstone of its own;
- an older app sent a delete for a message that had failed, and the tombstone kept
  the failed state.

Clearing an own unsent message (app 1.12.0) covered neither, and nothing repaired the
rows already on devices.

## What Changes

- **Core:** an own message the server never accepted can always be cleared, tombstones
  and waiting deletes included.
- **Core:** a refused delete shows no tombstone. The message it was for stays as it was.
- **Core:** a one-time step hides the stuck tombstones a device already holds.
- **App:** Delete is offered on every own unsent message, before any other rule. A
  delete still waiting offers "Cancel delete". A refused delete says so.

No open decision is touched, no `.proto` file changes.

States that can wait, run or fail: none is added. A waiting delete, which existed, can
now be cancelled offline from its long-press sheet.

## Capabilities

### Modified Capabilities
- `message-deletion`: new requirements "Sender clears their own unsent message" and
  "A refused delete leaves no tombstone".
- `app-ui`: new requirement "An unsent message always offers Delete".

## Impact

`client/src/client.rs`, `client/src/store/`, `app/lib/chat/`. One store migration. No
server, bridge or wire change.
