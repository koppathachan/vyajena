# push-notifier Specification

## Purpose
TBD - created by archiving change notifier-service. Update Purpose after archive.
## Requirements
### Requirement: Notifier is the only holder of push credentials
The notifier daemon `vyajena-notify` SHALL be the only process on the host that can
read the APNs `.p8` key and the FCM service account. It SHALL load them from its own
state directory and SHALL refuse to start if that folder is not 0700 or a key file
is not 0600. No other service (the chat server, `refereed`, the egress proxy, the
tunnel) SHALL be able to read them. The notifier enforces the modes at start; the
deployment enforces who can read them.

#### Scenario: The chat server cannot read the keys
- **WHEN** the chat server process, running as its own system user, tries to open
  a file in the notifier's credentials folder
- **THEN** the open fails with a permission error

#### Scenario: Loose key permissions stop the notifier
- **WHEN** the notifier starts and `AuthKey_<id>.p8` has mode 0644
- **THEN** it exits with an error naming the file and its mode, and sends nothing

### Requirement: One send call over local sockets
The notifier SHALL expose exactly one RPC, `Notifier.Send` (`notify.proto`), and
SHALL serve it only on Unix sockets in its runtime directory, never on a TCP port. A
`SendRequest` SHALL carry only a `Target` (a `PushToken`) and one payload, either
`WakePayload` or `SealedPayload`. The notifier SHALL store no push token: each
request carries the token it is for. The notifier enforces this.

#### Scenario: The chat server wakes Bob's phone
- **WHEN** the chat server calls `Notifier.Send` on `chat.sock` with Bob's phone's
  `PushToken` and `WakePayload{queued: 2}`
- **THEN** the notifier sends one APNs wake to that token and answers
  `SEND_OUTCOME_SENT`, and afterwards holds no copy of the token

#### Scenario: No network listener
- **WHEN** the notifier is running
- **THEN** it has no listening TCP or UDP socket, only its Unix sockets

### Requirement: The caller's socket decides what it may send
The notifier SHALL take the caller's role from the socket the connection arrived on:
a caller on `chat.sock` SHALL send only `WakePayload`, and a caller on `game.sock`
SHALL send only `SealedPayload`. Any other combination SHALL be answered
`SEND_OUTCOME_REJECTED` with `REJECT_REASON_ROLE`, and nothing SHALL be sent. Only
the chat server's user SHALL be able to connect to `chat.sock`, and only
`refereed`'s user to `game.sock`. The notifier and the socket permissions enforce
this.

#### Scenario: The referee tries to send a chat wake
- **WHEN** `refereed` calls `Notifier.Send` on `game.sock` with a `WakePayload`
- **THEN** the notifier answers `SEND_OUTCOME_REJECTED` with `REJECT_REASON_ROLE`
  and sends nothing to Apple or Google

#### Scenario: The chat server cannot reach the game socket
- **WHEN** the chat server's process tries to connect to `game.sock`
- **THEN** the connect fails with a permission error

### Requirement: The notifier never learns why
A `SendRequest` SHALL have no field for a user, device id, group, conversation,
sender, message, game or reason, and the notifier SHALL accept no such data in any
form. The caller decides whom to wake and when. The notifier only delivers. The
proto type enforces this; the notifier rejects unknown fields it can detect.

#### Scenario: A request carries only a token and a payload
- **WHEN** the chat server wakes Bob's phone for a message from Alice in "Work"
- **THEN** the notifier receives Bob's phone's token and `WakePayload{queued}` only:
  nothing names Alice, Bob, "Work" or the message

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

### Requirement: The notifier retries and reports one outcome
The notifier SHALL retry a send that APNs or FCM answers with 429 or 5xx, with
backoff, within `max_wait`, and SHALL answer each `Send` with exactly one outcome:
`SEND_OUTCOME_SENT`; `SEND_OUTCOME_TOKEN_INVALID` when the platform says the token is
no longer valid; `SEND_OUTCOME_RETRY_LATER` with a `retry_after` when it gave up
for now (overload, a rate ceiling, the provider unreachable); or
`SEND_OUTCOME_REJECTED` with a reason (role, payload, platform, or no credentials
for that platform). A caller SHALL delete a token answered `TOKEN_INVALID` and
SHALL NOT retry a `REJECTED` send. The notifier enforces the outcomes; each caller
enforces its reaction.

#### Scenario: APNs overloaded
- **WHEN** APNs answers 429 twice and then accepts
- **THEN** the notifier answers `SEND_OUTCOME_SENT` after backing off

#### Scenario: Dead token
- **WHEN** FCM answers that Bob's tablet's token is unregistered
- **THEN** the notifier answers `SEND_OUTCOME_TOKEN_INVALID` and the chat server
  clears that device's push token

### Requirement: Rate ceilings per token and per role
The notifier SHALL refuse, with `SEND_OUTCOME_RETRY_LATER`, any send that would
exceed `NOTIFY_TOKEN_PER_MINUTE` or `NOTIFY_TOKEN_PER_HOUR` sends to one token from
one role, or `NOTIFY_ROLE_PER_MINUTE` sends from one role in total
(`protocol::push_notifier`). These ceilings SHALL sit above what a correct caller's
own policy sends, so they bind only a faulty or compromised caller. The notifier
enforces this.

#### Scenario: A compromised caller floods one phone
- **WHEN** a caller on `chat.sock` sends 50 wakes to Bob's phone within a minute
- **THEN** the notifier sends at most `NOTIFY_TOKEN_PER_MINUTE` of them and answers
  the rest `SEND_OUTCOME_RETRY_LATER`

### Requirement: Notifier logs name no token
The notifier SHALL log each send with only the role, platform, payload kind, outcome
and a token fingerprint (a short HMAC of the token under a random key made at each
start). It SHALL NOT log a push token, a `kid`, a ciphertext or a queued count. The
notifier enforces this.

#### Scenario: A send is logged
- **WHEN** the notifier sends a sealed push to Alice's phone
- **THEN** its log line shows `role=game`, the platform, `kind=sealed`, the outcome
  and an 8-hex-digit fingerprint, and no token or payload bytes

### Requirement: Callers degrade when the notifier is down
A caller SHALL treat a missing socket, a refused connection or a call past
`NOTIFY_CALL_TIMEOUT` as a send that did not happen, and SHALL NOT block message
delivery or game play on it. The chat server SHALL count it as a dropped wake, which
its catch-up sweep sends again later. The referee SHALL follow its own retry rule
(game-push: Referee retries only turn pushes). Each caller enforces this.

#### Scenario: Notifier restarting while Alice messages Bob
- **WHEN** the notifier is restarting and Alice's message is queued for Bob's
  offline phone
- **THEN** the message is accepted and stays queued, the wake counts as dropped, and
  the sweep wakes Bob's phone once the notifier is back

### Requirement: Callers depend on a notifier interface
The chat server and `refereed` SHALL send pushes only through the `push::Notifier`
interface and SHALL NOT depend on a transport. The caller's config SHALL choose
exactly one implementation at start: `[notifier] socket` gives the local socket
notifier; no `[notifier]` section gives the logging notifier, which sends nothing.
A config naming a remote `endpoint`, or both `socket` and `endpoint`, SHALL stop
the caller at start with an error, because the remote notifier is not built. A
caller SHALL NOT fall back from one implementation to another at run time. Each
caller enforces this.

#### Scenario: Socket configured
- **WHEN** the chat server starts with `[notifier] socket =
  "/run/vyajena-notify/chat.sock"`
- **THEN** every wake goes through the local socket notifier on that path

#### Scenario: Remote endpoint not yet built
- **WHEN** `refereed` starts with `[notifier] endpoint` set
- **THEN** it exits with an error saying the remote notifier is not built, and
  sends nothing

