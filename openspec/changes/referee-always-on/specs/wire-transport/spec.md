## MODIFIED Requirements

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

## ADDED Requirements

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
refusal as "update required": an error on signup and linking, and an event when
connecting. The server enforces this.

#### Scenario: An old app is refused at login
- **WHEN** the server has `min_version = "1.15.0"` and Bob's app, which sends no
  `vyajena-app/` token, calls `Devices.Authenticate`
- **THEN** the server refuses with `FAILED_PRECONDITION` and
  `x-vyajena-min-app-version: 1.15.0`, and issues no session token

#### Scenario: A stream resume after a deploy
- **WHEN** Bob's phone runs app `1.14.0`, holds a valid session token, and the
  server restarts with `min_version = "1.15.0"`
- **THEN** its `Connect` with that token is refused with `FAILED_PRECONDITION`,
  and its core reports that an update is required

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
