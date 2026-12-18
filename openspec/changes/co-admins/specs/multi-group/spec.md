## MODIFIED Requirements

### Requirement: Named group creation
A server-admin's device SHALL create a named group by calling `Admin.CreateNamedGroup`
with the `group_id` and the group's epoch-0 public state (GroupInfo and ratchet tree).
The group context SHALL list the server as an MLS external sender, SHALL name the
creator in the `0xF0A1` admin set, and SHALL carry the named-group extension `0xF0A3`.
The server SHALL record the group with kind `named` and that device as its only member,
and SHALL reject the call from a device whose user is not a server-admin with
`PERMISSION_DENIED`. The server enforces this.

#### Scenario: Admin creates a named group
- **WHEN** a server-admin's device calls `Admin.CreateNamedGroup` with valid epoch-0
  state that lists the server as external sender and carries `0xF0A1` and `0xF0A3`
- **THEN** the server records a `named` group at epoch 0 with that device as its
  only member

#### Scenario: Co-server-admin creates a named group
- **WHEN** Carol, a server-admin who is not the owner-admin, calls
  `Admin.CreateNamedGroup` with valid state whose `0xF0A1` names Carol
- **THEN** the server records the group, and Carol is its only admin

#### Scenario: Non-admin cannot create one
- **WHEN** Bob's device calls `Admin.CreateNamedGroup` and Bob is not a server-admin
- **THEN** the server rejects it with `PERMISSION_DENIED` and records no group

#### Scenario: Named group needs its extension
- **WHEN** a server-admin's device calls `Admin.CreateNamedGroup` with a context that
  carries `0xF0A1` but not `0xF0A3`
- **THEN** the server rejects it with `INVALID_ARGUMENT` and records no group

### Requirement: Closing a named group
A group-admin of a named group, a user in its `0xF0A1` set, SHALL close it by calling
`Admin.CloseGroup` with its `group_id`; the server SHALL reject the call from any other
device with `PERMISSION_DENIED`. The server SHALL set its `closed_at`, delete its queued
entries and public state, reject later envelopes for it with
`REJECTION_REASON_GROUP_CLOSED`, and send each of its member devices a
`GroupClosed{group_id, closed_at}` on every connect until that device sends
`Ack(group_id, server_seq = 0)` for it. Clients SHALL mark the chat closed and keep its
history read-only. The server enforces this.

#### Scenario: Admin closes a group
- **WHEN** a group-admin calls `Admin.CloseGroup` on the "Weekend" group
- **THEN** the server marks it closed and each member device gets a `GroupClosed`
  on its next connect

#### Scenario: Non-admin cannot close a group
- **WHEN** Bob, a member who is not in the "Weekend" group's `0xF0A1`, calls
  `Admin.CloseGroup` on it
- **THEN** the server rejects it with `PERMISSION_DENIED` and the group stays open

#### Scenario: Message to a closed group
- **WHEN** Bob's phone sends an envelope to a closed named group
- **THEN** the server rejects it with `REJECTION_REASON_GROUP_CLOSED` and stores
  nothing

#### Scenario: Close notice is durable
- **WHEN** Bob's phone receives `GroupClosed` and acks it with `server_seq` 0
- **THEN** the server stops sending `GroupClosed` for that group to that device
