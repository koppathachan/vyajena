## Context

Deleting an accepted message queues a `Content.Delete` like any message. Until it is
accepted, its own row shows as a tombstone. When it is accepted, the target row becomes
the tombstone and the delete's row is hidden.

```mermaid
flowchart LR
  D[Delete tapped] --> U{target ever accepted?}
  U -- no --> R[row removed, nothing sent]
  U -- yes --> Q[Content.Delete queued]
  Q -- accepted --> T[target becomes the tombstone]
  Q -- refused --> H[delete row hidden, target unchanged, app says so]
  Q -- cancelled --> R
```

## Decisions

### D1: Unsent is asked first
The app and the core ask "is this an own message the server never accepted?" before any
rule about tombstones, admins or a removed device. A guard added later then cannot hide
Delete on a stuck row.

### D2: A waiting delete can be cancelled, even if it was in flight
If the server had accepted it and the answer was lost, others see the tombstone and this
device keeps the message. Deleting it again is harmless: the server and the receivers
take a second delete of the same target. The alternative, refusing to cancel, leaves a
row the user cannot clear while the chat cannot send.

### D3: A refused delete is hidden, not removed
Local ids are reused after the newest row is removed, and read marks are local ids. A
row hidden in place cannot make the next received message count as read.
`Store::mark_failed` does it, so every way of failing a message is covered (a refusal,
a closed chat).

### D4: The stuck rows are hidden once, in a migration
It hides own `failed` rows that are tombstones or whose content is a `Delete`. Their
text is already gone, so nothing is lost. The content is read in Rust, as for the
earlier backfills. No row is removed (D3).

### D5: The app says when a delete was refused
The core still sends `SendStatus::Failed` for the delete's id. The open chat remembers
the ids of the deletes it queued and shows "Not deleted: …". With the chat closed there
is no notice; the message is still there with Delete on it.
