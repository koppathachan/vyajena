## MODIFIED Requirements

### Requirement: Local message store
The core SHALL store messages in a local SQLite database. It SHALL store the
plaintext of a message the user sends before sending it, because the sender
cannot decrypt its own ciphertext, and SHALL store each received message before
acknowledging it to the server.

The core SHALL read the database's pages without memory mapping (`PRAGMA mmap_size
= 0`), so that a read goes through ordinary file I/O. Where the operating system
makes the database file temporarily unreadable — iOS Data Protection evicts an
`NSFileProtectionComplete` file a few seconds after the device locks (app-ui: Data
on the phone) — such a read SHALL fail with a recoverable I/O error that the core
logs as a transient skip and retries, never a fault that crashes the process. The
WAL `-shm` wal-index, which SQLite memory-maps and which holds no message content,
SHALL be kept readable while the device is locked (app-ui: Data on the phone) so
its page-in does not fault; the core SHALL ensure this each time it opens the
database.

The reads the app makes to show the chat list — the chats with their unread
counts and newest-message times, a chat's newest messages, and a user's profile
and display name — SHALL be served from a read-only connection inside one read
transaction, so they see a consistent view of the last committed state and
neither wait for nor block the core's own writes; a read made inside a write
transaction SHALL still see that transaction's uncommitted writes. Finding a
chat's newest-message time, its unread count and its newest messages SHALL use
an index and SHALL NOT read every message of the chat.

#### Scenario: Own message survives a crash
- **WHEN** Alice sends "hi" and her laptop crashes before `Accepted` arrives
- **THEN** after restart "hi" is in her history marked as sending, and the core
  resends it with the same `msg_id`

#### Scenario: Crash before ack
- **WHEN** Bob's core crashes after storing a received message but before acking
- **THEN** the server redelivers it and Bob sees it once

#### Scenario: A read while the device is locked fails softly
- **WHEN** the core's periodic background work reads the database while the
  operating system has made the database file unreadable (the iOS device has
  locked its `NSFileProtectionComplete` storage)
- **THEN** the read returns a recoverable I/O error that the core logs as a
  transient skip, the process does not crash, and the read succeeds on a later tick
  once the device is unlocked

#### Scenario: The chat list does not wait for catch-up
- **WHEN** Alice opens the app and her core is storing a batch of caught-up
  messages inside a write transaction
- **THEN** the chat list's reads return at once with the messages committed so
  far, and the list refreshes when the batch commits

#### Scenario: A big chat costs the list no more than a small one
- **WHEN** Alice's lobby holds tens of thousands of messages and the chat list
  reads its newest-message time, unread count and newest message
- **THEN** each read is answered from an index without reading the chat's other
  messages
