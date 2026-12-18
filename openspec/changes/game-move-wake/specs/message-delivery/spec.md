## ADDED Requirements

### Requirement: A wake can target one user

The server SHALL wake only the user named in `Envelope.wake_user`, which a sending
client may set on a non-`silent` `APPLICATION` envelope. The server
SHALL reject `wake_user` on any other envelope with `REJECTION_REASON_MALFORMED`.
For an envelope with `wake_user`, the wake push and the catch-up sweep SHALL count
it only for devices of that user on this server; a `wake_user` on another server
SHALL wake no local device. Delivery is unchanged: every recipient still receives
the envelope. A federation forward SHALL carry `wake_user`, and the receiving
server SHALL apply the same rule against its own server id. The push payload is
unchanged and content-free. A server that predates the field ignores it and wakes
every recipient.

#### Scenario: Only the named user is woken

- **WHEN** a non-silent application envelope naming Bob in `wake_user` is queued for
  offline devices of Bob and Carol
- **THEN** Bob's devices get a wake push and Carol's do not, and both still receive
  the envelope when they connect

#### Scenario: A target on a silent envelope is refused

- **WHEN** a client sends a `silent` application envelope with `wake_user` set
- **THEN** the server rejects it with `REJECTION_REASON_MALFORMED`
