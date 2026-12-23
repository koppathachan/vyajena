## MODIFIED Requirements

### Requirement: Connection lifecycle
The core SHALL connect to the relay address from the invite, accept the server only
by its pinned TLS key, authenticate with its device auth key, renew its session
token before it expires, keep one `Connect` stream open with heartbeats, and
reconnect with backoff when the connection drops. On reconnect the core SHALL
reuse its current session token, when it still has it and the token is not yet
due for renewal, to open the `Connect` stream directly without calling
`Devices.GetChallenge` or `Devices.Authenticate`; it SHALL fall back to the full
challenge/auth handshake when it has no such token or the server rejects the token on
the stream with `UNAUTHENTICATED`. When told the network is back
(`reconnect_now`), the core SHALL skip its current backoff wait; while connected it
SHALL instead check the connection by sending a heartbeat at once, and SHALL drop it
and reconnect when nothing arrives within `LINK_PROBE_TIMEOUT` (5 seconds), because a
connection from before a network change can stay open and carry nothing. The core SHALL
make the same check on its own when an envelope went out and nothing arrived for
`SEND_ANSWER_WAIT` (3 seconds), except while it uploads a picture or voice message on
that connection, which can delay the answer. After connecting, the core SHALL send waiting messages before it asks for the user's roles.
When the server
answers `Authenticate` or the stream with `PERMISSION_DENIED`, the core SHALL emit
`Removed` once and stop connecting.

#### Scenario: Wrong pin
- **WHEN** the server presents a TLS key that does not match the invite's pin
- **THEN** the core does not connect and reports a server identity error to the UI

#### Scenario: Network drop
- **WHEN** Bob's laptop loses the network for a minute
- **THEN** the core reconnects on its own and catches up in order

#### Scenario: Relay without a tunnel
- **WHEN** the server's tunnel is down, so the relay refuses Bob's TCP connection on
  443 or accepts it and closes it at once, and Alice sends a message meanwhile
- **THEN** Bob's core treats it as a network drop, keeps retrying with backoff,
  and once the tunnel is back connects with the same pin and receives Alice's
  message

#### Scenario: Reconnect now
- **WHEN** Bob's core is waiting 30 seconds before its next retry and the app
  calls `reconnect_now`
- **THEN** the core connects at once

#### Scenario: Network change on a dead connection
- **WHEN** Alice's phone moves from Wi-Fi to mobile data, her old connection stays open
  but carries nothing, a message of hers is sending, and the app calls `reconnect_now`
- **THEN** within `LINK_PROBE_TIMEOUT` the core drops the old connection, reconnects and
  the message is accepted

#### Scenario: Network change on a live connection
- **WHEN** the app calls `reconnect_now` and the server answers the heartbeat
- **THEN** the core keeps the connection

#### Scenario: A message sent on a dead connection
- **WHEN** Alice's connection carries nothing any more, nothing reports a network change,
  and she sends a message
- **THEN** within `SEND_ANSWER_WAIT + LINK_PROBE_TIMEOUT` the core drops the connection,
  reconnects and the message is accepted

#### Scenario: Reused token on reconnect
- **WHEN** Bob's stream drops while his session token is still valid and not yet
  due for renewal, and his core reconnects
- **THEN** the core opens the new `Connect` stream with the same token, the server
  issues no new session, and no `GetChallenge` or `Authenticate` is sent

#### Scenario: Full handshake when the token is due for renewal
- **WHEN** Bob's stream drops and his session token is at or past its renewal
  point, and his core reconnects
- **THEN** the core runs the full challenge/auth handshake and the server issues a
  fresh session token

#### Scenario: Fallback when the server rejects the token
- **WHEN** Bob's core reconnects and reuses a token it still believes valid but
  the server no longer holds, so the stream open is refused with `UNAUTHENTICATED`
- **THEN** the core runs the full challenge/auth handshake on the same attempt
  and connects

#### Scenario: Revoked device
- **WHEN** the admin removes Bob and Bob's phone gets `PERMISSION_DENIED` from
  `Devices.Authenticate`
- **THEN** the core emits `Removed`, stops retrying, and Bob's history stays
  readable
