# wire-transport Specification

## Purpose
TBD - created by archiving change core-wire-protocol. Update Purpose after archive.
## Requirements
### Requirement: Protobuf contract is the source of truth
The wire protocol SHALL be defined by the `.proto` files in the `vyajena.v1`
package under `proto/`. Clients and the server SHALL use code generated from those
files, and no wire message SHALL exist that is not defined there.

#### Scenario: Breaking change is caught
- **WHEN** a pull request removes or renumbers a field in a `vyajena.v1` message
- **THEN** the CI breaking-change check fails the build

#### Scenario: Additive change is allowed
- **WHEN** a pull request adds a new optional field with a new field number
- **THEN** the CI breaking-change check passes

### Requirement: gRPC over HTTP/2 and pinned TLS on TCP 443
All client–server traffic SHALL be gRPC over HTTP/2 over TLS 1.3 on TCP port 443,
with TLS terminated on the server. The client SHALL authenticate the server only by
comparing the SHA-256 hash of the server's TLS SubjectPublicKeyInfo with the pin it
received in its invite, and SHALL NOT rely on any certificate authority or
domain name.

#### Scenario: Pinned key matches
- **WHEN** the client connects and the server's TLS public key hash equals the pin
- **THEN** the TLS handshake completes and gRPC calls proceed

#### Scenario: Pinned key does not match
- **WHEN** the server presents a TLS key whose hash differs from the pin
- **THEN** the client aborts the connection before sending any gRPC request and
  reports a server identity error

### Requirement: Session authentication
The server SHALL require a valid session token in the `authorization` metadata on
every RPC except `Devices.GetServerInfo`, `Devices.Register`,
`Devices.GetChallenge` and `Devices.Authenticate`. A device SHALL obtain a token by signing
the server's challenge nonce with its device auth key, over the context string
`vyajena2-auth-v1`, the nonce and the TLS exporter value of the current
connection. The nonce SHALL be 32 random bytes, single-use, and valid for 60
seconds after it is issued. The TLS exporter value SHALL be the 32-byte TLS 1.3
exporter output with label `EXPORTER-vyajena2-auth-v1` and an empty context.
Tokens SHALL expire after at most 6 hours. The server SHALL answer `Authenticate` from
a revoked device with `PERMISSION_DENIED`, and only after its signature checks
out, so no one without the device's auth key learns whether it is revoked.

#### Scenario: Successful authentication
- **WHEN** a registered, non-revoked device returns a valid signature over a fresh
  challenge
- **THEN** the server returns a session token and its expiry time

#### Scenario: Replayed challenge
- **WHEN** a device submits a signature for a nonce that was already used or has
  expired
- **THEN** the server rejects the request with `UNAUTHENTICATED`

#### Scenario: Slow answer
- **WHEN** a device submits a signature for a nonce issued 61 seconds earlier
- **THEN** the server rejects the request with `UNAUTHENTICATED`

#### Scenario: Signature from another connection
- **WHEN** a signature was computed over the TLS exporter value of a different
  connection than the one carrying `Authenticate`
- **THEN** the server rejects the request with `UNAUTHENTICATED`

#### Scenario: Missing or expired token
- **WHEN** a client calls an authenticated RPC without a token or with an expired
  one
- **THEN** the server rejects the call with `UNAUTHENTICATED`

#### Scenario: Token lifetime
- **WHEN** Alice's device authenticates
- **THEN** the expiry the server returns is six hours after its issue time, never
  later

#### Scenario: Revoked device authenticates
- **WHEN** the admin removed Bob and Bob's phone returns a valid signature over a
  fresh challenge
- **THEN** the server rejects `Devices.Authenticate` with `PERMISSION_DENIED`

#### Scenario: Bad signature for a revoked device
- **WHEN** someone without Bob's auth key calls `Devices.Authenticate` for Bob's
  revoked phone with a wrong signature
- **THEN** the server rejects the request with `UNAUTHENTICATED`, the same as for any
  bad signature

### Requirement: Single persistent messaging stream
A device SHALL carry all messaging over one `Messaging.Connect` bidirectional
stream per connection: outgoing envelopes, incoming envelopes, send results,
acks, catch-up replay, heartbeats, and the manual-presence frames (`SetPresence`
from the device, `PresenceUpdate` from the server). The server SHALL allow at most
one open `Connect` stream per device and SHALL close the older stream with gRPC
status `ABORTED` when a new one opens.

#### Scenario: Second stream from same device
- **WHEN** a device opens a `Connect` stream while an earlier one is still open
- **THEN** the server ends the earlier stream with `ABORTED` and serves the new one

#### Scenario: Presence rides the same stream
- **WHEN** a device wants to change its user's manual status
- **THEN** it sends a `SetPresence` frame on its open `Connect` stream and receives
  others' `PresenceUpdate` frames on the same stream, with no separate connection

### Requirement: Heartbeats
While a `Connect` stream is idle the client SHALL send a heartbeat at least every
25 seconds, and the server SHALL reply to each. The server SHALL close a stream that
has received nothing for 90 seconds.

In addition, the server SHALL keep each `Connect` connection alive with HTTP/2
keepalive PINGs: it SHALL send a keepalive PING on an otherwise-idle connection at
least every `HTTP2_KEEPALIVE_INTERVAL` (30 seconds) and SHALL close a connection
whose keepalive PING is unanswered within `HTTP2_KEEPALIVE_TIMEOUT` (20 seconds),
then treat the device as offline. A conforming client's HTTP/2 layer answers these
PINGs automatically, with no application involvement. This detects a dead or
half-open connection within about `HTTP2_KEEPALIVE_INTERVAL + HTTP2_KEEPALIVE_TIMEOUT`
— so an offline device's wake push fires promptly rather than waiting out the
90-second heartbeat-idle close, which remains as a backstop. `HTTP2_KEEPALIVE_INTERVAL`
and `HTTP2_KEEPALIVE_TIMEOUT` are operator-tunable.

#### Scenario: Silent client
- **WHEN** the server receives no frame on a stream for 90 seconds
- **THEN** the server closes the stream and treats the device as offline

#### Scenario: Half-open connection detected by keepalive
- **WHEN** a device's `Connect` connection becomes half-open (the app is frozen or
  the network drops) so it answers no HTTP/2 keepalive PING
- **THEN** the server closes the connection within about
  `HTTP2_KEEPALIVE_INTERVAL + HTTP2_KEEPALIVE_TIMEOUT`, treats the device as offline,
  and a wake push fires for any pending notifiable message — without waiting the full
  90-second heartbeat-idle timeout

#### Scenario: Live but quiet client is not reaped
- **WHEN** a device holds an open `Connect` stream but sends no application frames
- **THEN** its HTTP/2 layer answers the server's keepalive PINGs, so the connection
  stays open and the device keeps receiving on its stream

### Requirement: Size limits
The ciphertext of an `APPLICATION` envelope SHALL NOT exceed 65,536 bytes.
Handshake envelopes (`COMMIT` and `PROPOSAL`) SHALL NOT exceed 262,144 bytes,
encoded as sent; for a `COMMIT` this includes the Welcome it carries. The client
SHALL refuse to send an envelope over its limit, and the server SHALL reject one
with `TOO_LARGE`. The server SHALL advertise both limits in `GetServerInfo`, and
SHALL also advertise there, in `ServerInfo.Limits.max_video_blob_bytes`, its
configured maximum blob size, so clients enforce the video size limit client-side
(video-messages: Config-driven limit). The server SHALL ALSO advertise there, in
`ServerInfo.Limits.max_game_box_rows` and `max_game_box_cols`, its configured
per-side maximum for a La Pipopipette board, each read from config at startup and
clamped to `[2, protocol::games::MAX_BOX_SIDE]`, so clients enforce the board-size
limit client-side (la-pipopipette: Board-size and player-count bounds). As with the
other limits, the server advertises a configuration number only and never inspects
game content.

#### Scenario: Oversized application message
- **WHEN** the server receives an `APPLICATION` envelope whose ciphertext is 65,537
  bytes
- **THEN** the server rejects it with reason `TOO_LARGE` and stores nothing

#### Scenario: Commit with a large Welcome
- **WHEN** a `COMMIT` envelope is 200,000 bytes and its Welcome bundle adds
  70,000 bytes
- **THEN** the server rejects the envelope, Welcome included, with `TOO_LARGE`

#### Scenario: Client-side check
- **WHEN** encrypting a message would produce more than 65,536 bytes of ciphertext
- **THEN** the Rust core returns an error to the UI and sends nothing

#### Scenario: Video size advertised
- **WHEN** a client calls `GetServerInfo`
- **THEN** `ServerInfo.Limits` carries `max_video_blob_bytes`, and the client refuses
  a video whose encrypted blob would exceed it

#### Scenario: Game board size advertised
- **WHEN** a client calls `GetServerInfo`
- **THEN** `ServerInfo.Limits` carries `max_game_box_rows` and `max_game_box_cols`
  (each within `[2, MAX_BOX_SIDE]`), and the client refuses to start a game whose
  width or height exceeds them

### Requirement: Protocol version negotiation
`Devices.GetServerInfo` SHALL return the server id, the supported protocol
versions, the size limits and the server's external sender public key, and SHALL
also return the app versions `ServerInfo.latest_app_version` and
`ServerInfo.min_app_version` (each a semver string, or empty when the operator
has set none). The first frame a client sends on `Connect` SHALL state its
protocol version, and the server SHALL close the stream with `FAILED_PRECONDITION`
if it does not support that version. `latest_app_version` is advisory; the server
enforces `min_app_version` (Minimum app version is enforced).

#### Scenario: Unsupported client version
- **WHEN** a client opens `Connect` with a protocol version the server does not support
- **THEN** the server closes the stream with `FAILED_PRECONDITION` and lists the
  supported versions

#### Scenario: App versions advertised
- **WHEN** the server is configured with `latest_version = "1.6.0"` and
  `min_version = "1.4.0"` and Alice's app calls `GetServerInfo`
- **THEN** the `ServerInfo` carries `latest_app_version = "1.6.0"` and
  `min_app_version = "1.4.0"`

#### Scenario: No advisory configured
- **WHEN** the server has no `[app]` versions set and a client calls `GetServerInfo`
- **THEN** `latest_app_version` and `min_app_version` are both the empty string and
  the client shows no update nudge

### Requirement: Session resume
The server SHALL authenticate `Messaging.Connect` from the session token in the
`authorization` metadata alone, accepting a valid, unexpired token of a
non-revoked device whatever connection obtained it, and SHALL NOT tie a token to
the connection that obtained it. The server SHALL reject a `Connect` carrying a
missing, unknown or expired token with `UNAUTHENTICATED`, the same as any other
authenticated RPC. The server enforces this; a client reuses it to open the stream
without first calling `Devices.GetChallenge` and `Devices.Authenticate`.

#### Scenario: Token minted on one connection opens a stream on another
- **WHEN** a device authenticates on one connection, gets a session token, and
  later opens `Messaging.Connect` on a new connection carrying that same token
- **THEN** the server accepts the stream and serves the device, without a fresh
  challenge or `Authenticate` on the new connection

#### Scenario: Expired token on the stream
- **WHEN** a device opens `Messaging.Connect` with a token that has expired
- **THEN** the server rejects the stream with `UNAUTHENTICATED` and serves nothing

### Requirement: Minimum app version is enforced
An app SHALL state its version on every request in the `user-agent` header, as
the product token `vyajena-app/<version>` (`protocol::wire_transport::app_version`). When the
server's `[app] min_version` is set, the server SHALL refuse with
`FAILED_PRECONDITION`, carrying the minimum in the `x-vyajena-min-app-version`
response metadata, every request whose `user-agent` has no such token, whose
version does not parse as `major.minor.patch` (build metadata after `+`
ignored), or whose version is lower than the minimum. It SHALL do so on every
RPC and on every `Messaging.Connect` stream open, a resume with an existing
session token included, and on `Devices.Authenticate` and `Devices.Register`,
except: `Devices.GetServerInfo`, `Devices.GetChallenge`,
`Devices.RegisterService`, `Federation.Link`, and any request from or
authenticating a service account's device. With no `min_version` the server
enforces nothing, and logs a warning at startup. The core SHALL report the
refusal as "update required": an error on signup, linking and a call the user
makes, and an event, after which it stops connecting, when connecting, renewing
the session, or when the stream or any request the running core sends is
refused. The server enforces the refusal; the client enforces the report.

#### Scenario: An old app is refused at login
- **WHEN** the server has `min_version = "1.15.0"` and Bob's app, which sends no
  `vyajena-app/` token, calls `Devices.Authenticate`
- **THEN** the server refuses with `FAILED_PRECONDITION` and
  `x-vyajena-min-app-version: 1.15.0`, and issues no session token

#### Scenario: A stream resume after a deploy
- **WHEN** Bob's phone runs app `1.14.0`, holds a valid session token, and the
  server restarts with `min_version = "1.15.0"`
- **THEN** its `Connect` with that token is refused with `FAILED_PRECONDITION`,
  and its core reports that an update is required and stops reconnecting

#### Scenario: A current app is served
- **WHEN** the server has `min_version = "1.15.0"` and Alice's app sends
  `vyajena-app/1.15.0+25`
- **THEN** every RPC and her `Connect` are served as before

#### Scenario: The minimum stays readable
- **WHEN** Bob's old app calls `GetServerInfo` on a server with a minimum
- **THEN** the server answers, so the app can show its update screen

#### Scenario: The referee is not an app
- **WHEN** the referee daemon, a service account's device, authenticates and
  opens `Connect` with no `vyajena-app/` token on a server with a minimum
- **THEN** the server serves it

