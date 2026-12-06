## ADDED Requirements

### Requirement: Read state converges across a user's devices, zero-knowledge to the server
The core SHALL emit a read-state signal when a device advances its read cursor or
marks a mention seen in a conversation — `{conversation, last_read_server_seq,
mentions_seen}` — encrypted to the user's own other devices and sent as a
self-addressed message the server only routes. The server SHALL NOT be able to read
the signal and SHALL store or learn no read position; it sees ciphertext only
(invariant: the relay and the server see ciphertext only). The signal SHALL carry
no message content.

#### Scenario: Reading on the phone clears the badge on the tablet
- **WHEN** Alice reads a chat on her phone up to sequence N
- **THEN** her tablet, on receiving the signal, clears that chat's unread badge

#### Scenario: Server never learns the read position
- **WHEN** a read-state signal passes through the server
- **THEN** the server routes it as ciphertext and holds no per-conversation read
  position for any user

### Requirement: Read state merges monotonically and idempotently
A device receiving a read-state signal SHALL merge it so read state only moves
forward: `last_read = max(local, received)`, and mentions at or below the received
cursor SHALL be cleared. A signal whose cursor is at or behind the local cursor
SHALL be a no-op, and re-delivery of the same signal SHALL change nothing.

#### Scenario: Older signal does not regress read state
- **WHEN** a device already read up to sequence 50 receives a signal for sequence 40
- **THEN** its read cursor stays at 50 and nothing is marked unread

#### Scenario: Concurrent reads converge
- **WHEN** Alice reads to sequence 60 on her phone and to sequence 55 on her tablet
  at about the same time
- **THEN** both devices converge to a read cursor of 60

### Requirement: An offline device catches up on connect
A device that was offline when a read-state signal was sent SHALL receive it from
its queue on next connect and converge then. Convergence SHALL NOT block or delay
connecting.

#### Scenario: Tablet was off when the phone read
- **WHEN** Alice's tablet was offline while she read several chats on her phone, and
  the tablet later connects
- **THEN** the tablet receives the queued read-state signals and clears those
  chats' badges, without the connect being delayed
