## ADDED Requirements

### Requirement: Push follows the user's app publisher
A user SHALL be woken only by the server that holds the push credentials for the app
that user installed (its APNs `.p8` / FCM service account). Push credentials SHALL NOT
be shared across operators. A non-publisher server that holds a user's device token but
not matching credentials SHALL NOT send push directly; it SHALL request the publisher's
server to send.

#### Scenario: Remote user woken by their own publisher
- **WHEN** a message for a user on server B needs a wake, and B is the publisher for
  that user's app
- **THEN** B sends the APNs/FCM push with B's own credentials; no other server holds them

#### Scenario: Credentials never cross operators
- **WHEN** two federated operators run the one published app
- **THEN** only the publisher's server ever presents the push credentials; the peer
  never receives the `.p8` or FCM key

### Requirement: Content-free wake endpoint
The publisher's server SHALL expose a federation wake endpoint that a pinned peer server
calls with a device token and a kind/conversation reference only — never message
content, sender, group id or count. The publisher's server SHALL perform the actual
APNs/FCM send. The payload SHALL remain content-free end to end (the existing wake-push
invariant).

#### Scenario: Peer requests a wake
- **WHEN** a pinned peer calls the wake endpoint with a device token and kind
- **THEN** the publisher's server sends a content-free wake to that device and returns
  no message content to the peer

#### Scenario: Oversized or content-bearing wake refused
- **WHEN** a wake request carries message content or an unknown field
- **THEN** the endpoint rejects it

### Requirement: Tiered authorization on the wake endpoint
The wake endpoint SHALL authorize each request by tier. **T1** (any handshake peer):
accept a wake only for a conversation that involves the publisher server's own users; a
peer's purely-internal conversation SHALL be refused. **T2** (a peer the operator has
marked trusted): accept any wake from that peer, including its purely-internal
conversations (the publisher acts as push-provider-of-record for that peer's users).
**T3** (= T2, but gated by a minted token): accept wakes only while a valid,
non-expired, non-revoked token authorizes that peer; tokens SHALL be scoped to a peer,
expire after at most 30 days, be renewable, and be revocable immediately. T3 is a later
commercial layer; T1 and T2 come first.

#### Scenario: T1 refuses peer-internal traffic
- **WHEN** a non-trusted peer requests a wake for a conversation between two of its own
  users, with no publisher user involved
- **THEN** the endpoint refuses the wake

#### Scenario: T2 trusted peer, internal traffic
- **WHEN** a trusted peer requests a wake for a conversation between two of its own users
- **THEN** the endpoint accepts and the publisher's server sends the wake

#### Scenario: T3 token revoked
- **WHEN** a peer's token is revoked and it requests a wake before the 30-day expiry
- **THEN** the endpoint refuses the wake immediately

### Requirement: Rate limiting and abuse guards
The wake endpoint SHALL rate-limit per peer and per token so a compromised or abusive
peer cannot flood the publisher's users or fingerprint them by wake timing.

#### Scenario: Peer exceeds its rate
- **WHEN** a peer sends wake requests above its configured rate
- **THEN** the endpoint throttles or refuses the excess and the publisher's users are
  not flooded
