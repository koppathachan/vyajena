## ADDED Requirements

### Requirement: Read state converges across a user's devices, zero-knowledge to the server
The core SHALL send a read-state signal when a device advances its read cursor in a
conversation — the conversation and the `server_seq` of the newest message at or
below its read mark — to each of the user's own other connected devices, sealed to
that device and signed by the sender's device, through a relay the server only
routes to the sender's own devices. Unseen mentions at or below the cursor count as
seen; no separate mentions list is sent. The server SHALL NOT be able to read the
signal and SHALL store or learn no read position; it sees ciphertext only
(invariant: the relay and the server see ciphertext only). The signal SHALL carry no
message content, and other members of the conversation SHALL NOT receive it.

#### Scenario: Reading on the phone clears the badge on the tablet
- **WHEN** Alice reads a chat on her phone up to sequence N
- **THEN** her tablet, on receiving the signal, clears that chat's unread badge

#### Scenario: Server never learns the read position
- **WHEN** a read-state signal passes through the server
- **THEN** the server routes it as ciphertext and holds no per-conversation read
  position for any user

#### Scenario: Reading clears a waiting game on the other device
- **WHEN** it is Alice's move in a game in Work, Work counts 1 on both her phone and
  tablet, and she opens Work on her phone
- **THEN** her tablet, on applying the signal, counts the game 0, as the one unread
  rule does after a local read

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

### Requirement: A device catches up when it next overlaps with an own device
On every connect a device SHALL ask the user's own other connected devices for their
read state and SHALL send them its own, so both sides converge. A device that was
offline when another read SHALL converge at its next connect while another own
device is online. When no own device is online it SHALL keep its local read state
and converge at a later overlap. Exchanging read state SHALL NOT block or delay
connecting.

#### Scenario: Tablet was off when the phone read
- **WHEN** Alice's tablet was offline while she read several chats on her phone, and
  the tablet later connects while the phone is online
- **THEN** the tablet clears those chats' badges, without the connect being delayed

#### Scenario: No other device online
- **WHEN** Alice's tablet connects while her phone is off
- **THEN** the tablet keeps its own read state and converges the next time both are
  online together
