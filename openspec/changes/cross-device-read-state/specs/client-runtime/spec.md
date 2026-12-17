## ADDED Requirements

### Requirement: Read cursor and mentions converge across a user's devices
The read cursor and the unseen-mentions set SHALL reflect the value converged across
the user's own devices via `read-state-sync`, rather than a strictly per-device
value: each is the monotonic maximum of this device's local state and the
read-state signals it has received (the read cursor drives the unread badge). A
device SHALL still track read state locally when offline and reconcile on connect.

#### Scenario: Unseen mentions clear after reading elsewhere
- **WHEN** Alice has unseen mentions in a group on her tablet and reads past them on
  her phone
- **THEN** the tablet, on applying the read-state signal, clears those mentions from
  its unseen set

#### Scenario: Local reading still works offline
- **WHEN** Alice reads chats on her phone while it is offline
- **THEN** the phone tracks the advanced read cursor locally and shares it the next
  time it is connected together with another of Alice's devices
