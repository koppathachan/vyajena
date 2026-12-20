## MODIFIED Requirements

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
