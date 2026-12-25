## MODIFIED Requirements

### Requirement: One send call over local sockets
The notifier SHALL expose exactly one RPC, `Notifier.Send` (`notify.proto`), and
SHALL serve it only on Unix sockets in its runtime directory, never on a TCP port. A
`SendRequest` SHALL carry only a `Target` (a `PushToken`) and one payload:
`WakePayload`, `SealedPayload` or `GameWakePayload`, which has no field. The
notifier SHALL store no push token: each request carries the token it is for. The
notifier enforces this.

#### Scenario: The chat server wakes Bob's phone
- **WHEN** the chat server calls `Notifier.Send` on `chat.sock` with Bob's phone's
  `PushToken` and `WakePayload{queued: 2}`
- **THEN** the notifier sends one APNs wake to that token and answers
  `SEND_OUTCOME_SENT`, and afterwards holds no copy of the token

#### Scenario: No network listener
- **WHEN** the notifier is running
- **THEN** it has no listening TCP or UDP socket, only its Unix sockets

#### Scenario: A knock wake
- **WHEN** the chat server calls `Notifier.Send` on `chat.sock` with Bob's phone's
  `PushToken` and `GameWakePayload{}`
- **THEN** the notifier sends one push to that token and answers
  `SEND_OUTCOME_SENT`

### Requirement: The caller's socket decides what it may send
The notifier SHALL take the caller's role from the socket the connection arrived on:
a caller on `chat.sock` SHALL send only `WakePayload` or `GameWakePayload`, and a
caller on `game.sock` SHALL send only `SealedPayload`. Any other combination SHALL
be answered `SEND_OUTCOME_REJECTED` with `REJECT_REASON_ROLE`, and nothing SHALL be
sent. Only the chat server's user SHALL be able to connect to `chat.sock`, and only
`refereed`'s user to `game.sock`. The notifier and the socket permissions enforce
this.

#### Scenario: The referee tries to send a chat wake
- **WHEN** `refereed` calls `Notifier.Send` on `game.sock` with a `WakePayload`
- **THEN** the notifier answers `SEND_OUTCOME_REJECTED` with `REJECT_REASON_ROLE`
  and sends nothing to Apple or Google

#### Scenario: The chat server cannot reach the game socket
- **WHEN** the chat server's process tries to connect to `game.sock`
- **THEN** the connect fails with a permission error

#### Scenario: The referee tries to send a knock wake
- **WHEN** `refereed` calls `Notifier.Send` on `game.sock` with a
  `GameWakePayload`
- **THEN** the notifier answers `SEND_OUTCOME_REJECTED` with `REJECT_REASON_ROLE`
  and sends nothing

### Requirement: The notifier builds every payload from a closed allow-list
The notifier SHALL build every APNs and FCM body itself from the typed payload, and
SHALL check each body against the allow-list of its kind before sending. A
`WakePayload` SHALL produce exactly today's wake body (message-delivery: Wake push
payload is content-free and metadata-minimal), with collapse id `wake`. A
`SealedPayload` SHALL produce:
- on APNs: an alert whose only text is the fixed fallback "Game update", the
  default sound, `mutable-content`, `k` (the `kid`, base64url) and `e` (the
  ciphertext, base64url), with collapse id `game`;
- on FCM: a high-priority data message with only `g` (the ciphertext) and `k`, with
  collapse key `game`.

A `GameWakePayload` (vyrds-knock: The knock wake carries nothing) SHALL produce:
- on APNs: an alert whose only text is the fixed "Game update", the default sound
  and `mutable-content`, with no `queued`, `k` or `e`, with collapse id `knock`;
- on FCM: a high-priority data message whose only key is `v`, with collapse key
  `knock`.

A `SealedPayload` whose `kid` is not exactly `SEALED_PUSH_KID_BYTES` or whose
ciphertext is not exactly `SEALED_PUSH_CIPHERTEXT_BYTES` (`protocol::push_notifier`)
SHALL be rejected with `REJECT_REASON_PAYLOAD`. The notifier enforces this.

#### Scenario: Sealed game push to an iPhone
- **WHEN** `refereed` sends `SealedPayload{kid, ciphertext}` of the exact sizes to
  Alice's iPhone token
- **THEN** the APNs body's only text is "Game update", it sets `mutable-content`,
  it carries `k` and `e` and nothing else, and its collapse id is `game`

#### Scenario: Wrong-sized ciphertext refused
- **WHEN** a caller on `game.sock` sends a `SealedPayload` whose ciphertext is one
  byte short
- **THEN** the notifier answers `SEND_OUTCOME_REJECTED` with `REJECT_REASON_PAYLOAD`
  and sends nothing

#### Scenario: Chat wake unchanged
- **WHEN** the chat server sends `WakePayload{queued: 3}` to Bob's iPhone
- **THEN** the APNs body is byte-for-byte what the chat server sent before this
  change for the same count

#### Scenario: Knock wake to an iPhone
- **WHEN** the chat server sends `GameWakePayload{}` to Bob's iPhone token
- **THEN** the APNs body's only text is "Game update", it sets `mutable-content`,
  it carries no `queued`, `k` or `e`, and its collapse id is `knock`

#### Scenario: Knock wake to an Android phone
- **WHEN** the chat server sends `GameWakePayload{}` to Bob's Android token
- **THEN** the FCM message is a high-priority data message whose only key is `v`
