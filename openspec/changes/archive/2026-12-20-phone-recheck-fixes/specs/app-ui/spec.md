## MODIFIED Requirements

### Requirement: Update nudge
The app SHALL compare its running version against `ServerInfo.latest_app_version`
and `ServerInfo.min_app_version` (from the `GetServerInfo` the core performs
before `Connect`) and act on the result: below the minimum it SHALL show a
blocking "Please update" screen and not proceed to `Connect` on that server;
otherwise below the latest it SHALL show a soft, dismissible "Update available"
banner; otherwise it SHALL show nothing. The blocking state takes precedence over
the banner. The app compares versions as `major.minor.patch` integers (build
metadata after `+` ignored); an empty or non-numeric advertised value is ignored,
so the app never blocks or nags on an unparseable advisory. The app SHALL pass
its running version to the core, which states it on every request
(wire-transport: Minimum app version is enforced). When the core reports that
the server requires an update, at signup, linking, any connect or at any point
while running, the app SHALL show the same blocking screen and stop the core,
whatever its own comparison said. The blocking screen SHALL cover whatever screen
is open, a chat or a game included. The app enforces this on the client.

#### Scenario: Below minimum blocks
- **WHEN** the app's running version is `1.3.0` and `ServerInfo.min_app_version`
  is `1.4.0`
- **THEN** the app shows a blocking "Please update" screen with the store link and
  does not open `Connect` to that server

#### Scenario: Below latest nudges
- **WHEN** the running version is `1.5.0`, `min_app_version` is `1.4.0` and
  `latest_app_version` is `1.6.0`
- **THEN** the app connects as normal and shows a dismissible "Update available"
  banner linking to the store

#### Scenario: Up to date is silent
- **WHEN** the running version equals or exceeds `latest_app_version`
- **THEN** the app shows no banner and no blocking screen

#### Scenario: Unparseable advisory is ignored
- **WHEN** `min_app_version` is empty or `"newest"`
- **THEN** the app treats that advisory as absent and never blocks on it

#### Scenario: The server refuses mid-session
- **WHEN** Bob's app is open on a game in a chat and the server restarts with a
  minimum above his version
- **THEN** his core reports that an update is required on the reconnect, and the
  blocking "Please update" screen covers the game at once, without a relaunch
